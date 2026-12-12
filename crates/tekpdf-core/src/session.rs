//! Open documents. Each one is held as bytes (plus a PDFium handle for drawing and search).
//! An edit loads the bytes into lopdf, changes them, writes new bytes and re-opens PDFium,
//! keeping the old bytes for Undo. Nothing touches the file on disk until Save.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::annots::{self, AnnotInfo, NewAnnot};
use crate::engine::{self, Doc, Hit, OutlineItem, Selection};
use crate::files::atomic_write;
use crate::forms::{self, FormInfo};
use crate::limits;
use crate::model::{self, PageGeom, R};
use crate::pages;
use crate::reading;
use crate::security::{self, Link, Report};

/// Most bytes kept for Undo across one document's history.
const MAX_UNDO_BYTES: usize = 512 * 1024 * 1024;

pub struct OpenDoc {
    pub path: Option<PathBuf>,
    pub name: String,
    pub bytes: Vec<u8>,
    pdf: Doc,
    password: Option<String>,
    undo: Vec<Vec<u8>>,
    redo: Vec<Vec<u8>>,
    pub dirty: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocInfo {
    pub id: u32,
    pub name: String,
    pub path: Option<String>,
    pub size: usize,
    pub pages: Vec<PageGeom>,
    pub outline: Vec<OutlineItem>,
    pub form: FormInfo,
    pub annotations: Vec<AnnotInfo>,
    pub security: Report,
    pub dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Why editing is off for this file (password-protected, or a structure only PDFium can read).
    pub read_only: Option<String>,
}

#[derive(Default)]
pub struct Session {
    next: u32,
    docs: HashMap<u32, OpenDoc>,
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled.pdf".into())
}

pub fn read_pdf_file(p: &Path) -> R<Vec<u8>> {
    let meta = std::fs::metadata(p).map_err(|e| format!("Could not open {}: {e}", p.display()))?;
    if meta.is_dir() {
        return Err(format!("{} is a folder.", p.display()));
    }
    limits::check_file_size(meta.len())?;
    let bytes = std::fs::read(p).map_err(|e| format!("Could not open {}: {e}", p.display()))?;
    if !model::looks_like_pdf(&bytes) {
        return Err(format!("{} is not a PDF.", file_name(p)));
    }
    Ok(bytes)
}

impl Session {
    pub fn new() -> Session {
        Session::default()
    }

    fn get(&self, id: u32) -> R<&OpenDoc> {
        self.docs.get(&id).ok_or_else(|| "That document is closed.".to_string())
    }

    fn get_mut(&mut self, id: u32) -> R<&mut OpenDoc> {
        self.docs.get_mut(&id).ok_or_else(|| "That document is closed.".to_string())
    }

    /// Open bytes as a new tab. A wrong or missing password fails with "PASSWORD".
    pub fn open_bytes(&mut self, name: &str, path: Option<PathBuf>, bytes: Vec<u8>, password: Option<String>, dirty: bool) -> R<DocInfo> {
        if !model::looks_like_pdf(&bytes) {
            return Err(format!("{name} is not a PDF."));
        }
        let pdf = engine::open(bytes.clone(), password.as_deref())?;
        self.next += 1;
        let id = self.next;
        self.docs.insert(id, OpenDoc { path, name: name.to_string(), bytes, pdf, password, undo: vec![], redo: vec![], dirty });
        self.info(id)
    }

    pub fn open_path(&mut self, path: &Path, password: Option<String>) -> R<DocInfo> {
        let bytes = read_pdf_file(path)?;
        self.open_bytes(&file_name(path), Some(path.to_path_buf()), bytes, password, false)
    }

    /// The tab already showing this file, if any.
    pub fn find_path(&self, path: &Path) -> Option<u32> {
        self.docs.iter().find(|(_, d)| d.path.as_deref() == Some(path)).map(|(id, _)| *id)
    }

    pub fn close(&mut self, id: u32) {
        self.docs.remove(&id);
    }

    pub fn ids(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.docs.keys().copied().collect();
        v.sort_unstable();
        v
    }

