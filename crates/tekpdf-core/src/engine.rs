//! PDFium: drawing pages, finding text, reading the outline. TekPDF binds at run time to
//! the pinned, script-free PDFium build named in pdfium.lock.json, and refuses any other
//! library file (its SHA-256 must match the pin), so a swapped DLL cannot slip in a build
//! that runs PDF JavaScript.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pdfium_render::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::limits;
use crate::model::R;

pub const LOCK: &str = include_str!("../../../pdfium.lock.json");

pub type Doc = PdfDocument<'static>;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInfo {
    pub path: String,
    pub sha256: String,
    pub release: String,
    pub version: String,
    pub platform: String,
}

/// This build's platform key in pdfium.lock.json.
pub fn platform_key() -> &'static str {
    if cfg!(windows) {
        "win-x64"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") { "mac-arm64" } else { "mac-x64" }
    } else {
        "linux-x64"
    }
}

fn lock() -> serde_json::Value {
    serde_json::from_str(LOCK).expect("pdfium.lock.json is valid JSON")
}

pub fn lib_name() -> String {
    lock()["platforms"][platform_key()]["libName"].as_str().unwrap_or("pdfium").to_string()
}

fn pinned_sha() -> String {
    lock()["platforms"][platform_key()]["libSha256"].as_str().unwrap_or_default().to_string()
}

/// Where the library may live, in order: TEKPDF_PDFIUM_DIR, beside the program,
/// macOS Resources, Linux lib folders, then this source tree's vendor/ folder (dev and tests).
pub fn candidates() -> Vec<PathBuf> {
    let name = lib_name();
    let mut dirs: Vec<PathBuf> = vec![];
    if let Ok(d) = std::env::var("TEKPDF_PDFIUM_DIR") {
        dirs.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
            dirs.push(dir.join("../Resources"));
            dirs.push(dir.join("../lib/TekPDF"));
            dirs.push(dir.join("../lib/tekpdf"));
        }
    }
    let dir = lock()["platforms"][platform_key()]["dir"].as_str().unwrap_or_default().to_string();
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/pdfium").join(dir));
    dirs.into_iter().map(|d| d.join(&name)).collect()
}

pub fn sha256_file(p: &Path) -> R<String> {
    let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(format!("{:x}", Sha256::digest(&bytes)))
}

/// The first candidate that exists and matches the pin.
pub fn locate() -> R<LibraryInfo> {
    let want = pinned_sha();
    let l = lock();
    let mut tried = vec![];
    for c in candidates() {
        if !c.is_file() {
            continue;
        }
        let got = sha256_file(&c)?;
        if got == want {
            return Ok(LibraryInfo {
                path: c.display().to_string(),
                sha256: got,
                release: l["release"].as_str().unwrap_or_default().into(),
                version: l["version"].as_str().unwrap_or_default().into(),
                platform: platform_key().into(),
            });
        }
        tried.push(format!("{} (SHA-256 {got} is not the pinned build)", c.display()));
    }
    Err(if tried.is_empty() {
        format!("The PDF engine ({}) is missing. Reinstall TekPDF, or put the file beside TekPDF.", lib_name())
    } else {
        format!("The PDF engine file was refused because it is not the pinned, script-free build: {}", tried.join("; "))
    })
}

static PDFIUM: OnceLock<Result<(Pdfium, LibraryInfo), String>> = OnceLock::new();

pub fn pdfium() -> R<&'static Pdfium> {
    PDFIUM.get_or_init(|| {
        let info = locate()?;
        let b = Pdfium::bind_to_library(&info.path).map_err(|e| format!("The PDF engine would not start: {e}"))?;
        Ok((Pdfium::new(b), info))
    }).as_ref().map(|(p, _)| p).map_err(|e| e.clone())
}

pub fn library_info() -> R<LibraryInfo> {
    pdfium()?;
    Ok(PDFIUM.get().unwrap().as_ref().unwrap().1.clone())
}

fn err(e: PdfiumError) -> String {
    match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => "PASSWORD".into(),
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError) => "This file is damaged or is not a PDF.".into(),
        other => format!("The PDF engine could not read this file: {other:?}"),
    }
}

