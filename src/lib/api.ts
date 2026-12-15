// One interface over two backends: the Rust side inside the desktop app (Tauri), and an
// in-memory preview backend for the browser, screenshots and tests.
import type { AnnotInfo, AppInfo, Bitmap, DocInfo, Hit, Link, NewAnnot, OpenResult, PageGeom, Pt, ReadingMode, Selection, Settings, SigEntry } from "./types";
import { DEFAULT_SETTINGS, normalizeSettings } from "./theme";
import { checkUrl } from "./links";
import { parseGroups, parsePageList, everyN } from "./pages";

export const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export const VERSION = "0.1.1";
export const REPO = "Napistu69/TekPDF";
export const LINKS = { github: "https://github.com/Napistu69/TekPDF", releases: "https://github.com/Napistu69/TekPDF/releases", overseer: "https://overseer.ae" };

export interface Api {
  desktop: boolean;
  // The 33 commands in src-tauri/src/lib.rs
  openFiles(paths: string[]): Promise<OpenResult[]>;
  openWithPassword(path: string, password: string): Promise<OpenResult>;
  docInfo(id: number): Promise<DocInfo>;
  closeDoc(id: number): Promise<void>;
  renderPage(id: number, page: number, width: number, height: number, mode: ReadingMode): Promise<Bitmap>;
  search(id: number, query: string, matchCase: boolean, wholeWord: boolean): Promise<Hit[]>;
  selectText(id: number, page: number, a: Pt, b: Pt): Promise<Selection>;
  pageText(id: number, page: number): Promise<string>;
  pageLinks(id: number, page: number): Promise<Link[]>;
  addAnnotation(id: number, annot: NewAnnot): Promise<DocInfo>;
  deleteAnnotation(id: number, page: number, index: number): Promise<DocInfo>;
  setAnnotationText(id: number, page: number, index: number, text: string): Promise<DocInfo>;
  fillField(id: number, name: string, value: string): Promise<DocInfo>;
  rotatePages(id: number, pages: number[], degrees: number): Promise<DocInfo>;
  deletePages(id: number, pages: number[]): Promise<DocInfo>;
  reorderPages(id: number, order: number[]): Promise<DocInfo>;
  undo(id: number): Promise<DocInfo>;
  redo(id: number): Promise<DocInfo>;
  saveDoc(id: number, path: string | null): Promise<DocInfo>;
  saveFlattenedCopy(id: number, path: string): Promise<number>;
  extractPages(id: number, spec: string, path: string): Promise<number>;
  splitDoc(id: number, spec: string | null, every: number | null, base: string): Promise<string[]>;
  mergeFiles(paths: string[]): Promise<DocInfo>;
  openExternal(url: string): Promise<void>;
  getSettings(): Promise<Settings>;
  setSettings(s: Settings): Promise<Settings>;
  clearLocalData(): Promise<Settings>;
  sigList(): Promise<SigEntry[]>;
  sigAdd(name: string, kind: string, pngB64: string): Promise<SigEntry>;
  sigGet(id: string): Promise<string>;
  sigRemove(id: string): Promise<void>;
  startupFiles(): Promise<string[]>;
  appInfo(): Promise<AppInfo>;
  // Window helpers (dialog plugin and events)
  pickOpen(multiple: boolean, title?: string): Promise<string[]>;
  pickSave(suggested: string, title?: string): Promise<string | null>;
  ask(message: string, title: string, ok?: string, cancel?: string): Promise<boolean>;
  onOpenFiles(cb: (paths: string[]) => void): () => void;
}

/** Each Api method and the Rust command it calls. A test checks this against lib.rs. */
export const COMMANDS = {
  openFiles: "open_files", openWithPassword: "open_with_password", docInfo: "doc_info", closeDoc: "close_doc", renderPage: "render_page",
  search: "search", selectText: "select_text", pageText: "page_text", pageLinks: "page_links", addAnnotation: "add_annotation",
  deleteAnnotation: "delete_annotation", setAnnotationText: "set_annotation_text", fillField: "fill_field", rotatePages: "rotate_pages",
  deletePages: "delete_pages", reorderPages: "reorder_pages", undo: "undo", redo: "redo", saveDoc: "save_doc", saveFlattenedCopy: "save_flattened_copy",
  extractPages: "extract_pages", splitDoc: "split_doc", mergeFiles: "merge_files", openExternal: "open_external", getSettings: "get_settings",
  setSettings: "set_settings", clearLocalData: "clear_local_data", sigList: "sig_list", sigAdd: "sig_add", sigGet: "sig_get", sigRemove: "sig_remove",
  startupFiles: "startup_files", appInfo: "app_info",
} as const satisfies Partial<Record<keyof Api, string>>;

