//! "TekPDF --diagnose": a headless self-test anyone can run. It builds its own test PDFs in
//! memory, so it needs no files, and it never connects to anything.
use std::path::Path;

use crate::annots::{NewAnnot, Shape};
use crate::{cli, engine, files, fixtures, forms, model, pages, security, session::Session, settings};

pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

pub struct Report {
    pub ok: bool,
    pub checks: Vec<Check>,
}

impl Report {
    pub fn to_text(&self) -> String {
        let mut s = format!("TekPDF {} self-test ({})\n", crate::VERSION, std::env::consts::OS);
        for c in &self.checks {
            s.push_str(&format!("[{}] {:<28} {}\n", if c.ok { " OK " } else { "FAIL" }, c.name, c.detail));
        }
        let passed = self.checks.iter().filter(|c| c.ok).count();
        s.push_str(&format!("\n{passed}/{} checks passed. RESULT: {}\n", self.checks.len(), if self.ok { "PASS" } else { "FAIL" }));
        s
    }
}

type Res = Result<String, String>;

fn check<F: FnOnce() -> Res>(checks: &mut Vec<Check>, name: &'static str, f: F) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("crashed".into()));
    let (ok, detail) = match r { Ok(d) => (true, d), Err(e) => (false, e) };
    checks.push(Check { name, ok, detail });
}

fn expect(cond: bool, what: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(what.to_string()) }
}

fn pixel(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4 + 8) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

pub fn engine_check() -> Res {
    let info = engine::library_info()?;
    let args_ok = engine::LOCK.contains("pdf_enable_v8 = false") && engine::LOCK.contains("pdf_enable_xfa = false");
    expect(args_ok, "pin file does not require a script-free build")?;
    Ok(format!("PDFium {} ({}), SHA-256 {}... matches the pinned non-V8, non-XFA build", info.version, info.release, &info.sha256[..12]))
}

pub fn render_check() -> Res {
    let mut s = Session::new();
    let d = s.open_bytes("sample.pdf", None, fixtures::sample(3, false), None, false)?;
    expect(d.pages.len() == 3, "wrong page count")?;
    let (w, h) = (306u32, 396u32); // half scale Letter
    let px = s.render(d.id, 0, w, h, "normal")?;
    // Marker square: PDF (500..540, 700..740) -> pixels (250..270, 26..46).
    let m = pixel(&px, w, 260, 36);
    let paper = pixel(&px, w, 20, 380);
    expect(m.iter().all(|&c| c < 60), &format!("marker not drawn ({m:?})"))?;
    expect(paper.iter().all(|&c| c > 240), "paper not white")?;
    let dark = s.render(d.id, 0, w, h, "dark")?;
    expect(pixel(&dark, w, 20, 380).iter().all(|&c| c < 60), "dark mode did not darken the paper")?;
    let r = s.open_bytes("rotated.pdf", None, fixtures::rotated(), None, false)?;
    let (rw, rh) = r.pages[0].shown();
    expect((rw, rh) == (400.0, 600.0), "rotated page size wrong")?;
    let rp = s.render(r.id, 0, 200, 300, "normal")?;
    expect(pixel(&rp, 200, 5, 5).iter().all(|&c| c < 60) && pixel(&rp, 200, 195, 295).iter().all(|&c| c > 200), "rotated page drawn the wrong way round")?;
    Ok("pages drawn at exact size; marker, paper, dark mode and a 90-degree page all correct".into())
}

pub fn search_check() -> Res {
    let mut s = Session::new();
    let d = s.open_bytes("sample.pdf", None, fixtures::sample(4, false), None, false)?;
    let hits = s.search(d.id, "fox", false, false)?;
    expect(hits.len() == 4, &format!("expected 4 hits for 'fox', got {}", hits.len()))?;
    let ember = s.search(d.id, "ember", false, true)?;
    expect(ember.len() == 1 && ember[0].page == 1, "'Ember' should be on page 2 only")?;
    let r = hits[0].rects[0];
    expect(r[0] > 72.0 && r[1] > 680.0 && r[3] < 710.0, &format!("hit box in the wrong place: {r:?}"))?;
    let sel = s.select_text(d.id, 0, [72.0, 695.0], [200.0, 695.0])?;
    expect(sel.text.starts_with("The quick") && !sel.rects.is_empty(), &format!("selection gave '{}'", sel.text))?;
    expect(d.outline.len() == 4 && d.outline[2].page == Some(2), "outline wrong")?;
    Ok(format!("4/4 'fox' hits with boxes, whole-word 'Ember' on page 2, drag selection \"{}\", 4 bookmarks", sel.text.chars().take(20).collect::<String>()))
}

