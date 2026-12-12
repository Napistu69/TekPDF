//! TekPDF desktop shell: the command bridge between the window and tekpdf-core, settings,
//! files from the command line, the frameless window, and the only door to the browser
//! (open_external, which accepts nothing but confirmed http/https/mailto links).
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tekpdf_core::annots::NewAnnot;
use tekpdf_core::engine::{self, Hit, LibraryInfo, Selection};
use tekpdf_core::files::atomic_write;
use tekpdf_core::security::{self, Link};
use tekpdf_core::session::{self, DocInfo, Session};
use tekpdf_core::settings::{self, Settings};
use tekpdf_core::signatures::{Library, SigEntry};
use tekpdf_core::{cli, pages};

type CmdResult<T> = Result<T, String>;

pub const TAURI_CONF: &str = include_str!("../tauri.conf.json");
pub const CAPABILITIES: &str = include_str!("../capabilities/default.json");
pub const LINKED_CRATES: &str = include_str!(concat!(env!("OUT_DIR"), "/linked-crates.txt"));

/// The headless self-test behind "TekPDF --diagnose".
pub fn diagnose() -> tekpdf_core::diagnose::Report {
    tekpdf_core::diagnose::run(LINKED_CRATES, TAURI_CONF, CAPABILITIES)
}

pub struct AppState {
    pub session: Mutex<Session>,
    pub settings: Mutex<Settings>,
    pub data_dir: PathBuf,
    /// Files passed on the command line at launch; handed to the window once.
    pub startup: Mutex<Vec<PathBuf>>,
}

impl AppState {
    fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }
    fn signatures(&self) -> Library {
        Library::new(&self.data_dir.join("signatures"))
    }
    fn session(&self) -> CmdResult<std::sync::MutexGuard<'_, Session>> {
        self.session.lock().map_err(|_| "TekPDF hit an internal error; please restart it.".to_string())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenResult {
    pub path: String,
    pub info: Option<DocInfo>,
    pub error: Option<String>,
    pub needs_password: bool,
}

fn remember(st: &AppState, path: &Path) {
    if let Ok(mut s) = st.settings.lock() {
        if !s.remember_recent {
            return;
        }
        let p = path.display().to_string();
        s.recent.retain(|r| r != &p);
        s.recent.insert(0, p);
        s.recent.truncate(12);
        let _ = s.save(&st.settings_path());
    }
}

pub fn open_one(st: &AppState, path: &Path, password: Option<String>) -> OpenResult {
    let p = path.display().to_string();
    let mut ses = match st.session() { Ok(s) => s, Err(e) => return OpenResult { path: p, info: None, error: Some(e), needs_password: false } };
    if let Some(id) = ses.find_path(path) {
        return OpenResult { path: p, info: ses.info(id).ok(), error: None, needs_password: false };
    }
    match ses.open_path(path, password) {
        Ok(info) => {
            drop(ses);
            remember(st, path);
            OpenResult { path: p, info: Some(info), error: None, needs_password: false }
        }
        Err(e) if e == "PASSWORD" => OpenResult { path: p, info: None, error: None, needs_password: true },
        Err(e) => OpenResult { path: p, info: None, error: Some(e), needs_password: false },
    }
}

#[tauri::command(async)]
fn open_files(st: State<AppState>, paths: Vec<String>) -> Vec<OpenResult> {
    paths.iter().take(32).map(|p| open_one(&st, Path::new(p), None)).collect()
}

#[tauri::command(async)]
fn open_with_password(st: State<AppState>, path: String, password: String) -> OpenResult {
    open_one(&st, Path::new(&path), Some(password))
}

#[tauri::command(async)]
fn doc_info(st: State<AppState>, id: u32) -> CmdResult<DocInfo> {
    st.session()?.info(id)
}

#[tauri::command]
fn close_doc(st: State<AppState>, id: u32) -> CmdResult<()> {
    st.session()?.close(id);
    Ok(())
}

#[tauri::command(async)]
fn render_page(st: State<AppState>, id: u32, page: usize, width: u32, height: u32, mode: String) -> CmdResult<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(st.session()?.render(id, page, width, height, &mode)?))
}

#[tauri::command(async)]
fn search(st: State<AppState>, id: u32, query: String, match_case: bool, whole_word: bool) -> CmdResult<Vec<Hit>> {
    st.session()?.search(id, &query, match_case, whole_word)
}

#[tauri::command(async)]
fn select_text(st: State<AppState>, id: u32, page: usize, a: [f64; 2], b: [f64; 2]) -> CmdResult<Selection> {
    st.session()?.select_text(id, page, a, b)
}

#[tauri::command(async)]
fn page_text(st: State<AppState>, id: u32, page: usize) -> CmdResult<String> {
    st.session()?.page_text(id, page)
}