/// Open bytes with PDFium. A wrong or missing password gives the error "PASSWORD".
pub fn open(bytes: Vec<u8>, password: Option<&str>) -> R<Doc> {
    limits::check_file_size(bytes.len() as u64)?;
    let doc = pdfium()?.load_pdf_from_byte_vec(bytes, password).map_err(err)?;
    limits::check_page_count(doc.pages().len() as usize)?;
    Ok(doc)
}

pub fn page_count(doc: &Doc) -> usize {
    doc.pages().len() as usize
}

/// (width, height, rotation) as PDFium sees each page, for files lopdf cannot read.
pub fn page_sizes(doc: &Doc) -> Vec<(f64, f64, u32)> {
    doc.pages().iter().map(|p| {
        let rot = match p.rotation() { Ok(PdfPageRenderRotation::Degrees90) => 90, Ok(PdfPageRenderRotation::Degrees180) => 180, Ok(PdfPageRenderRotation::Degrees270) => 270, _ => 0 };
        (p.width().value as f64, p.height().value as f64, rot)
    }).collect()
}

fn page(doc: &Doc, index: usize) -> R<PdfPage<'_>> {
    doc.pages().get(index as PdfPageIndex).map_err(|_| format!("There is no page {}.", index + 1))
}

/// Draw one page into a `w` x `h` RGBA bitmap (rotation applied, annotations and form values shown).
pub fn render(doc: &Doc, index: usize, w: u32, h: u32) -> R<Vec<u8>> {
    limits::check_render(w, h)?;
    let p = page(doc, index)?;
    let cfg = PdfRenderConfig::new()
        .set_fixed_size(w as Pixels, h as Pixels)
        .render_form_data(true)
        .render_annotations(true)
        .set_clear_color(PdfColor::WHITE);
    let bmp = p.render_with_config(&cfg).map_err(|e| format!("Page {} could not be drawn: {e:?}", index + 1))?;
    let px = bmp.as_rgba_bytes();
    if px.len() != (w as usize) * (h as usize) * 4 {
        return Err(format!("Page {} came back the wrong size.", index + 1));
    }
    Ok(px)
}

fn rect4(r: PdfRect) -> [f64; 4] {
    [r.left().value as f64, r.bottom().value as f64, r.right().value as f64, r.top().value as f64]
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub rects: Vec<[f64; 4]>,
    pub context: String,
}

fn context_for(all: &str, query: &str, nth: usize, case: bool) -> String {
    let (hay, needle) = if case { (all.to_string(), query.to_string()) } else { (all.to_lowercase(), query.to_lowercase()) };
    let chars: Vec<char> = all.chars().collect();
    let hay_chars: Vec<char> = hay.chars().collect();
    let nchars: Vec<char> = needle.chars().collect();
    let mut found = 0;
    let mut i = 0;
    while nchars.len() <= hay_chars.len() && i + nchars.len() <= hay_chars.len() {
        if hay_chars[i..i + nchars.len()] == nchars[..] {
            if found == nth {
                let a = i.saturating_sub(30);
                let b = (i + nchars.len() + 30).min(chars.len());
                let s: String = chars[a..b].iter().collect();
                return s.split_whitespace().collect::<Vec<_>>().join(" ");
            }
            found += 1;
            i += nchars.len().max(1);
        } else {
            i += 1;
        }
    }
    query.to_string()
}

/// Every match of `query`, page by page, with highlight boxes and a little context.
pub fn search(doc: &Doc, query: &str, match_case: bool, whole_word: bool) -> R<Vec<Hit>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let opts = PdfSearchOptions::new().match_case(match_case).match_whole_word(whole_word);
    let mut hits = vec![];
    for (pi, p) in doc.pages().iter().enumerate() {
        let Ok(text) = p.text() else { continue };
        let all = text.all();
        let Ok(s) = text.search(q, &opts) else { continue };
        let mut nth = 0;
        while let Some(segs) = s.find_next() {
            let rects: Vec<[f64; 4]> = segs.iter().map(|seg| rect4(seg.bounds())).collect();
            hits.push(Hit { page: pi, rects, context: context_for(&all, q, nth, match_case) });
            nth += 1;
            if hits.len() >= limits::MAX_SEARCH_HITS {
                return Ok(hits);
            }
        }
    }
    Ok(hits)
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Selection {
    pub rects: Vec<[f64; 4]>,
    pub text: String,
}