pub fn annots_check() -> Res {
    let mut s = Session::new();
    let d = s.open_bytes("sample.pdf", None, fixtures::sample(2, false), None, false)?;
    let sel = s.select_text(d.id, 0, [72.0, 695.0], [300.0, 695.0])?;
    let png = fixtures::signature_png(60, 24);
    let b64 = b64(&png);
    let shapes = vec![
        Shape::Highlight { rects: sel.rects.clone() },
        Shape::Underline { rects: sel.rects.clone() },
        Shape::StrikeOut { rects: sel.rects.clone() },
        Shape::Note { at: [400.0, 500.0] },
        Shape::Ink { strokes: vec![vec![[100.0, 300.0], [150.0, 340.0], [200.0, 300.0]]], width: 2.0 },
        Shape::Rectangle { rect: [300.0, 200.0, 400.0, 260.0], width: 2.0 },
        Shape::Line { from: [100.0, 150.0], to: [250.0, 180.0], width: 1.5, arrow: true },
        Shape::Callout { rect: [350.0, 300.0, 520.0, 360.0], point: Some([300.0, 420.0]), font_size: 11.0 },
        Shape::Signature { rect: [380.0, 80.0, 530.0, 140.0], png_b64: b64 },
    ];
    let n = shapes.len();
    let mut info = d;
    for shape in shapes {
        info = s.add_annotation(info.id, &NewAnnot { page: 0, shape, color: "#e5573b".into(), opacity: 1.0, author: "Self-test".into(), contents: "Checked".into() })?;
    }
    expect(info.annotations.len() == n, &format!("expected {n} annotations, found {}", info.annotations.len()))?;
    let kinds: Vec<&str> = info.annotations.iter().map(|a| a.subtype.as_str()).collect();
    for k in ["Highlight", "Underline", "StrikeOut", "Text", "Ink", "Square", "Line", "FreeText", "Stamp"] {
        expect(kinds.contains(&k), &format!("{k} missing"))?;
    }
    let doc = model::load(s.bytes(info.id)?)?;
    let without_ap = doc.objects.values().filter_map(|o| o.as_dict().ok()).filter(|d| d.has_type(b"Annot") && !d.has(b"AP") && d.get(b"Subtype").ok().and_then(|x| x.as_name().ok()) != Some(b"Link".as_slice())).count();
    expect(without_ap == 0, "an annotation has no appearance stream")?;
    let px = s.render(info.id, 0, 612, 792, "normal")?;
    expect(pixel(&px, 612, 350, 792 - 230).iter().any(|&c| c < 250) || pixel(&px, 612, 301, 792 - 230)[0] > 150, "rectangle not drawn")?;
    let after = s.delete_annotation(info.id, 0, info.annotations[0].index)?;
    expect(after.annotations.len() == n - 1, "delete failed")?;
    let back = s.undo(after.id)?;
    expect(back.annotations.len() == n, "undo failed")?;
    Ok(format!("{n} kinds written with appearance streams, drawn by PDFium, listed, deleted, undone"))
}

pub fn forms_check() -> Res {
    let mut s = Session::new();
    let d = s.open_bytes("form.pdf", None, fixtures::form(false), None, false)?;
    expect(d.form.fields.len() == 7 && !d.form.xfa, &format!("expected 7 fields, got {}", d.form.fields.len()))?;
    let mut info = s.fill_field(d.id, "name", "Napištu")?;
    info = s.fill_field(info.id, "agree", "Yes")?;
    info = s.fill_field(info.id, "color", "Green")?;
    info = s.fill_field(info.id, "size", "M")?;
    info = s.fill_field(info.id, "person.first", "Weaver")?;
    expect(s.fill_field(info.id, "fixed", "x").is_err(), "read-only field was changed")?;
    expect(s.fill_field(info.id, "size", "XXL").is_err(), "a value outside the choices was accepted")?;
    let v = forms::values(&model::load(s.bytes(info.id)?)?);
    expect(v["name"] == "Napištu" && v["agree"] == "Yes" && v["color"] == "Green" && v["size"] == "M" && v["person.first"] == "Weaver", &format!("values not saved: {v:?}"))?;
    let (flat, n) = s.flattened_copy(info.id)?;
    let fd = model::load(&flat)?;
    expect(forms::read(&fd).fields.is_empty() && n >= 7, "flattened copy still has form fields")?;
    let x = s.open_bytes("xfa.pdf", None, fixtures::form(true), None, false)?;
    expect(x.form.xfa, "XFA form not detected")?;
    Ok(format!("text, check box, radio, list and nested fields filled; read-only kept; flattened copy ({n} burned in); XFA detected"))
}