/** Page pixels: 8-byte header (width, height as little-endian u32) then RGBA. */
export function decodeBitmap(buf: ArrayBuffer | Uint8Array): Bitmap {
  const bytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
  if (bytes.length < 8) throw new Error("The page came back empty.");
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const width = dv.getUint32(0, true), height = dv.getUint32(4, true);
  if (bytes.length !== 8 + width * height * 4) throw new Error("The page came back the wrong size.");
  return { width, height, rgba: new Uint8ClampedArray(bytes.buffer, bytes.byteOffset + 8, width * height * 4) };
}

const PDF_FILTER = [{ name: "PDF documents", extensions: ["pdf"] }];

export async function tauriApi(): Promise<Api> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const dialog = await import("@tauri-apps/plugin-dialog");
  const C = COMMANDS;
  return {
    desktop: true,
    openFiles: (paths) => invoke(C.openFiles, { paths }),
    openWithPassword: (path, password) => invoke(C.openWithPassword, { path, password }),
    docInfo: (id) => invoke(C.docInfo, { id }),
    closeDoc: (id) => invoke(C.closeDoc, { id }),
    renderPage: async (id, page, width, height, mode) => decodeBitmap(await invoke<ArrayBuffer>(C.renderPage, { id, page, width, height, mode })),
    search: (id, query, matchCase, wholeWord) => invoke(C.search, { id, query, matchCase, wholeWord }),
    selectText: (id, page, a, b) => invoke(C.selectText, { id, page, a, b }),
    pageText: (id, page) => invoke(C.pageText, { id, page }),
    pageLinks: (id, page) => invoke(C.pageLinks, { id, page }),
    addAnnotation: (id, annot) => invoke(C.addAnnotation, { id, annot }),
    deleteAnnotation: (id, page, index) => invoke(C.deleteAnnotation, { id, page, index }),
    setAnnotationText: (id, page, index, text) => invoke(C.setAnnotationText, { id, page, index, text }),
    fillField: (id, name, value) => invoke(C.fillField, { id, name, value }),
    rotatePages: (id, pages, degrees) => invoke(C.rotatePages, { id, pages, degrees }),
    deletePages: (id, pages) => invoke(C.deletePages, { id, pages }),
    reorderPages: (id, order) => invoke(C.reorderPages, { id, order }),
    undo: (id) => invoke(C.undo, { id }),
    redo: (id) => invoke(C.redo, { id }),
    saveDoc: (id, path) => invoke(C.saveDoc, { id, path }),
    saveFlattenedCopy: (id, path) => invoke(C.saveFlattenedCopy, { id, path }),
    extractPages: (id, spec, path) => invoke(C.extractPages, { id, spec, path }),
    splitDoc: (id, spec, every, base) => invoke(C.splitDoc, { id, spec, every, base }),
    mergeFiles: (paths) => invoke(C.mergeFiles, { paths }),
    openExternal: (url) => invoke(C.openExternal, { url }),
    getSettings: async () => normalizeSettings(await invoke<Settings>(C.getSettings)),
    setSettings: async (settings) => normalizeSettings(await invoke<Settings>(C.setSettings, { settings: normalizeSettings(settings) })),
    clearLocalData: async () => normalizeSettings(await invoke<Settings>(C.clearLocalData)),
    sigList: () => invoke(C.sigList),
    sigAdd: (name, kind, pngB64) => invoke(C.sigAdd, { name, kind, pngB64 }),
    sigGet: (id) => invoke(C.sigGet, { id }),
    sigRemove: (id) => invoke(C.sigRemove, { id }),
    startupFiles: () => invoke(C.startupFiles),
    appInfo: () => invoke(C.appInfo),
    pickOpen: async (multiple, title) => {
      const r = await dialog.open({ multiple, directory: false, filters: PDF_FILTER, title });
      return r == null ? [] : Array.isArray(r) ? r : [r];
    },
    pickSave: async (suggested, title) => (await dialog.save({ defaultPath: suggested, filters: PDF_FILTER, title })) ?? null,
    ask: (message, title, ok = "OK", cancel = "Cancel") => dialog.ask(message, { title, kind: "warning", okLabel: ok, cancelLabel: cancel }),
    onOpenFiles: (cb) => {
      let off: (() => void) | undefined, offDrop: (() => void) | undefined, dead = false;
      void listen<string[]>("open-files", (e) => cb(e.payload)).then((u) => { if (dead) u(); else off = u; });
      void import("@tauri-apps/api/webview").then(({ getCurrentWebview }) => getCurrentWebview().onDragDropEvent((e) => {
        if (e.payload.type === "drop") { const p = e.payload.paths.filter((x) => x.toLowerCase().endsWith(".pdf")); if (p.length) cb(p); }
      })).then((u) => { if (dead) u(); else offDrop = u; }).catch(() => undefined);
      return () => { dead = true; off?.(); offDrop?.(); };
    },
  };
}

