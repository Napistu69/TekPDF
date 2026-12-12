//! What a PDF asks to do, and what TekPDF lets it do.
//! Web and mail links open only after the reader confirms the full address. Actions that
//! start programs, open other files, send form data, run scripts or play embedded media are
//! never carried out; they are counted and reported instead.
use lopdf::{Dictionary, Document, Object};
use serde::Serialize;

use crate::model::{self, R};

/// Action types that are never carried out.
pub const BLOCKED: [&str; 12] = ["Launch", "GoToR", "GoToE", "SubmitForm", "ImportData", "JavaScript", "RichMediaExecute", "Movie", "Sound", "Rendition", "GoTo3DView", "Thread"];
/// Annotation types that embed media or 3D and are never played.
pub const MEDIA_ANNOTS: [&str; 5] = ["RichMedia", "Movie", "Sound", "Screen", "3D"];

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub rect: [f64; 4],
    /// "uri" (ask first), "page" (jump), "named" (next/previous page...), "blocked"
    pub kind: String,
    /// The address for "uri", the action type for "blocked", the name for "named".
    pub target: String,
    pub page: Option<usize>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Blocked {
    pub action: String,
    pub place: String,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub blocked: Vec<Blocked>,
    pub javascript: bool,
    pub embedded_files: usize,
    pub media: usize,
}

/// Accept only http, https and mailto addresses without control characters or spaces.
pub fn check_url(url: &str) -> R<String> {
    let u = url.trim();
    if u.is_empty() || u.len() > 4096 {
        return Err("That link has no usable address.".into());
    }
    // PDF link addresses are plain ASCII; anything else (hidden direction marks, look-alike
    // letters, spaces, control characters) is refused.
    if !u.is_ascii() || u.chars().any(|c| c.is_ascii_control() || c == ' ') {
        return Err("That link contains hidden or unusual characters, so TekPDF will not open it.".into());
    }
    let lower = u.to_ascii_lowercase();
    let ok = (lower.starts_with("https://") || lower.starts_with("http://")) && u.split_once("://").map(|(_, rest)| !rest.is_empty() && !rest.starts_with('/')).unwrap_or(false);
    let mail = lower.starts_with("mailto:") && u.len() > 7;
    if ok || mail {
        Ok(u.to_string())
    } else {
        let scheme = u.split(':').next().unwrap_or("");
        Err(format!("TekPDF only opens web (http, https) and email (mailto) links. This one uses \"{scheme}:\" and was blocked."))
    }
}

/// Look a name up in a PDF name tree.
fn name_tree_lookup<'a>(doc: &'a Document, node: &'a Dictionary, key: &[u8], depth: u32) -> Option<&'a Object> {
    if depth > 32 {
        return None;
    }
    if let Some(names) = model::dict_get(doc, node, b"Names").and_then(|n| n.as_array().ok()) {
        for pair in names.chunks(2) {
            if pair.len() == 2 && model::deref(doc, &pair[0]).as_str().ok() == Some(key) {
                return Some(model::deref(doc, &pair[1]));
            }
        }
    }
    for kid in model::dict_get(doc, node, b"Kids").and_then(|k| k.as_array().ok())? {
        if let Ok(kd) = model::deref(doc, kid).as_dict() {
            if let Some(v) = name_tree_lookup(doc, kd, key, depth + 1) {
                return Some(v);
            }
        }
    }
    None
}

/// The page a destination points at (explicit array, or a named destination).
pub fn dest_page(doc: &Document, dest: &Object) -> Option<usize> {
    let dest = model::deref(doc, dest);
    let arr = match dest {
        Object::Array(a) => a.clone(),
        Object::Name(nm) => {
            let d = doc.catalog().ok().and_then(|c| model::dict_get(doc, c, b"Dests")).and_then(|d| d.as_dict().ok())?;
            let v = model::dict_get(doc, d, nm)?;
            match v { Object::Array(a) => a.clone(), Object::Dictionary(dd) => model::dict_get(doc, dd, b"D")?.as_array().ok()?.clone(), _ => return None }
        }
        Object::String(s, _) => {
            let names = doc.catalog().ok().and_then(|c| model::dict_get(doc, c, b"Names")).and_then(|n| n.as_dict().ok())?;
            let tree = model::dict_get(doc, names, b"Dests")?.as_dict().ok()?;
            match name_tree_lookup(doc, tree, s, 0)? { Object::Array(a) => a.clone(), Object::Dictionary(dd) => model::dict_get(doc, dd, b"D")?.as_array().ok()?.clone(), _ => return None }
        }
        _ => return None,
    };
    match arr.first()? {
        Object::Reference(id) => model::page_index_map(doc).get(id).copied(),
        Object::Integer(i) if *i >= 0 => Some(*i as usize), // remote-style index
        _ => None,
    }
}

/// What an action dictionary would do: (kind, target, page).
pub fn classify(doc: &Document, action: &Dictionary) -> (String, String, Option<usize>) {
    let s = model::name_of(doc, action, b"S").unwrap_or_default();
    match s.as_str() {
        "URI" => {
            let raw = model::dict_get(doc, action, b"URI").and_then(|u| u.as_str().ok()).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
            match check_url(&raw) {
                Ok(u) => ("uri".into(), u, None),
                Err(_) => ("blocked".into(), format!("URI ({})", raw.split(':').next().unwrap_or("")), None),
            }
        }
        "GoTo" => {
            let page = action.get(b"D").ok().and_then(|d| dest_page(doc, d));
            ("page".into(), String::new(), page)
        }
        "Named" => ("named".into(), model::name_of(doc, action, b"N").unwrap_or_default(), None),
        other if BLOCKED.contains(&other) => ("blocked".into(), other.to_string(), None),
        "" => ("none".into(), String::new(), None),
        other => ("ignored".into(), other.to_string(), None),
    }
}