/// Text between two points on a page, in reading order, as one box per line, the way a
/// mouse drag selects text. Points are PDF page coordinates.
pub fn select_text(doc: &Doc, index: usize, a: [f64; 2], b: [f64; 2]) -> R<Selection> {
    let p = page(doc, index)?;
    let text = p.text().map_err(|e| format!("No text on this page: {e:?}"))?;
    let chars: Vec<(char, [f64; 4])> = text.chars().iter().filter_map(|c| {
        let ch = c.unicode_char()?;
        let r = c.loose_bounds().ok().map(rect4)?;
        Some((ch, r))
    }).collect();
    if chars.is_empty() {
        return Ok(Selection { rects: vec![], text: String::new() });
    }
    let nearest = |pt: [f64; 2]| -> usize {
        let mut best = (f64::MAX, 0);
        for (i, (ch, r)) in chars.iter().enumerate() {
            if ch.is_whitespace() || r[2] <= r[0] {
                continue;
            }
            let dx = if pt[0] < r[0] { r[0] - pt[0] } else if pt[0] > r[2] { pt[0] - r[2] } else { 0.0 };
            let dy = if pt[1] < r[1] { r[1] - pt[1] } else if pt[1] > r[3] { pt[1] - r[3] } else { 0.0 };
            let d = dx * dx + dy * dy * 4.0;
            if d < best.0 {
                best = (d, i);
            }
        }
        best.1
    };
    let (mut i, mut j) = (nearest(a), nearest(b));
    if i > j {
        std::mem::swap(&mut i, &mut j);
    }
    let mut lines: Vec<[f64; 4]> = vec![];
    let mut s = String::new();
    for (ch, r) in &chars[i..=j] {
        s.push(*ch);
        if ch.is_whitespace() || r[2] <= r[0] || r[3] <= r[1] {
            continue;
        }
        match lines.last_mut() {
            Some(l) if (r[1] - l[1]).abs() < (l[3] - l[1]) * 0.5 && r[0] >= l[0] - 1.0 => {
                *l = [l[0].min(r[0]), l[1].min(r[1]), l[2].max(r[2]), l[3].max(r[3])];
            }
            _ => lines.push(*r),
        }
    }
    Ok(Selection { rects: lines, text: s.trim().to_string() })
}

/// All text on one page.
pub fn page_text(doc: &Doc, index: usize) -> R<String> {
    Ok(page(doc, index)?.text().map(|t| t.all()).unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<usize>,
    pub level: usize,
}

/// The bookmarks, depth first.
pub fn outline(doc: &Doc) -> Vec<OutlineItem> {
    let mut out = vec![];
    fn walk(b: Option<PdfBookmark<'_>>, level: usize, out: &mut Vec<OutlineItem>) {
        let mut cur = b;
        while let Some(bm) = cur {
            if out.len() >= 10_000 || level > 32 {
                return;
            }
            let page = bm.destination().and_then(|d| d.page_index().ok()).or_else(|| {
                bm.action().and_then(|a| a.as_local_destination_action().and_then(|l| l.destination().ok()).and_then(|d| d.page_index().ok()))
            }).map(|i| i as usize);
            out.push(OutlineItem { title: bm.title().unwrap_or_default().trim().to_string(), page, level });
            walk(bm.first_child(), level + 1, out);
            cur = bm.next_sibling();
        }
    }
    walk(doc.bookmarks().root(), 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_finds_the_nth_match() {
        let t = "one fox two FOX three fox";
        assert_eq!(context_for(t, "fox", 1, false), t);
        assert_eq!(context_for(t, "fox", 1, true), t);
        assert_eq!(context_for(t, "zzz", 0, false), "zzz");
    }

    #[test]
    fn the_pin_file_covers_every_release_platform() {
        let l = lock();
        for k in ["win-x64", "linux-x64", "mac-arm64", "mac-x64"] {
            let p = &l["platforms"][k];
            assert_eq!(p["sha256"].as_str().unwrap().len(), 64, "{k}");
            assert_eq!(p["libSha256"].as_str().unwrap().len(), 64, "{k}");
        }
        assert!(l["requiredArgs"].as_array().unwrap().iter().any(|a| a == "pdf_enable_v8 = false"));
    }
}