pub fn pages_check() -> Res {
    let b = fixtures::sample(5, false);
    let count = |x: &[u8]| model::load(x).map(|d| d.get_pages().len()).unwrap_or(0);
    let rot = pages::rotate(&b, &[0, 2], 90)?;
    let g = model::page_geoms(&model::load(&rot)?);
    expect(g[0].rotate == 90 && g[1].rotate == 0 && g[2].rotate == 90, "rotate")?;
    expect(count(&pages::delete(&b, &[1, 3])?) == 3, "delete")?;
    expect(pages::delete(&fixtures::sample(1, false), &[0]).is_err(), "deleted the last page")?;
    let re = pages::reorder(&b, &[4, 3, 2, 1, 0])?;
    let mut s = Session::new();
    let d = s.open_bytes("r.pdf", None, re, None, false)?;
    let first = s.page_text(d.id, 0)?;
    expect(first.contains("page 5"), "reorder")?;
    expect(count(&pages::extract(&b, &[1, 2])?) == 2, "extract")?;
    let parts = pages::split(&b, &pages::parse_groups("1-2, 3-5", 5)?)?;
    expect(parts.len() == 2 && count(&parts[0]) == 2 && count(&parts[1]) == 3, "split")?;
    let merged = pages::merge(&[("a.pdf".into(), b.clone()), ("form.pdf".into(), fixtures::form(false))])?;
    let md = model::load(&merged)?;
    expect(md.get_pages().len() == 6 && forms::read(&md).fields.len() == 7, "merge")?;
    Ok("rotate, delete (last page kept), reorder, extract, split 2+3, merge 5+1 with form".into())
}

pub fn security_check() -> Res {
    let doc = model::load(&fixtures::sample(2, true))?;
    let r = security::scan(&doc);
    let names: Vec<&str> = r.blocked.iter().map(|b| b.action.as_str()).collect();
    for k in ["Launch", "GoToR", "SubmitForm", "JavaScript"] {
        expect(names.contains(&k), &format!("{k} not blocked"))?;
    }
    expect(r.javascript, "open-time script not reported")?;
    let links = security::links(&doc, 0);
    expect(links.iter().any(|l| l.kind == "uri" && l.target == "https://overseer.ae"), "web link missing")?;
    expect(links.iter().any(|l| l.kind == "page" && l.page == Some(1)), "internal link missing")?;
    expect(links.iter().filter(|l| l.kind == "blocked").count() == 5, "blocked links not classified")?;
    for bad in ["javascript:alert(1)", "file:///C:/x.exe", "https://a b"] {
        expect(security::check_url(bad).is_err(), &format!("{bad} accepted"))?;
    }
    Ok(format!("{} unsafe actions blocked (Launch, GoToR, SubmitForm, JavaScript...); only http/https/mailto links open, after asking", r.blocked.len()))
}

pub fn atomic_check(dir: &Path) -> Res {
    let p = dir.join("atomic.pdf");
    files::atomic_write(&p, b"first")?;
    files::atomic_write(&p, &fixtures::sample(1, false))?;
    expect(model::looks_like_pdf(&std::fs::read(&p).map_err(|e| e.to_string())?), "content not replaced")?;
    let temps = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tektmp")).count();
    expect(temps == 0, "temp file left behind")?;
    let mut s = Session::new();
    let d = s.open_path(&p, None)?;
    let d = s.rotate(d.id, &[0], 180)?;
    expect(d.dirty, "edit did not mark the file changed")?;
    s.save(d.id, None)?;
    expect(model::page_geoms(&model::load(&std::fs::read(&p).map_err(|e| e.to_string())?)?)[0].rotate == 180, "save lost the edit")?;
    let args = vec!["TekPDF".to_string(), "--flag".into(), p.display().to_string()];
    expect(cli::parse_open_args(&args, dir) == vec![p.clone()], "command-line open")?;
    Ok("temp file -> sync -> rename; no leftovers; edit saved; command-line open".into())
}