    pub fn info(&self, id: u32) -> R<DocInfo> {
        let d = self.get(id)?;
        let outline = engine::outline(&d.pdf);
        let (pages, form, annotations, security, read_only) = match model::load_editable(&d.bytes) {
            Ok(doc) => (model::page_geoms(&doc), forms::read(&doc), annots::list(&doc), security::scan(&doc), None),
            Err(e) => {
                let pages = engine::page_sizes(&d.pdf).into_iter().enumerate().map(|(i, (w, h, rotate))| {
                    // PDFium reports the size as shown; store it unrotated like lopdf does.
                    let (w, h) = if rotate % 180 == 90 { (h, w) } else { (w, h) };
                    PageGeom { index: i, x0: 0.0, y0: 0.0, w, h, rotate }
                }).collect();
                let sec = model::load(&d.bytes).map(|doc| security::scan(&doc)).unwrap_or_default();
                (pages, FormInfo { fields: vec![], xfa: false, signed: false }, vec![], sec, Some(e))
            }
        };
        Ok(DocInfo {
            id,
            name: d.name.clone(),
            path: d.path.as_ref().map(|p| p.display().to_string()),
            size: d.bytes.len(),
            pages,
            outline,
            form,
            annotations,
            security,
            dirty: d.dirty,
            can_undo: !d.undo.is_empty(),
            can_redo: !d.redo.is_empty(),
            read_only,
        })
    }

    /// Page pixels: 8-byte header (width, height as little-endian u32) then RGBA.
    pub fn render(&self, id: u32, page: usize, w: u32, h: u32, mode: &str) -> R<Vec<u8>> {
        let d = self.get(id)?;
        let mut px = engine::render(&d.pdf, page, w, h)?;
        reading::apply(mode, &mut px);
        let mut out = Vec::with_capacity(px.len() + 8);
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(&px);
        Ok(out)
    }

    pub fn search(&self, id: u32, q: &str, case: bool, whole: bool) -> R<Vec<Hit>> {
        engine::search(&self.get(id)?.pdf, q, case, whole)
    }

    pub fn select_text(&self, id: u32, page: usize, a: [f64; 2], b: [f64; 2]) -> R<Selection> {
        engine::select_text(&self.get(id)?.pdf, page, a, b)
    }

    pub fn page_text(&self, id: u32, page: usize) -> R<String> {
        engine::page_text(&self.get(id)?.pdf, page)
    }

    pub fn links(&self, id: u32, page: usize) -> R<Vec<Link>> {
        let d = self.get(id)?;
        Ok(model::load(&d.bytes).map(|doc| security::links(&doc, page)).unwrap_or_default())
    }

    pub fn bytes(&self, id: u32) -> R<&[u8]> {
        Ok(&self.get(id)?.bytes)
    }

    /// Swap in new bytes as one undoable step.
    pub fn replace(&mut self, id: u32, new: Vec<u8>) -> R<DocInfo> {
        let d = self.get_mut(id)?;
        let pdf = engine::open(new.clone(), d.password.as_deref())?;
        let old = std::mem::replace(&mut d.bytes, new);
        d.pdf = pdf;
        d.undo.push(old);
        while d.undo.len() > limits::MAX_UNDO || (d.undo.len() > 1 && d.undo.iter().map(|u| u.len()).sum::<usize>() > MAX_UNDO_BYTES) {
            d.undo.remove(0);
        }
        d.redo.clear();
        d.dirty = true;
        self.info(id)
    }

    /// Run an edit on the object structure.
    pub fn edit<F: FnOnce(&mut lopdf::Document) -> R<()>>(&mut self, id: u32, f: F) -> R<DocInfo> {
        let mut doc = model::load_editable(&self.get(id)?.bytes)?;
        f(&mut doc)?;
        let new = model::save(&mut doc)?;
        self.replace(id, new)
    }

    pub fn add_annotation(&mut self, id: u32, a: &NewAnnot) -> R<DocInfo> {
        self.edit(id, |doc| annots::add(doc, a).map(|_| ()))
    }

    pub fn delete_annotation(&mut self, id: u32, page: usize, index: usize) -> R<DocInfo> {
        self.edit(id, |doc| annots::delete(doc, page, index))
    }

