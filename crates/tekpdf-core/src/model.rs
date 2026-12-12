//! Reading and writing the PDF object structure with lopdf (pure Rust, MIT).
//! Everything that changes a document goes: bytes -> lopdf Document -> edit -> bytes.
use std::collections::{BTreeMap, HashMap, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use serde::Serialize;

use crate::limits;

pub type R<T> = Result<T, String>;

/// True when the bytes start like a PDF ("%PDF-" in the first 1 KB, as readers allow).
pub fn looks_like_pdf(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    head.windows(5).any(|w| w == b"%PDF-")
}

pub fn load(bytes: &[u8]) -> R<Document> {
    limits::check_file_size(bytes.len() as u64)?;
    if !looks_like_pdf(bytes) {
        return Err("This file is not a PDF.".into());
    }
    let doc = Document::load_mem(bytes).map_err(|e| format!("This PDF could not be read for editing: {e}"))?;
    limits::check_page_count(doc.get_pages().len())?;
    Ok(doc)
}

/// Load for editing. Password-protected files open for reading only in v0.1.
pub fn load_editable(bytes: &[u8]) -> R<Document> {
    let doc = load(bytes)?;
    if doc.is_encrypted() || doc.was_encrypted() || doc.trailer.has(b"Encrypt") {
        return Err("This PDF is password-protected, so TekPDF opens it read-only. Editing protected files comes in a later version.".into());
    }
    Ok(doc)
}

/// Write a full new file (never an incremental update), dropping a stale linearization hint.
pub fn save(doc: &mut Document) -> R<Vec<u8>> {
    let lin: Vec<ObjectId> = doc.objects.iter().filter(|(_, o)| o.as_dict().map(|d| d.has(b"Linearized")).unwrap_or(false)).map(|(id, _)| *id).collect();
    for id in lin {
        doc.objects.remove(&id);
    }
    doc.trailer.remove(b"Prev");
    doc.trailer.remove(b"XRefStm");
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| format!("Could not write the PDF: {e}"))?;
    Ok(out)
}

pub fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map(|(_, x)| x).unwrap_or(o)
}

pub fn num(doc: &Document, o: &Object) -> Option<f64> {
    deref(doc, o).as_float_f64().ok()
}

pub fn dict_get<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    d.get(key).ok().map(|o| deref(doc, o))
}

