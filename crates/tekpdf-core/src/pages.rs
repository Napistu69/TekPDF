//! Page tools: rotate, delete, reorder, extract, split, merge. Each takes PDF bytes and
//! returns new PDF bytes; the caller saves them atomically. The page tree is rebuilt flat,
//! removed pages are deleted outright, and any reference left pointing at them becomes null.
use std::collections::HashSet;

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId};

use crate::limits;
use crate::model::{self, R};

const INHERITABLE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Copy inherited attributes onto the page itself so it no longer depends on its parents.
fn materialize(doc: &mut Document, page: ObjectId) {
    for key in INHERITABLE {
        let has = doc.get_dictionary(page).map(|d| d.has(key)).unwrap_or(true);
        if !has {
            if let Some(v) = model::inherited_raw(doc, page, key) {
                if let Ok(d) = doc.get_dictionary_mut(page) {
                    d.set(key.to_vec(), v);
                }
            }
        }
    }
}

/// Every intermediate /Pages node reachable from the catalog.
fn page_tree_nodes(doc: &Document) -> Vec<ObjectId> {
    let mut out = vec![];
    let Some(root) = doc.catalog().ok().and_then(|c| c.get(b"Pages").ok()).and_then(|o| o.as_reference().ok()) else { return out };
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(d) = doc.get_dictionary(id) else { continue };
        if d.has_type(b"Page") {
            continue;
        }
        out.push(id);
        if let Some(kids) = model::dict_get(doc, d, b"Kids").and_then(|k| k.as_array().ok()) {
            stack.extend(kids.iter().filter_map(|k| k.as_reference().ok()));
        }
    }
    out
}

/// Drop form fields whose widgets are no longer on any page.
fn prune_form_fields(doc: &mut Document) {
    let on_pages: HashSet<ObjectId> = model::annot_page_map(doc).into_keys().collect();
    let Some(af) = model::acroform_id(doc) else { return };
    let fields = doc.get_dictionary(af).ok().and_then(|d| model::dict_get(doc, d, b"Fields")).and_then(|f| f.as_array().ok()).cloned().unwrap_or_default();
    fn keep(doc: &mut Document, o: &Object, on_pages: &HashSet<ObjectId>, depth: u32) -> bool {
        let Ok(id) = o.as_reference() else { return false };
        if depth > 32 {
            return false;
        }
        let Ok(d) = doc.get_dictionary(id) else { return false };
        let kids = model::dict_get(doc, d, b"Kids").and_then(|k| k.as_array().ok()).cloned();
        let is_widget = d.get(b"Subtype").ok().and_then(|s| s.as_name().ok()) == Some(b"Widget".as_slice());
        match kids {
            Some(kids) => {
                let kept: Vec<Object> = kids.into_iter().filter(|k| keep(doc, k, on_pages, depth + 1)).collect();
                let any = !kept.is_empty();
                if let Ok(d) = doc.get_dictionary_mut(id) {
                    d.set("Kids", Object::Array(kept));
                }
                any || (is_widget && on_pages.contains(&id))
            }
            None => !is_widget || on_pages.contains(&id),
        }
    }
    let kept: Vec<Object> = fields.into_iter().filter(|f| keep(doc, f, &on_pages, 0)).collect();
    if let Ok(d) = doc.get_dictionary_mut(af) {
        d.set("Fields", Object::Array(kept));
    }
}

/// Make the document's pages exactly `order` (existing page ids, no repeats).
fn rebuild(doc: &mut Document, order: &[ObjectId]) -> R<()> {
    let all = model::page_ids(doc);
    for p in &all {
        materialize(doc, *p);
    }
    let old_nodes = page_tree_nodes(doc);
    let new_root = doc.new_object_id();
    doc.objects.insert(new_root, Object::Dictionary(dictionary! {
        "Type" => "Pages",
        "Kids" => order.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>(),
        "Count" => order.len() as i64,
    }));
    for p in order {
        doc.get_dictionary_mut(*p).map_err(|e| e.to_string())?.set("Parent", Object::Reference(new_root));
    }
    doc.catalog_mut().map_err(|e| e.to_string())?.set("Pages", Object::Reference(new_root));
    let keep: HashSet<ObjectId> = order.iter().copied().collect();
    for id in old_nodes {
        doc.objects.remove(&id);
    }
    for id in all.into_iter().filter(|id| !keep.contains(id)) {
        doc.objects.remove(&id);
    }
    model::sanitize_dangling(doc);
    prune_form_fields(doc);
    doc.prune_objects();
    Ok(())
}