    pub fn set_annotation_text(&mut self, id: u32, page: usize, index: usize, text: &str) -> R<DocInfo> {
        self.edit(id, |doc| annots::set_contents(doc, page, index, text))
    }

    pub fn fill_field(&mut self, id: u32, name: &str, value: &str) -> R<DocInfo> {
        self.edit(id, |doc| forms::set_value(doc, name, value))
    }

    pub fn rotate(&mut self, id: u32, pages_: &[usize], degrees: i64) -> R<DocInfo> {
        let new = pages::rotate(&self.get(id)?.bytes, pages_, degrees)?;
        self.replace(id, new)
    }

    pub fn delete_pages(&mut self, id: u32, pages_: &[usize]) -> R<DocInfo> {
        let new = pages::delete(&self.get(id)?.bytes, pages_)?;
        self.replace(id, new)
    }

    pub fn reorder(&mut self, id: u32, order: &[usize]) -> R<DocInfo> {
        let new = pages::reorder(&self.get(id)?.bytes, order)?;
        self.replace(id, new)
    }

    pub fn undo(&mut self, id: u32) -> R<DocInfo> {
        let d = self.get_mut(id)?;
        let prev = d.undo.pop().ok_or("Nothing to undo.")?;
        let pdf = engine::open(prev.clone(), d.password.as_deref())?;
        d.redo.push(std::mem::replace(&mut d.bytes, prev));
        d.pdf = pdf;
        d.dirty = true;
        self.info(id)
    }

    pub fn redo(&mut self, id: u32) -> R<DocInfo> {
        let d = self.get_mut(id)?;
        let next = d.redo.pop().ok_or("Nothing to redo.")?;
        let pdf = engine::open(next.clone(), d.password.as_deref())?;
        d.undo.push(std::mem::replace(&mut d.bytes, next));
        d.pdf = pdf;
        d.dirty = true;
        self.info(id)
    }

    /// Save to `path` (or the file it came from) with an atomic write.
    pub fn save(&mut self, id: u32, path: Option<&Path>) -> R<DocInfo> {
        let d = self.get_mut(id)?;
        let target = path.map(Path::to_path_buf).or_else(|| d.path.clone()).ok_or("Choose where to save this PDF.")?;
        atomic_write(&target, &d.bytes)?;
        d.name = file_name(&target);
        d.path = Some(target);
        d.dirty = false;
        self.info(id)
    }

    /// A flattened copy: form values and markup burned into the pages.
    pub fn flattened_copy(&self, id: u32) -> R<(Vec<u8>, usize)> {
        let mut doc = model::load_editable(&self.get(id)?.bytes)?;
        let n = forms::flatten(&mut doc)?;
        Ok((model::save(&mut doc)?, n))
    }

    pub fn extract(&self, id: u32, pages_: &[usize]) -> R<Vec<u8>> {
        pages::extract(&self.get(id)?.bytes, pages_)
    }

    pub fn split(&self, id: u32, groups: &[Vec<usize>]) -> R<Vec<Vec<u8>>> {
        pages::split(&self.get(id)?.bytes, groups)
    }

    pub fn page_count(&self, id: u32) -> R<usize> {
        Ok(engine::page_count(&self.get(id)?.pdf))
    }
}

/// Merge files from disk in order.
pub fn merge_paths(paths: &[PathBuf]) -> R<Vec<u8>> {
    let inputs = paths.iter().map(|p| Ok((file_name(p), read_pdf_file(p)?))).collect::<R<Vec<_>>>()?;
    pages::merge(&inputs)
}

/// Write several outputs beside `base` ("Report.pdf" -> "Report-part1.pdf", ...), never overwriting.
pub fn write_parts(base: &Path, parts: &[Vec<u8>]) -> R<Vec<PathBuf>> {
    let dir = base.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stem = base.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "part".into());
    let mut out = vec![];
    for (i, b) in parts.iter().enumerate() {
        let mut p = dir.join(format!("{stem}-part{}.pdf", i + 1));
        let mut k = 2;
        while p.exists() {
            p = dir.join(format!("{stem}-part{} ({k}).pdf", i + 1));
            k += 1;
        }
        atomic_write(&p, b)?;
        out.push(p);
    }
    Ok(out)
}