// ---------------------------------------------------------------------------------------------
// Preview backend: a pretend document engine, so the window can run in a browser and in tests.

interface MockDoc { info: DocInfo; undo: DocInfo[]; redo: DocInfo[]; text: string[] }

export interface MockOptions { pages?: number; askAnswer?: boolean; pickOpen?: string[]; pickSave?: string | null; links?: Link[]; startup?: string[]; settings?: Partial<Settings> }

const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));

export function mockApi(opts: MockOptions = {}): Api & { opened: string[]; external: string[]; saved: string[] } {
  let next = 1;
  const docs = new Map<number, MockDoc>();
  let settings = normalizeSettings({ ...DEFAULT_SETTINGS, ...(opts.settings ?? {}) });
  let sigs: { e: SigEntry; png: string }[] = [];
  const opened: string[] = [], external: string[] = [], saved: string[] = [];
  const makeInfo = (name: string, path: string | null, n: number): DocInfo => ({
    id: next++, name, path, size: 20480 * n,
    pages: Array.from({ length: n }, (_, i): PageGeom => ({ index: i, x0: 0, y0: 0, w: 612, h: 792, rotate: 0 })),
    outline: [{ title: "Welcome", page: 0, level: 0 }, { title: "Details", page: Math.min(1, n - 1), level: 1 }],
    form: { fields: [{ name: "Name", kind: "text", value: "", options: [], readOnly: false, required: false, multiline: false, password: false, editable: true, maxLen: null, widgets: [{ page: 0, rect: [72, 600, 300, 624], onState: null }] },
      { name: "Agree", kind: "checkbox", value: "Off", options: [], readOnly: false, required: false, multiline: false, password: false, editable: true, maxLen: null, widgets: [{ page: 0, rect: [72, 560, 90, 578], onState: "Yes" }] }], xfa: false, signed: false },
    annotations: [], security: { blocked: [], javascript: false, embeddedFiles: 0, media: 0 }, dirty: false, canUndo: false, canRedo: false, readOnly: null,
  });
  const get = (id: number) => { const d = docs.get(id); if (!d) throw new Error("That document is closed."); return d; };
  const edit = (id: number, f: (i: DocInfo) => void): DocInfo => {
    const d = get(id);
    d.undo.push(clone(d.info)); d.redo = [];
    f(d.info);
    d.info.dirty = true; d.info.canUndo = true; d.info.canRedo = false;
    d.info.pages.forEach((p, i) => (p.index = i));
    return clone(d.info);
  };
  const open = (path: string): OpenResult => {
    opened.push(path);
    const existing = [...docs.values()].find((d) => d.info.path === path);
    if (existing) return { path, info: clone(existing.info), error: null, needsPassword: false };
    if (/(^|[\\/])locked/i.test(path)) return { path, info: null, error: null, needsPassword: true };
    if (path.toLowerCase().includes("broken")) return { path, info: null, error: "This file is not a PDF.", needsPassword: false };
    const info = makeInfo(path.split(/[\\/]/).pop() || "Document.pdf", path, opts.pages ?? 3);
    docs.set(info.id, { info, undo: [], redo: [], text: info.pages.map((_, i) => "The quick brown fox on page " + (i + 1)) });
    if (settings.rememberRecent) settings.recent = [path, ...settings.recent.filter((r) => r !== path)].slice(0, 12);
    return { path, info: clone(info), error: null, needsPassword: false };
  };
  const delay = <T,>(v: T) => Promise.resolve(v);
  return {
    desktop: false, opened, external, saved,
    openFiles: async (paths) => paths.slice(0, 32).map(open),
    openWithPassword: async (path, password) => password === "secret" ? open(path.replace(/locked/i, "unlocked")) : { path, info: null, error: null, needsPassword: true },
    docInfo: async (id) => clone(get(id).info),
    closeDoc: async (id) => { docs.delete(id); },
    renderPage: async (_id, _page, width, height) => {
      const rgba = new Uint8ClampedArray(width * height * 4).fill(255);
      return { width, height, rgba };
    },
    search: async (id, query, matchCase) => {
      const d = get(id);
      if (!query.trim()) return [];
      const hits: Hit[] = [];
      d.text.forEach((t, page) => {
        const hay = matchCase ? t : t.toLowerCase(), q = matchCase ? query : query.toLowerCase();
        let at = hay.indexOf(q);
        while (at >= 0) { hits.push({ page, rects: [[72 + at * 6, 700, 72 + (at + q.length) * 6, 714]], context: t }); at = hay.indexOf(q, at + q.length); }
      });
      return hits;
    },
    selectText: async (id, page) => ({ rects: [[72, 700, 300, 714]], text: get(id).text[page] ?? "" }),
    pageText: async (id, page) => get(id).text[page] ?? "",
    pageLinks: async () => clone(opts.links ?? []),
    addAnnotation: async (id, a) => edit(id, (i) => {
      const page = i.annotations.filter((x) => x.page === a.page).length;
      const sub = ({ highlight: "Highlight", underline: "Underline", strikeOut: "StrikeOut", note: "Text", ink: "Ink", rectangle: "Square", line: "Line", callout: "FreeText", signature: "Stamp" } as Record<string, string>)[a.shape.kind];
      const rect = "rect" in a.shape ? a.shape.rect : "rects" in a.shape ? a.shape.rects[0] : [0, 0, 20, 20];
      const ai: AnnotInfo = { page: a.page, index: page, subtype: sub, contents: a.contents ?? "", author: a.author ?? "", modified: "D:20261212000000", rect: rect as AnnotInfo["rect"], color: a.color ?? null, id: "a" + Date.now() + page };
      i.annotations.push(ai);
    }),
    deleteAnnotation: async (id, page, index) => edit(id, (i) => {
      i.annotations = i.annotations.filter((a) => !(a.page === page && a.index === index));
      let k = 0; i.annotations.forEach((a) => { if (a.page === page) a.index = k++; });
    }),
    setAnnotationText: async (id, page, index, text) => edit(id, (i) => { const a = i.annotations.find((x) => x.page === page && x.index === index); if (a) a.contents = text; }),
    fillField: async (id, name, value) => edit(id, (i) => { const f = i.form.fields.find((x) => x.name === name); if (!f) throw new Error("No field named " + name); f.value = value; }),
    rotatePages: async (id, pages, degrees) => edit(id, (i) => pages.forEach((p) => { i.pages[p].rotate = (((i.pages[p].rotate + degrees) % 360) + 360) % 360; })),
    deletePages: async (id, pages) => {
      if (pages.length >= get(id).info.pages.length) throw new Error("A PDF needs at least one page, so the last page stays.");
      return edit(id, (i) => { i.pages = i.pages.filter((_, k) => !pages.includes(k)); });
    },
    reorderPages: async (id, order) => edit(id, (i) => { i.pages = order.map((k) => i.pages[k]); }),
    undo: async (id) => { const d = get(id); const prev = d.undo.pop(); if (!prev) throw new Error("Nothing to undo."); d.redo.push(d.info); d.info = { ...prev, dirty: true, canUndo: d.undo.length > 0, canRedo: true }; return clone(d.info); },
    redo: async (id) => { const d = get(id); const n = d.redo.pop(); if (!n) throw new Error("Nothing to redo."); d.undo.push(d.info); d.info = { ...n, dirty: true, canUndo: true, canRedo: d.redo.length > 0 }; return clone(d.info); },
    saveDoc: async (id, path) => { const d = get(id); const p = path ?? d.info.path; if (!p) throw new Error("Choose where to save this PDF."); saved.push(p); d.info.path = p; d.info.name = p.split(/[\\/]/).pop()!; d.info.dirty = false; return clone(d.info); },
    saveFlattenedCopy: async (id, path) => { saved.push(path); return get(id).info.form.fields.length; },
    extractPages: async (id, spec, path) => { const n = parsePageList(spec, get(id).info.pages.length).length; saved.push(path); return n; },
    splitDoc: async (id, spec, every, base) => {
      const count = get(id).info.pages.length;
      const groups = spec && spec.trim() ? parseGroups(spec, count) : every ? everyN(count, every) : (() => { throw new Error("Choose page ranges or a number of pages per file."); })();
      const stem = base.replace(/\.pdf$/i, "");
      const out = groups.map((_, k) => stem + "-part" + (k + 1) + ".pdf");
      saved.push(...out);
      return out;
    },
    mergeFiles: async (paths) => {
      if (paths.length < 2) throw new Error("Choose at least two PDFs to merge.");
      const info = makeInfo("Merged.pdf", null, paths.length * (opts.pages ?? 3));
      info.dirty = true;
      docs.set(info.id, { info, undo: [], redo: [], text: info.pages.map(() => "") });
      return clone(info);
    },
    openExternal: async (url) => { const c = checkUrl(url); if (!c.ok) throw new Error(c.reason); external.push(c.url); },
    getSettings: () => delay(clone(settings)),
    setSettings: async (s) => { settings = normalizeSettings(s); return clone(settings); },
    clearLocalData: async () => { settings = normalizeSettings(DEFAULT_SETTINGS); sigs = []; return clone(settings); },
    sigList: async () => sigs.map((s) => clone(s.e)),
    sigAdd: async (name, kind, pngB64) => {
      if (!["draw", "type", "image"].includes(kind)) throw new Error("Unknown signature kind.");
      const e: SigEntry = { id: "sig" + (sigs.length + 1) + "-" + Date.now(), name: name || "Signature", kind, created: "D:20261212000000", width: 300, height: 100 };
      sigs.push({ e, png: pngB64 });
      return clone(e);
    },
    sigGet: async (id) => { const s = sigs.find((x) => x.e.id === id); if (!s) throw new Error("That signature is gone."); return s.png; },
    sigRemove: async (id) => { sigs = sigs.filter((x) => x.e.id !== id); },
    startupFiles: async () => opts.startup ?? [],
    appInfo: async () => ({ version: VERSION, pdfium: null, pdfiumError: "Preview mode: the PDF engine runs only in the desktop app.", os: "browser" }),
    pickOpen: async (multiple) => { const p = opts.pickOpen ?? ["C:/Samples/Sample.pdf"]; return multiple ? p : p.slice(0, 1); },
    pickSave: async (suggested) => opts.pickSave === undefined ? suggested : opts.pickSave,
    ask: async () => opts.askAnswer ?? true,
    onOpenFiles: () => () => undefined,
  };
}

export async function createApi(): Promise<Api> {
  if (isDesktop) return tauriApi();
  // Browser preview: "?demo" opens a sample, "?theme=jungle" picks a theme (for screenshots).
  const q = new URLSearchParams(typeof location !== "undefined" ? location.search : "");
  return mockApi({ startup: q.has("demo") ? ["C:/Samples/Sample.pdf"] : [], settings: q.get("theme") ? { theme: q.get("theme") as Settings["theme"] } : {} });
}