#[tauri::command(async)]
fn page_links(st: State<AppState>, id: u32, page: usize) -> CmdResult<Vec<Link>> {
    st.session()?.links(id, page)
}

#[tauri::command(async)]
fn add_annotation(st: State<AppState>, id: u32, annot: NewAnnot) -> CmdResult<DocInfo> {
    st.session()?.add_annotation(id, &annot)
}

#[tauri::command(async)]
fn delete_annotation(st: State<AppState>, id: u32, page: usize, index: usize) -> CmdResult<DocInfo> {
    st.session()?.delete_annotation(id, page, index)
}

#[tauri::command(async)]
fn set_annotation_text(st: State<AppState>, id: u32, page: usize, index: usize, text: String) -> CmdResult<DocInfo> {
    st.session()?.set_annotation_text(id, page, index, &text)
}

#[tauri::command(async)]
fn fill_field(st: State<AppState>, id: u32, name: String, value: String) -> CmdResult<DocInfo> {
    st.session()?.fill_field(id, &name, &value)
}

#[tauri::command(async)]
fn rotate_pages(st: State<AppState>, id: u32, pages: Vec<usize>, degrees: i64) -> CmdResult<DocInfo> {
    st.session()?.rotate(id, &pages, degrees)
}

#[tauri::command(async)]
fn delete_pages(st: State<AppState>, id: u32, pages: Vec<usize>) -> CmdResult<DocInfo> {
    st.session()?.delete_pages(id, &pages)
}

#[tauri::command(async)]
fn reorder_pages(st: State<AppState>, id: u32, order: Vec<usize>) -> CmdResult<DocInfo> {
    st.session()?.reorder(id, &order)
}

#[tauri::command(async)]
fn undo(st: State<AppState>, id: u32) -> CmdResult<DocInfo> {
    st.session()?.undo(id)
}

#[tauri::command(async)]
fn redo(st: State<AppState>, id: u32) -> CmdResult<DocInfo> {
    st.session()?.redo(id)
}

#[tauri::command(async)]
fn save_doc(st: State<AppState>, id: u32, path: Option<String>) -> CmdResult<DocInfo> {
    let info = st.session()?.save(id, path.as_deref().map(Path::new))?;
    if let Some(p) = &info.path {
        remember(&st, Path::new(p));
    }
    Ok(info)
}

#[tauri::command(async)]
fn save_flattened_copy(st: State<AppState>, id: u32, path: String) -> CmdResult<usize> {
    let (bytes, n) = st.session()?.flattened_copy(id)?;
    atomic_write(Path::new(&path), &bytes)?;
    Ok(n)
}

#[tauri::command(async)]
fn extract_pages(st: State<AppState>, id: u32, spec: String, path: String) -> CmdResult<usize> {
    let ses = st.session()?;
    let list = pages::parse_page_list(&spec, ses.page_count(id)?)?;
    let bytes = ses.extract(id, &list)?;
    atomic_write(Path::new(&path), &bytes)?;
    Ok(list.len())
}

/// Split by ranges ("1-3, 4-9": one file per range) or every N pages. Files are written beside
/// `base` as base-part1.pdf, base-part2.pdf..., never over an existing file.
#[tauri::command(async)]
fn split_doc(st: State<AppState>, id: u32, spec: Option<String>, every: Option<usize>, base: String) -> CmdResult<Vec<String>> {
    let ses = st.session()?;
    let count = ses.page_count(id)?;
    let groups = match (spec, every) {
        (Some(s), _) if !s.trim().is_empty() => pages::parse_groups(&s, count)?,
        (_, Some(n)) => pages::every_n(count, n)?,
        _ => return Err("Choose page ranges or a number of pages per file.".into()),
    };
    let parts = ses.split(id, &groups)?;
    Ok(session::write_parts(Path::new(&base), &parts)?.into_iter().map(|p| p.display().to_string()).collect())
}

#[tauri::command(async)]
fn merge_files(st: State<AppState>, paths: Vec<String>) -> CmdResult<DocInfo> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let bytes = session::merge_paths(&paths)?;
    st.session()?.open_bytes("Merged.pdf", None, bytes, None, true)
}

/// Open a link in the browser. Only http, https and mailto pass; the window has already shown
/// the full address and the reader said yes.
#[tauri::command]
fn open_external(app: AppHandle, url: String) -> CmdResult<()> {
    let u = security::check_url(&url)?;
    app.opener().open_url(u, None::<&str>).map_err(|e| format!("Could not open the link: {e}"))
}

#[tauri::command]
fn get_settings(st: State<AppState>) -> CmdResult<Settings> {
    Ok(st.settings.lock().map_err(|e| e.to_string())?.clone())
}