/// Every link on a page, classified.
pub fn links(doc: &Document, page: usize) -> Vec<Link> {
    let Ok(pid) = model::page_id(doc, page) else { return vec![] };
    let mut out = vec![];
    for a in model::annot_refs(doc, pid) {
        let Ok(d) = model::deref(doc, &a).as_dict() else { continue };
        if model::name_of(doc, d, b"Subtype").as_deref() != Some("Link") {
            continue;
        }
        let Some(rect) = d.get(b"Rect").ok().and_then(|r| model::rect_of(doc, r)) else { continue };
        let (kind, target, page) = if let Some(act) = model::dict_get(doc, d, b"A").and_then(|x| x.as_dict().ok()) {
            classify(doc, act)
        } else if let Ok(dest) = d.get(b"Dest") {
            ("page".into(), String::new(), dest_page(doc, dest))
        } else {
            continue;
        };
        if kind == "none" || kind == "ignored" || (kind == "page" && page.is_none()) {
            continue;
        }
        out.push(Link { rect, kind, target, page });
    }
    out
}

fn scan_action(doc: &Document, o: &Object, place: &str, r: &mut Report, depth: u32) {
    if depth > 16 {
        return;
    }
    match model::deref(doc, o) {
        Object::Dictionary(a) => {
            let (kind, target, _) = classify(doc, a);
            if kind == "blocked" {
                if target == "JavaScript" {
                    r.javascript = true;
                }
                r.blocked.push(Blocked { action: target, place: place.to_string() });
            }
            if let Ok(next) = a.get(b"Next") {
                scan_action(doc, next, place, r, depth + 1);
            }
        }
        Object::Array(items) => items.iter().for_each(|x| if matches!(model::deref(doc, x), Object::Dictionary(_)) { scan_action(doc, x, place, r, depth + 1) }),
        _ => {}
    }
}

fn scan_aa(doc: &Document, d: &Dictionary, place: &str, r: &mut Report) {
    if let Some(aa) = model::dict_get(doc, d, b"AA").and_then(|x| x.as_dict().ok()) {
        for (_, v) in aa.iter() {
            scan_action(doc, v, place, r, 0);
        }
    }
}

/// Scan the whole document for actions TekPDF refuses to run.
pub fn scan(doc: &Document) -> Report {
    let mut r = Report::default();
    if let Ok(cat) = doc.catalog() {
        if let Ok(oa) = cat.get(b"OpenAction") {
            if matches!(model::deref(doc, oa), Object::Dictionary(_)) {
                scan_action(doc, oa, "when the file opens", &mut r, 0);
            }
        }
        scan_aa(doc, cat, "document events", &mut r);
        if let Some(names) = model::dict_get(doc, cat, b"Names").and_then(|n| n.as_dict().ok()) {
            if names.has(b"JavaScript") {
                r.javascript = true;
                r.blocked.push(Blocked { action: "JavaScript".into(), place: "document scripts".into() });
            }
            if let Some(ef) = model::dict_get(doc, names, b"EmbeddedFiles").and_then(|e| e.as_dict().ok()) {
                r.embedded_files = count_names(doc, ef, 0);
            }
        }
    }
    for (pi, pid) in model::page_ids(doc).into_iter().enumerate() {
        let place = format!("page {}", pi + 1);
        if let Ok(pd) = doc.get_dictionary(pid) {
            scan_aa(doc, pd, &place, &mut r);
        }
        for a in model::annot_refs(doc, pid) {
            let Ok(d) = model::deref(doc, &a).as_dict() else { continue };
            let sub = model::name_of(doc, d, b"Subtype").unwrap_or_default();
            if MEDIA_ANNOTS.contains(&sub.as_str()) {
                r.media += 1;
                r.blocked.push(Blocked { action: sub.clone(), place: place.clone() });
            }
            if let Ok(act) = d.get(b"A") {
                scan_action(doc, act, &place, &mut r, 0);
            }
            scan_aa(doc, d, &place, &mut r);
        }
    }
    r
}

fn count_names(doc: &Document, node: &Dictionary, depth: u32) -> usize {
    if depth > 32 {
        return 0;
    }
    let here = model::dict_get(doc, node, b"Names").and_then(|n| n.as_array().ok()).map(|a| a.len() / 2).unwrap_or(0);
    here + model::dict_get(doc, node, b"Kids").and_then(|k| k.as_array().ok()).map(|kids| kids.iter().filter_map(|k| model::deref(doc, k).as_dict().ok()).map(|kd| count_names(doc, kd, depth + 1)).sum()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mail_links_pass() {
        assert_eq!(check_url(" https://overseer.ae/tools ").unwrap(), "https://overseer.ae/tools");
        assert!(check_url("http://example.com").is_ok());
        assert!(check_url("mailto:weaver@overseer.ae").is_ok());
        for bad in ["javascript:alert(1)", "file:///C:/Windows/System32/calc.exe", "ftp://x", "https://", "https:///x", "data:text/html,hi", "smb://host/share", "https://evil.example/\u{202e}gpj.exe", "https://a b", ""] {
            assert!(check_url(bad).is_err(), "{bad} should be blocked");
        }
    }
}