pub fn name_of(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<String> {
    dict_get(doc, d, key).and_then(|o| o.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned())
}

/// A normalised [x1, y1, x2, y2] rectangle from a PDF array.
pub fn rect_of(doc: &Document, o: &Object) -> Option<[f64; 4]> {
    let a = deref(doc, o).as_array().ok()?;
    if a.len() != 4 {
        return None;
    }
    let v: Vec<f64> = a.iter().filter_map(|x| num(doc, x)).collect();
    if v.len() != 4 || v.iter().any(|x| !x.is_finite()) {
        return None;
    }
    Some([v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
}

pub fn rect_obj(r: [f64; 4]) -> Object {
    Object::Array(r.iter().map(|v| real(*v)).collect())
}

/// A tidy real number (3 decimals at most).
pub fn real(v: f64) -> Object {
    let r = (v * 1000.0).round() / 1000.0;
    if r.fract() == 0.0 && r.abs() < 1e15 { Object::Integer(r as i64) } else { Object::Real(r) }
}

/// A number for a content stream.
pub fn n(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    let s = format!("{r:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// A PDF text string: plain ASCII stays literal, anything else becomes UTF-16BE with a BOM.
pub fn text_obj(s: &str) -> Object {
    if s.bytes().all(|b| (0x20..0x7f).contains(&b) || b == b'\n' || b == b'\r' || b == b'\t') {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut v = vec![0xfe, 0xff];
        for u in s.encode_utf16() {
            v.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(v, StringFormat::Hexadecimal)
    }
}

/// Decode a PDF text string (UTF-16BE with BOM, UTF-8 with BOM, or PDFDocEncoding ~ Latin-1).
pub fn decode_text(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xfe && b[1] == 0xff {
        let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    if b.starts_with(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(&b[3..]).into_owned();
    }
    b.iter().map(|&c| c as char).collect()
}

pub fn text_of(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<String> {
    dict_get(doc, d, key).and_then(|o| o.as_str().ok()).map(decode_text)
}

/// An attribute a page inherits from its parents (Resources, MediaBox, CropBox, Rotate), as stored.
pub fn inherited_raw(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut cur = doc.get_dictionary(page).ok()?;
    for _ in 0..64 {
        if let Ok(v) = cur.get(key) {
            return Some(v.clone());
        }
        let p = cur.get(b"Parent").ok()?.as_reference().ok()?;
        cur = doc.get_dictionary(p).ok()?;
    }
    None
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PageGeom {
    pub index: usize,
    /// Lower-left corner of the visible box (CropBox, else MediaBox), in PDF points.
    pub x0: f64,
    pub y0: f64,
    /// Unrotated visible size in points.
    pub w: f64,
    pub h: f64,
    /// 0, 90, 180 or 270, clockwise.
    pub rotate: u32,
}

impl PageGeom {
    /// Size as shown on screen (rotation applied).
    pub fn shown(&self) -> (f64, f64) {
        if self.rotate % 180 == 90 { (self.h, self.w) } else { (self.w, self.h) }
    }
}

pub fn norm_rotation(r: i64) -> u32 {
    (((r % 360) + 360) % 360 / 90 * 90) as u32
}

pub fn page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().values().copied().collect()
}

pub fn page_index_map(doc: &Document) -> HashMap<ObjectId, usize> {
    page_ids(doc).into_iter().enumerate().map(|(i, id)| (id, i)).collect()
}

pub fn page_geom(doc: &Document, index: usize, id: ObjectId) -> PageGeom {
    let media = inherited_raw(doc, id, b"MediaBox").and_then(|o| rect_of(doc, &o)).unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let crop = inherited_raw(doc, id, b"CropBox").and_then(|o| rect_of(doc, &o)).map(|c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])]).filter(|c| c[2] > c[0] && c[3] > c[1]).unwrap_or(media);
    let rotate = inherited_raw(doc, id, b"Rotate").and_then(|o| deref(doc, &o).as_i64().ok()).map(norm_rotation).unwrap_or(0);
    let w = (crop[2] - crop[0]).clamp(1.0, limits::MAX_PAGE_SIDE_PT);
    let h = (crop[3] - crop[1]).clamp(1.0, limits::MAX_PAGE_SIDE_PT);
    PageGeom { index, x0: crop[0], y0: crop[1], w, h, rotate }
}

pub fn page_geoms(doc: &Document) -> Vec<PageGeom> {
    page_ids(doc).into_iter().enumerate().map(|(i, id)| page_geom(doc, i, id)).collect()
}

pub fn page_id(doc: &Document, index: usize) -> R<ObjectId> {
    page_ids(doc).get(index).copied().ok_or_else(|| format!("There is no page {}.", index + 1))
}

/// Replace every reference to an object that no longer exists with null, so the file
/// stays self-consistent after pages are removed.
pub fn sanitize_dangling(doc: &mut Document) {
    let live: HashSet<ObjectId> = doc.objects.keys().copied().collect();
    fn fix(o: &mut Object, live: &HashSet<ObjectId>) {
        match o {
            Object::Reference(id) if !live.contains(id) => *o = Object::Null,
            Object::Array(a) => a.iter_mut().for_each(|x| fix(x, live)),
            Object::Dictionary(d) => d.iter_mut().for_each(|(_, x)| fix(x, live)),
            Object::Stream(s) => s.dict.iter_mut().for_each(|(_, x)| fix(x, live)),
            _ => {}
        }
    }
    for o in doc.objects.values_mut() {
        fix(o, &live);
    }
    let mut t = std::mem::take(&mut doc.trailer);
    t.iter_mut().for_each(|(_, x)| fix(x, &live));
    doc.trailer = t;
}

/// The page's Annots array, resolved (empty when there is none).
pub fn annot_refs(doc: &Document, page: ObjectId) -> Vec<Object> {
    doc.get_dictionary(page).ok().and_then(|d| dict_get(doc, d, b"Annots")).and_then(|o| o.as_array().ok()).cloned().unwrap_or_default()
}

/// Make the page's Annots a direct array we can edit, and return it.
pub fn annots_mut(doc: &mut Document, page: ObjectId) -> R<&mut Vec<Object>> {
    let current = annot_refs(doc, page);
    let d = doc.get_dictionary_mut(page).map_err(|e| e.to_string())?;
    d.set("Annots", Object::Array(current));
    d.get_mut(b"Annots").unwrap().as_array_mut().map_err(|e| e.to_string())
}

/// Which page each annotation object lives on.
pub fn annot_page_map(doc: &Document) -> HashMap<ObjectId, usize> {
    let mut m = HashMap::new();
    for (i, p) in page_ids(doc).into_iter().enumerate() {
        for a in annot_refs(doc, p) {
            if let Ok(id) = a.as_reference() {
                m.insert(id, i);
            }
        }
    }
    m
}

/// The catalog's AcroForm dictionary id, made indirect if it was direct.
pub fn acroform_id(doc: &mut Document) -> Option<ObjectId> {
    let root = doc.trailer.get(b"Root").ok()?.as_reference().ok()?;
    let af = doc.get_dictionary(root).ok()?.get(b"AcroForm").ok()?.clone();
    match af {
        Object::Reference(id) => Some(id),
        Object::Dictionary(d) => {
            let id = doc.add_object(Object::Dictionary(d));
            doc.get_dictionary_mut(root).ok()?.set("AcroForm", Object::Reference(id));
            Some(id)
        }
        _ => None,
    }
}

/// UTC timestamp as a PDF date, "D:YYYYMMDDHHmmSSZ".
pub fn pdf_date_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    pdf_date(secs)
}

pub fn pdf_date(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("D:{:04}{:02}{:02}{:02}{:02}{:02}Z", y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// A short unique id for /NM.
pub fn unique_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static C: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{prefix}-{:x}-{:x}", t, C.fetch_add(1, Ordering::Relaxed))
}

/// "#rrggbb" -> 0..1 floats (red when the value is not a colour).
pub fn rgb(hex: &str) -> [f64; 3] {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
        let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
        [p(0), p(2), p(4)]
    } else {
        [0.9, 0.34, 0.23]
    }
}

pub fn objects_by_type(doc: &Document, ty: &[u8]) -> BTreeMap<ObjectId, ()> {
    doc.objects.iter().filter(|(_, o)| o.as_dict().map(|d| d.has_type(ty)).unwrap_or(false)).map(|(id, _)| (*id, ())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_dates_are_tidy() {
        assert_eq!(n(1.0), "1");
        assert_eq!(n(0.1 + 0.2), "0.3");
        assert_eq!(n(-0.0001), "0");
        assert_eq!(n(12.3456), "12.346");
        assert_eq!(pdf_date(0), "D:19700101000000Z");
        assert_eq!(pdf_date(1_797_000_000), "D:20261211144000Z");
        assert_eq!(norm_rotation(-90), 270);
        assert_eq!(norm_rotation(450), 90);
    }

    #[test]
    fn text_strings_round_trip() {
        for s in ["Plain ASCII (with parens)", "Napištu ॐ", ""] {
            let o = text_obj(s);
            assert_eq!(decode_text(o.as_str().unwrap()), s);
        }
        assert_eq!(rgb("#ff0000"), [1.0, 0.0, 0.0]);
        assert!(looks_like_pdf(b"junk%PDF-1.7\n"));
        assert!(!looks_like_pdf(b"PK\x03\x04 a zip"));
    }
}