#[tauri::command]
fn set_settings(st: State<AppState>, settings: Settings) -> CmdResult<Settings> {
    let s = settings.normalized();
    s.save(&st.settings_path())?;
    *st.settings.lock().map_err(|e| e.to_string())? = s.clone();
    Ok(s)
}

/// Settings, recent files and the signature library, all gone.
#[tauri::command]
fn clear_local_data(st: State<AppState>) -> CmdResult<Settings> {
    settings::clear_all(&st.data_dir)?;
    let s = Settings::default();
    *st.settings.lock().map_err(|e| e.to_string())? = s.clone();
    Ok(s)
}

#[tauri::command]
fn sig_list(st: State<AppState>) -> Vec<SigEntry> {
    st.signatures().list()
}

#[tauri::command]
fn sig_add(st: State<AppState>, name: String, kind: String, png_b64: String) -> CmdResult<SigEntry> {
    let png = tekpdf_core::annots::b64_decode(&png_b64)?;
    st.signatures().add(&name, &kind, &png)
}

#[tauri::command]
fn sig_get(st: State<AppState>, id: String) -> CmdResult<String> {
    Ok(tekpdf_core::diagnose::b64(&st.signatures().get(&id)?))
}

#[tauri::command]
fn sig_remove(st: State<AppState>, id: String) -> CmdResult<()> {
    st.signatures().remove(&id)
}