fn check_indices(indices: &[usize], count: usize) -> R<()> {
    if let Some(bad) = indices.iter().find(|&&i| i >= count) {
        return Err(format!("There is no page {} (this PDF has {count}).", bad + 1));
    }
    Ok(())
}

/// Rotate pages by a multiple of 90 degrees (positive = clockwise).
pub fn rotate(bytes: &[u8], indices: &[usize], degrees: i64) -> R<Vec<u8>> {
    if degrees % 90 != 0 {
        return Err("Pages rotate in steps of 90 degrees.".into());
    }
    let mut doc = model::load_editable(bytes)?;
    let ids = model::page_ids(&doc);
    check_indices(indices, ids.len())?;
    for &i in indices {
        let current = model::page_geom(&doc, i, ids[i]).rotate as i64;
        doc.get_dictionary_mut(ids[i]).map_err(|e| e.to_string())?.set("Rotate", model::norm_rotation(current + degrees) as i64);
    }
    model::save(&mut doc)
}

/// Remove pages. At least one page must remain.
pub fn delete(bytes: &[u8], indices: &[usize]) -> R<Vec<u8>> {
    let mut doc = model::load_editable(bytes)?;
    let ids = model::page_ids(&doc);
    check_indices(indices, ids.len())?;
    let drop: HashSet<usize> = indices.iter().copied().collect();
    let order: Vec<ObjectId> = ids.iter().enumerate().filter(|(i, _)| !drop.contains(i)).map(|(_, id)| *id).collect();
    if order.is_empty() {
        return Err("A PDF needs at least one page, so the last page cannot be deleted.".into());
    }
    rebuild(&mut doc, &order)?;
    model::save(&mut doc)
}

/// Put pages in a new order. `order` lists every old page index exactly once.
pub fn reorder(bytes: &[u8], order: &[usize]) -> R<Vec<u8>> {
    let mut doc = model::load_editable(bytes)?;
    let ids = model::page_ids(&doc);
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    if sorted != (0..ids.len()).collect::<Vec<_>>() {
        return Err("The new page order must list every page once.".into());
    }
    let new: Vec<ObjectId> = order.iter().map(|&i| ids[i]).collect();
    rebuild(&mut doc, &new)?;
    model::save(&mut doc)
}

/// A new PDF holding just these pages, in this order. The original is untouched.
pub fn extract(bytes: &[u8], indices: &[usize]) -> R<Vec<u8>> {
    let mut doc = model::load_editable(bytes)?;
    let ids = model::page_ids(&doc);
    check_indices(indices, ids.len())?;
    let mut seen = HashSet::new();
    let order: Vec<ObjectId> = indices.iter().filter(|i| seen.insert(**i)).map(|&i| ids[i]).collect();
    if order.is_empty() {
        return Err("Choose at least one page.".into());
    }
    // Document-wide pointers that may name pages that are not coming along.
    let cat = doc.catalog_mut().map_err(|e| e.to_string())?;
    for k in [b"Outlines".as_slice(), b"OpenAction", b"PageLabels", b"StructTreeRoot", b"Dests", b"Threads"] {
        cat.remove(k);
    }
    cat.remove(b"PageMode");
    rebuild(&mut doc, &order)?;
    model::save(&mut doc)
}

/// Several new PDFs, one per group of pages.
pub fn split(bytes: &[u8], groups: &[Vec<usize>]) -> R<Vec<Vec<u8>>> {
    if groups.is_empty() {
        return Err("Choose at least one page range.".into());
    }
    groups.iter().map(|g| extract(bytes, g)).collect()
}