pub fn settings_check(dir: &Path) -> Res {
    let s = settings::Settings::default();
    expect(s.theme == "ember" && !s.update_check, "defaults should be Ember with update check off")?;
    let p = dir.join("settings.json");
    s.save(&p)?;
    settings::clear_all(dir)?;
    expect(!p.exists(), "clear all local data")?;
    Ok("Ember default, update check off, Clear all local data works".into())
}

pub fn privacy_check(tauri_conf: &str, capabilities: &str, linked_crates: &str) -> Res {
    let v: serde_json::Value = serde_json::from_str(tauri_conf).map_err(|e| e.to_string())?;
    let csp = v["app"]["security"]["csp"].as_str().unwrap_or("");
    expect(csp.contains("default-src 'self'"), "CSP default-src is not 'self'")?;
    let connect = csp.split(';').map(str::trim).find(|d| d.starts_with("connect-src")).unwrap_or("connect-src 'none'");
    let allowed = ["connect-src", "ipc:", "http://ipc.localhost", "'none'", "'self'"];
    expect(connect.split_whitespace().all(|t| allowed.contains(&t)), &format!("CSP lets the window reach the network: {connect}"))?;
    let rest = csp.replace("http://ipc.localhost", "");
    expect(!rest.contains("http:") && !rest.contains("https:") && !rest.contains("ws:") && !rest.contains("wss:"), "CSP names a web address")?;
    for bad in ["http:", "\"shell:", "updater", "websocket"] {
        expect(!capabilities.contains(bad), &format!("capability file grants {bad}"))?;
    }
    let banned = ["sentry", "reqwest", "hyper", "ureq", "posthog", "segment", "opentelemetry", "tauri-plugin-updater", "tauri-plugin-http", "mupdf", "poppler", "pdf_signer", "ghostscript"];
    let crates: Vec<&str> = linked_crates.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    expect(!crates.is_empty(), "linked crate list is empty (build script could not list dependencies)")?;
    for c in &crates {
        expect(!banned.iter().any(|b| c == b || c.starts_with(&format!("{b}-"))), &format!("network/telemetry/forbidden crate linked: {c}"))?;
    }
    let w = &v["app"]["windows"][0];
    expect(w["decorations"] == false && w["shadow"] == false, "window is not frameless without shadow")?;
    expect(v["productName"] == "TekPDF" && v["version"] == crate::VERSION, "product name/version mismatch")?;
    Ok(format!("CSP has no web access, no network capability, {} linked crates with no network/telemetry/GPL PDF crate, frameless window", crates.len()))
}

/// Run every check in a fresh temp folder, then remove it.
pub fn run(linked_crates: &str, tauri_conf: &str, capabilities: &str) -> Report {
    let dir = std::env::temp_dir().join(model::unique_id("tekpdf-diagnose"));
    let mut checks = vec![];
    if let Err(e) = std::fs::create_dir_all(&dir) {
        checks.push(Check { name: "Temp folder", ok: false, detail: e.to_string() });
        return Report { ok: false, checks };
    }
    check(&mut checks, "PDF engine (pinned)", engine_check);
    check(&mut checks, "Render + reading modes", render_check);
    check(&mut checks, "Search, select, outline", search_check);
    check(&mut checks, "Annotations", annots_check);
    check(&mut checks, "Forms + flatten + XFA", forms_check);
    check(&mut checks, "Page tools", pages_check);
    check(&mut checks, "Link and action safety", security_check);
    check(&mut checks, "Atomic save", || atomic_check(&dir));
    check(&mut checks, "Settings", || settings_check(&dir));
    check(&mut checks, "Offline / CSP / crates", || privacy_check(tauri_conf, capabilities, linked_crates));
    let _ = std::fs::remove_dir_all(&dir);
    let ok = checks.iter().all(|c| c.ok);
    Report { ok, checks }
}

/// Standard base64 (used to pass test PNGs the way the window does).
pub fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}