#[tauri::command]
fn startup_files(st: State<AppState>) -> CmdResult<Vec<String>> {
    Ok(std::mem::take(&mut *st.startup.lock().map_err(|e| e.to_string())?).into_iter().map(|p| p.display().to_string()).collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub pdfium: Option<LibraryInfo>,
    pub pdfium_error: Option<String>,
    pub os: String,
}

#[tauri::command(async)]
fn app_info() -> AppInfo {
    let (pdfium, pdfium_error) = match engine::library_info() { Ok(i) => (Some(i), None), Err(e) => (None, Some(e)) };
    AppInfo { version: tekpdf_core::VERSION.into(), pdfium, pdfium_error, os: std::env::consts::OS.into() }
}

/// Windows 11 paints a 1px border round frameless windows in the system accent colour.
/// DWMWA_COLOR_NONE switches it off entirely. Windows 10 ignores the call; there
/// "shadow": false already removes the accent border.
#[cfg(target_os = "windows")]
fn remove_accent_border(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE};
    if let Ok(h) = win.hwnd() {
        let none: u32 = DWMWA_COLOR_NONE;
        unsafe {
            DwmSetWindowAttribute(h.0 as _, DWMWA_BORDER_COLOR as _, &none as *const u32 as _, std::mem::size_of::<u32>() as u32);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn remove_accent_border(_win: &tauri::WebviewWindow) {}

fn focus_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn run() {
    let cwd = std::env::current_dir().unwrap_or_default();
    let startup = cli::parse_open_args(&std::env::args().collect::<Vec<_>>(), &cwd);
    tauri::Builder::default()
        // A second launch (double-click another PDF) hands its files to this window.
        .plugin(tauri_plugin_single_instance::init(|app: &AppHandle, args, cwd| {
            let files: Vec<String> = cli::parse_open_args(&args, Path::new(&cwd)).into_iter().map(|p| p.display().to_string()).collect();
            if !files.is_empty() {
                let _ = app.emit_to("main", "open-files", files);
            }
            focus_main(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("TekPDF"));
            std::fs::create_dir_all(&data_dir).ok();
            let settings = Settings::load(&data_dir.join("settings.json"));
            app.manage(AppState { session: Mutex::new(Session::new()), settings: Mutex::new(settings), data_dir, startup: Mutex::new(startup) });
            if let Some(w) = app.get_webview_window("main") {
                remove_accent_border(&w);
            }
            // Warm the PDF engine up while the window paints.
            std::thread::spawn(|| { let _ = engine::pdfium(); });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_files, open_with_password, doc_info, close_doc, render_page, search, select_text, page_text, page_links,
            add_annotation, delete_annotation, set_annotation_text, fill_field, rotate_pages, delete_pages, reorder_pages,
            undo, redo, save_doc, save_flattened_copy, extract_pages, split_doc, merge_files, open_external,
            get_settings, set_settings, clear_local_data, sig_list, sig_add, sig_get, sig_remove, startup_files, app_info
        ])
        .build(tauri::generate_context!())
        .expect("error while starting TekPDF")
        .run(|_app, _event| {
            // macOS hands files over as an "opened" event instead of command-line arguments.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &_event {
                let paths: Vec<String> = urls.iter().filter_map(|u| u.to_file_path().ok()).filter(|p| cli::is_openable(p)).map(|p| p.display().to_string()).collect();
                if !paths.is_empty() {
                    let _ = _app.emit_to("main", "open-files", paths);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn diagnose_passes_with_the_real_config() {
        let r = diagnose();
        println!("{}", r.to_text());
        assert!(r.ok);
        assert!(LINKED_CRATES.lines().count() > 50, "linked crate list is empty");
    }

    #[test]
    fn config_is_offline_frameless_and_bundles_pdfium() {
        let v: serde_json::Value = serde_json::from_str(TAURI_CONF).unwrap();
        let csp = v["app"]["security"]["csp"].as_str().unwrap();
        assert!(csp.contains("img-src 'self' data: blob:"));
        assert!(!csp.contains("https:") && !csp.contains("github"), "{csp}");
        assert_eq!(v["app"]["windows"][0]["decorations"], json!(false));
        assert_eq!(v["app"]["windows"][0]["shadow"], json!(false));
        assert_eq!(v["productName"], json!("TekPDF"));
        let caps: serde_json::Value = serde_json::from_str(CAPABILITIES).unwrap();
        let perms = caps["permissions"].to_string();
        assert!(!perms.contains("opener") && !perms.contains("http") && !perms.contains("shell") && !perms.contains("fs:"), "{perms}");
        for (f, lib) in [("tauri.windows.conf.json", "pdfium.dll"), ("tauri.linux.conf.json", "libpdfium.so"), ("tauri.macos.conf.json", "libpdfium.dylib")] {
            let t = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap();
            assert!(t.contains(lib) && t.contains("licenses"), "{f} must bundle {lib} and its licences");
        }
    }

    #[test]
    fn open_reports_passwords_and_errors_plainly() {
        let d = tempfile::tempdir().unwrap();
        let st = AppState { session: Mutex::new(Session::new()), settings: Mutex::new(Settings::default()), data_dir: d.path().to_path_buf(), startup: Mutex::new(vec![]) };
        let good = d.path().join("a.pdf");
        std::fs::write(&good, tekpdf_core::fixtures::sample(2, false)).unwrap();
        let r = open_one(&st, &good, None);
        assert!(r.info.is_some() && r.error.is_none());
        let again = open_one(&st, &good, None);
        assert_eq!(again.info.unwrap().id, r.info.unwrap().id, "the same file opens in its existing tab");
        assert_eq!(st.settings.lock().unwrap().recent, vec![good.display().to_string()]);
        let bad = d.path().join("b.pdf");
        std::fs::write(&bad, b"nope").unwrap();
        assert!(open_one(&st, &bad, None).error.is_some());
    }

    /// Shapes the window reads (src/lib/types.ts). If one changes here, change it there too.
    #[test]
    fn response_shapes_match_the_frontend() {
        let mut s = Session::new();
        let d = s.open_bytes("f.pdf", None, tekpdf_core::fixtures::form(false), None, false).unwrap();
        let v = serde_json::to_value(&d).unwrap();
        for k in ["id", "name", "path", "size", "pages", "outline", "form", "annotations", "security", "dirty", "canUndo", "canRedo", "readOnly"] {
            assert!(v.get(k).is_some(), "DocInfo.{k}");
        }
        for k in ["index", "x0", "y0", "w", "h", "rotate"] {
            assert!(v["pages"][0].get(k).is_some(), "PageGeom.{k}");
        }
        for k in ["name", "kind", "value", "options", "readOnly", "required", "multiline", "password", "editable", "maxLen", "widgets"] {
            assert!(v["form"]["fields"][0].get(k).is_some(), "Field.{k}");
        }
        assert!(v["form"]["fields"][0]["widgets"][0].get("onState").is_some());
        for k in ["blocked", "javascript", "embeddedFiles", "media"] {
            assert!(v["security"].get(k).is_some(), "Report.{k}");
        }
        let a: NewAnnot = serde_json::from_value(json!({"page": 0, "shape": {"kind": "callout", "rect": [1, 2, 100, 50], "point": [0, 0], "fontSize": 12}, "color": "#ff0000", "contents": "hi"})).unwrap();
        assert_eq!(a.page, 0);
        let a: NewAnnot = serde_json::from_value(json!({"page": 0, "shape": {"kind": "signature", "rect": [1, 2, 100, 50], "pngB64": "x"}})).unwrap();
        assert!(matches!(a.shape, tekpdf_core::annots::Shape::Signature { .. }));
        let a: NewAnnot = serde_json::from_value(json!({"page": 0, "shape": {"kind": "strikeOut", "rects": [[1, 2, 3, 4]]}})).unwrap();
        assert!(matches!(a.shape, tekpdf_core::annots::Shape::StrikeOut { .. }));
        let s: Settings = serde_json::from_value(json!({"theme": "jungle", "readingMode": "sepia"})).unwrap();
        assert_eq!((s.theme.as_str(), s.reading_mode.as_str()), ("jungle", "sepia"));
    }
}