/// Join PDFs in order. Each file gets a bookmark at its first page.
pub fn merge(inputs: &[(String, Vec<u8>)]) -> R<Vec<u8>> {
    if inputs.len() < 2 {
        return Err("Choose at least two PDFs to merge.".into());
    }
    if inputs.len() > limits::MAX_MERGE_FILES {
        return Err(format!("TekPDF merges up to {} files at once.", limits::MAX_MERGE_FILES));
    }
    let mut out = Document::with_version("1.7");
    let mut next_id = 1;
    let mut pages: Vec<ObjectId> = vec![];
    let mut firsts: Vec<(String, ObjectId)> = vec![];
    let mut fields: Vec<Object> = vec![];
    let mut field_names: HashSet<Vec<u8>> = HashSet::new();
    let mut dr: Option<Object> = None;
    for (name, bytes) in inputs {
        let mut d = model::load_editable(bytes).map_err(|e| format!("{name}: {e}"))?;
        d.renumber_objects_with(next_id);
        next_id = d.max_id + 1;
        let ids = model::page_ids(&d);
        for p in &ids {
            materialize(&mut d, *p);
        }
        if let Some(af) = d.catalog().ok().and_then(|c| model::dict_get(&d, c, b"AcroForm")).and_then(|o| o.as_dict().ok()).cloned() {
            if dr.is_none() {
                dr = af.get(b"DR").ok().cloned();
            }
            for f in model::dict_get(&d, &af, b"Fields").and_then(|o| o.as_array().ok()).cloned().unwrap_or_default() {
                // Two files with a field of the same name would share one value; keep them apart.
                if let Ok(fid) = f.as_reference() {
                    if let Ok(fd) = d.get_dictionary_mut(fid) {
                        let base = fd.get(b"T").ok().and_then(|t| t.as_str().ok()).map(|t| t.to_vec()).unwrap_or_default();
                        let mut t = base.clone();
                        let mut k = 2;
                        while !field_names.insert(t.clone()) {
                            t = [base.as_slice(), format!("_{k}").as_bytes()].concat();
                            k += 1;
                        }
                        if t != base {
                            fd.set("T", Object::String(t, lopdf::StringFormat::Literal));
                        }
                    }
                }
                fields.push(f);
            }
        }
        firsts.push((name.clone(), ids[0]));
        pages.extend(ids.iter().copied());
        let root = d.trailer.get(b"Root").ok().and_then(|r| r.as_reference().ok());
        let nodes: HashSet<ObjectId> = page_tree_nodes(&d).into_iter().collect();
        for (id, obj) in std::mem::take(&mut d.objects) {
            if Some(id) == root || nodes.contains(&id) {
                continue;
            }
            out.objects.insert(id, obj);
        }
    }
    out.max_id = next_id;
    let pages_id = out.new_object_id();
    for p in &pages {
        out.get_dictionary_mut(*p).map_err(|e| e.to_string())?.set("Parent", Object::Reference(pages_id));
    }
    out.objects.insert(pages_id, Object::Dictionary(dictionary! {
        "Type" => "Pages",
        "Kids" => pages.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>(),
        "Count" => pages.len() as i64,
    }));
    // One bookmark per source file.
    let outlines_id = out.new_object_id();
    let item_ids: Vec<ObjectId> = firsts.iter().map(|_| out.new_object_id()).collect();
    for (i, (name, first)) in firsts.iter().enumerate() {
        let mut item = dictionary! {
            "Title" => model::text_obj(name),
            "Parent" => Object::Reference(outlines_id),
            "Dest" => vec![Object::Reference(*first), "Fit".into()],
        };
        if i > 0 {
            item.set("Prev", Object::Reference(item_ids[i - 1]));
        }
        if i + 1 < item_ids.len() {
            item.set("Next", Object::Reference(item_ids[i + 1]));
        }
        out.objects.insert(item_ids[i], Object::Dictionary(item));
    }
    out.objects.insert(outlines_id, Object::Dictionary(dictionary! {
        "Type" => "Outlines",
        "First" => Object::Reference(item_ids[0]),
        "Last" => Object::Reference(*item_ids.last().unwrap()),
        "Count" => item_ids.len() as i64,
    }));
    let mut catalog: Dictionary = dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
        "Outlines" => Object::Reference(outlines_id),
    };
    if !fields.is_empty() {
        let mut af = dictionary! { "Fields" => fields, "DA" => Object::string_literal("/Helv 0 Tf 0 g") };
        af.set("DR", dr.unwrap_or_else(|| Object::Dictionary(crate::annots::helv_dr())));
        catalog.set("AcroForm", Object::Dictionary(af));
    }
    let cat_id = out.add_object(Object::Dictionary(catalog));
    out.trailer.set("Root", Object::Reference(cat_id));
    model::sanitize_dangling(&mut out);
    out.prune_objects();
    model::save(&mut out)
}

/// "1-3, 5, 9-" -> zero-based page indices in the order written (repeats dropped).
pub fn parse_page_list(spec: &str, count: usize) -> R<Vec<usize>> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for g in parse_groups(spec, count)? {
        for i in g {
            if seen.insert(i) {
                out.push(i);
            }
        }
    }
    Ok(out)
}

/// "1-3, 5, 9-" -> one group per comma-separated part (used by Split: one file per part).
pub fn parse_groups(spec: &str, count: usize) -> R<Vec<Vec<usize>>> {
    let mut groups = vec![];
    for part in spec.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let bad = || format!("\"{part}\" is not a page range. Use numbers like 1-3, 5, 9-.");
        let num = |s: &str| -> R<usize> {
            let s = s.trim();
            if s.eq_ignore_ascii_case("end") || s.eq_ignore_ascii_case("last") {
                return Ok(count);
            }
            s.parse::<usize>().map_err(|_| bad())
        };
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (if a.trim().is_empty() { 1 } else { num(a)? }, if b.trim().is_empty() { count } else { num(b)? }),
            None => {
                let v = num(part)?;
                (v, v)
            }
        };
        if a == 0 || b == 0 || a > count || b > count {
            return Err(format!("\"{part}\" is outside pages 1 to {count}."));
        }
        let g: Vec<usize> = if a <= b { (a - 1..b).collect() } else { (b - 1..a).rev().collect() };
        groups.push(g);
    }
    if groups.is_empty() {
        return Err("Type at least one page number, for example 1-3, 5.".into());
    }
    Ok(groups)
}

/// Split into files of `every` pages each.
pub fn every_n(count: usize, every: usize) -> R<Vec<Vec<usize>>> {
    if every == 0 {
        return Err("Pages per file must be at least 1.".into());
    }
    Ok((0..count).collect::<Vec<_>>().chunks(every).map(|c| c.to_vec()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_ranges_parse_like_people_write_them() {
        assert_eq!(parse_page_list("1-3, 5", 10).unwrap(), vec![0, 1, 2, 4]);
        assert_eq!(parse_page_list("9-", 10).unwrap(), vec![8, 9]);
        assert_eq!(parse_page_list("-2", 10).unwrap(), vec![0, 1]);
        assert_eq!(parse_page_list("3-1", 10).unwrap(), vec![2, 1, 0]);
        assert_eq!(parse_page_list("2,2,end", 4).unwrap(), vec![1, 3]);
        assert_eq!(parse_groups("1-2;3", 3).unwrap(), vec![vec![0, 1], vec![2]]);
        assert!(parse_page_list("0", 3).is_err());
        assert!(parse_page_list("4", 3).is_err());
        assert!(parse_page_list("abc", 3).is_err());
        assert!(parse_page_list(" ", 3).is_err());
        assert_eq!(every_n(5, 2).unwrap(), vec![vec![0, 1], vec![2, 3], vec![4]]);
        assert!(every_n(5, 0).is_err());
    }
}
