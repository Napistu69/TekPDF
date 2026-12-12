import { useCallback, useEffect, useRef, useState } from "react";
import { createApi, LINKS, type Api } from "./lib/api";
import type { AnnotInfo, DocInfo, Layout, OpenResult, ReadingMode, Settings } from "./lib/types";
import { applyTheme, DEFAULT_SETTINGS, normalizeSettings } from "./lib/theme";
import { clampScale, zoomStep } from "./lib/geometry";
import { describePages } from "./lib/pages";
import { blockedWords } from "./lib/links";
import { DEFAULT_COLOURS, TOOLS, type Tool } from "./lib/annot";
import type { Command } from "./lib/palette";
import { TitleBar } from "./components/TitleBar";
import { Tabs } from "./components/Tabs";
import { Toolbar } from "./components/Toolbar";
import { Sidebar, type SidePanel } from "./components/Sidebar";
import { Viewer, type Jump, type PageSelection, type PendingSig, type ViewTab, type Zoom } from "./components/Viewer";
import { SearchBar, type SearchState } from "./components/SearchBar";
import { CommandPalette } from "./components/CommandPalette";
import { AboutDialog, Brand, MergeDialog, PasswordDialog, SettingsDialog, SplitDialog, TextPrompt, UrlConfirm } from "./components/Dialogs";
import { SignatureLibrary } from "./components/Signatures";
import { Toasts, type Toast } from "./components/Toasts";
import { Banner } from "./components/Modal";
import { Icon } from "./components/Icon";

type Dialog =
  | { kind: "settings" } | { kind: "about" } | { kind: "merge" } | { kind: "split" } | { kind: "signatures" }
  | { kind: "url"; url: string } | { kind: "password"; path: string; wrong: boolean }
  | { kind: "prompt"; title: string; label: string; initial?: string; resolve(v: string | null): void };

const NO_SEARCH: SearchState = { query: "", matchCase: false, wholeWord: false, hits: [], index: 0, busy: false, done: false };

export const errText = (e: unknown) => (e instanceof Error ? e.message : typeof e === "string" ? e : "Something went wrong.");

export default function App({ api: given }: { api?: Api }) {
  const [api, setApi] = useState<Api | null>(given ?? null);
  const [settings, setSettingsState] = useState<Settings>(DEFAULT_SETTINGS);
  const [tabs, setTabs] = useState<ViewTab[]>([]);
  const [active, setActive] = useState<number | null>(null);
  const [tool, setTool] = useState<Tool>("select");
  const [colors, setColors] = useState<Record<Tool, string>>({ ...DEFAULT_COLOURS });
  const [sidebar, setSidebar] = useState(true);
  const [panel, setPanel] = useState<SidePanel>("thumbs");
  const [picked, setPicked] = useState<number[]>([]);
  const [search, setSearch] = useState<SearchState | null>(null);
  const [palette, setPalette] = useState(false);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [jump, setJump] = useState<Jump | null>(null);
  const [pendingSig, setPendingSig] = useState<PendingSig | null>(null);
  const [selection, setSelection] = useState<PageSelection | null>(null);
  const [dismissed, setDismissed] = useState<Record<string, boolean>>({});
  const [updateNote, setUpdateNote] = useState(false);
  const toastId = useRef(1);

  const tab = tabs.find((t) => t.info.id === active) ?? null;
  const info = tab?.info ?? null;
  const editable = !!info && !info.readOnly;

  const toast = useCallback((text: string, tone: Toast["tone"] = "info") => {
    const id = toastId.current++;
    setToasts((t) => [...t.slice(-3), { id, text, tone }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), tone === "info" ? 4000 : 7000);
  }, []);
  const fail = useCallback((e: unknown) => toast(errText(e), "error"), [toast]);

  // Start-up: the backend, settings, files from the command line.
  useEffect(() => {
    let alive = true;
    (async () => {
      const a = given ?? (await createApi());
      if (!alive) return;
      setApi(a);
      const s = normalizeSettings(await a.getSettings().catch(() => DEFAULT_SETTINGS));
      setSettingsState(s);
      setSidebar(s.showSidebar);
      if (s.updateCheck) setUpdateNote(true);
      const files = await a.startupFiles().catch(() => []);
      if (files.length) void openPaths(a, files, s);
    })();
    return () => { alive = false; };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => { applyTheme(settings); }, [settings]);

  const saveSettings = useCallback(async (s: Settings) => {
    setSettingsState(s);
    if (api) { try { setSettingsState(await api.setSettings(s)); } catch (e) { fail(e); } }
  }, [api, fail]);

  const newTab = (d: DocInfo, s: Settings): ViewTab => ({
    info: d, version: 0, page: 0, layout: s.layout, mode: s.readingMode,
    zoom: s.defaultZoom === "100" ? "custom" : s.defaultZoom, scale: 1,
  });

  const addDoc = useCallback((d: DocInfo, s: Settings = settings) => {
    setTabs((ts) => ts.some((t) => t.info.id === d.id) ? ts : [...ts, newTab(d, s)]);
    setActive(d.id);
  }, [settings]); // eslint-disable-line react-hooks/exhaustive-deps

  const handleOpen = useCallback((r: OpenResult, s: Settings) => {
    if (r.info) {
      addDoc(r.info, s);
      if (r.info.security.blocked.length) toast("TekPDF switched off " + r.info.security.blocked.length + " unsafe action(s) in " + r.info.name + ".", "warn");
    } else if (r.needsPassword) setDialog({ kind: "password", path: r.path, wrong: false });
    else toast((r.path.split(/[\\/]/).pop() ?? r.path) + ": " + (r.error ?? "could not be opened."), "error");
  }, [addDoc, toast]);

  const refreshRecent = useCallback(async (a: Api) => { try { const s = await a.getSettings(); setSettingsState((o) => ({ ...o, recent: s.recent })); } catch { /* keep the old list */ } }, []);

  const openPaths = useCallback(async (a: Api, paths: string[], s: Settings = settings) => {
    try {
      const rs = await a.openFiles(paths);
      rs.forEach((r) => handleOpen(r, s));
      void refreshRecent(a);
    } catch (e) { fail(e); }
  }, [settings, handleOpen, fail, refreshRecent]);

  useEffect(() => api?.onOpenFiles((p) => void openPaths(api, p)), [api, openPaths]);

  const open = async () => { if (!api) return; const p = await api.pickOpen(true, "Open PDF"); if (p.length) await openPaths(api, p); };

  const updateTab = useCallback((id: number, f: (t: ViewTab) => ViewTab) => setTabs((ts) => ts.map((t) => (t.info.id === id ? f(t) : t))), []);
  const setInfo = useCallback((d: DocInfo) => {
    updateTab(d.id, (t) => ({ ...t, info: d, version: t.version + 1, page: Math.min(t.page, d.pages.length - 1) }));
    setPicked((p) => p.filter((i) => i < d.pages.length));
  }, [updateTab]);
  const patch = (p: Partial<ViewTab>) => { if (tab) updateTab(tab.info.id, (t) => ({ ...t, ...p })); };

  const act = async (f: (a: Api, d: DocInfo) => Promise<DocInfo>, ok?: string) => {
    if (!api || !info) return;
    try { setInfo(await f(api, info)); if (ok) toast(ok); } catch (e) { fail(e); }
  };

  const saveAs = async () => {
    if (!api || !info) return;
    const path = await api.pickSave(info.path ?? info.name, "Save PDF as");
    if (!path) return;
    try { const d = await api.saveDoc(info.id, path); setInfo(d); toast("Saved " + d.name); void refreshRecent(api); } catch (e) { fail(e); }
  };
  const save = async () => {
    if (!api || !info) return;
    if (!info.path) return saveAs();
    try { const d = await api.saveDoc(info.id, null); setInfo(d); toast("Saved " + d.name); } catch (e) { fail(e); }
  };
  const flatten = async () => {
    if (!api || !info) return;
    const path = await api.pickSave(info.name.replace(/\.pdf$/i, "") + "-flattened.pdf", "Save flattened copy as");
    if (!path) return;
    try { const n = await api.saveFlattenedCopy(info.id, path); toast("Saved a flattened copy (" + n + " item(s) burned in). Your open file is unchanged."); } catch (e) { fail(e); }
  };

  const closeTab = async (id: number) => {
    if (!api) return;
    const t = tabs.find((x) => x.info.id === id);
    if (t?.info.dirty && !(await api.ask(t.info.name + " has unsaved changes. Close it anyway?", "Unsaved changes", "Close without saving", "Keep open"))) return;
    try { await api.closeDoc(id); } catch { /* already closed */ }
    setTabs((ts) => {
      const rest = ts.filter((x) => x.info.id !== id);
      if (active === id) setActive(rest.length ? rest[Math.max(0, ts.findIndex((x) => x.info.id === id) - 1)].info.id : null);
      return rest;
    });
    setSearch(null); setSelection(null);
  };

  const closeWindow = async () => {
    if (!api) return;
    const dirty = tabs.filter((t) => t.info.dirty);
    if (dirty.length && !(await api.ask(dirty.length + " PDF(s) have unsaved changes: " + dirty.map((t) => t.info.name).join(", ") + ". Quit anyway?", "Unsaved changes", "Quit without saving", "Cancel"))) return;
    if (api.desktop) { const { getCurrentWindow } = await import("@tauri-apps/api/window"); await getCurrentWindow().destroy(); }
  };

  const targetPages = () => (picked.length ? picked : tab ? [tab.page] : []);
  const rotate = (pages = targetPages()) => act((a, d) => a.rotatePages(d.id, pages, 90), "Rotated page " + describePages(pages) + ".");
  const deletePages = async (pages = targetPages()) => {
    if (!api || !info) return;
    if (pages.length >= info.pages.length) return toast("A PDF needs at least one page, so the last page stays.", "warn");
    if (!(await api.ask("Delete page " + describePages(pages) + "? You can undo this until you close the file.", "Delete pages", "Delete", "Cancel"))) return;
    await act((a, d) => a.deletePages(d.id, pages), "Deleted page " + describePages(pages) + ".");
    setPicked([]);
  };
  const reorder = (order: number[]) => act((a, d) => a.reorderPages(d.id, order), "Pages reordered.");
  const undo = () => { if (info?.canUndo) void act((a, d) => a.undo(d.id)); };
  const redo = () => { if (info?.canRedo) void act((a, d) => a.redo(d.id)); };

  const zoomTo = (z: Zoom, scale?: number) => patch({ zoom: z, ...(scale ? { scale: clampScale(scale) } : {}) });
  const zoomBy = (dir: 1 | -1) => { if (tab) zoomTo("custom", zoomStep(tab.scale, dir)); };
  const goTo = (page: number, rect?: Jump["rect"]) => { if (!tab) return; const p = Math.max(0, Math.min(tab.info.pages.length - 1, page)); if (tab.layout === "single") patch({ page: p }); setJump({ page: p, rect, nonce: Date.now() + Math.random() }); };

  const prompt = (title: string, label: string, initial?: string) => new Promise<string | null>((resolve) => setDialog({ kind: "prompt", title, label, initial, resolve }));
  const pickTool = (t: Tool) => { setTool(t); setPendingSig(null); if (t !== "select") setSelection(null); };

  // Search
  const runSearch = async (s: SearchState) => {
    if (!api || !info) return;
    if (!s.query.trim()) return setSearch({ ...s, hits: [], done: false });
    setSearch({ ...s, busy: true });
    try {
      const hits = await api.search(info.id, s.query, s.matchCase, s.wholeWord);
      const from = hits.findIndex((h) => h.page >= (tab?.page ?? 0));
      const index = Math.max(0, from);
      setSearch({ ...s, hits, index, busy: false, done: true });
      if (hits.length) goTo(hits[index].page, hits[index].rects[0]);
    } catch (e) { setSearch({ ...s, busy: false }); fail(e); }
  };
  const stepSearch = (d: 1 | -1) => {
    if (!search?.hits.length) return;
    const index = (search.index + d + search.hits.length) % search.hits.length;
    setSearch({ ...search, index });
    goTo(search.hits[index].page, search.hits[index].rects[0]);
  };
  useEffect(() => { setSearch((s) => (s ? { ...s, hits: [], done: false } : s)); setSelection(null); setPicked([]); }, [active]);

  const editAnnot = async (a: AnnotInfo) => {
    const text = await prompt("Edit comment", "Comment text", a.contents);
    if (text !== null) await act((x, d) => x.setAnnotationText(d.id, a.page, a.index, text));
  };
  const deleteAnnot = (a: AnnotInfo) => act((x, d) => x.deleteAnnotation(d.id, a.page, a.index), "Comment deleted.");

  const clearData = async () => {
    if (!api) return;
    if (!(await api.ask("Remove your settings, recent files and saved signatures from this computer? Your PDFs are not touched.", "Clear all local data", "Clear everything", "Cancel"))) return;
    try { const s = await api.clearLocalData(); setSettingsState(s); setPendingSig(null); toast("All local data cleared."); } catch (e) { fail(e); }
  };

  const openExternal = async (url: string) => { if (!api) return; try { await api.openExternal(url); } catch (e) { fail(e); } };

  const commands: Command[] = (() => {
    const has = !!info;
    const c: Command[] = [
      { id: "open", group: "File", label: "Open PDF…", keys: "Ctrl+O", run: () => void open() },
      { id: "save", group: "File", label: "Save", keys: "Ctrl+S", run: () => void save(), enabled: editable },
      { id: "saveas", group: "File", label: "Save As…", keys: "Ctrl+Shift+S", run: () => void saveAs(), enabled: has },
      { id: "flatten", group: "File", label: "Save flattened copy…", run: () => void flatten(), enabled: editable },
      { id: "close", group: "File", label: "Close tab", keys: "Ctrl+W", run: () => info && void closeTab(info.id), enabled: has },
      { id: "merge", group: "Pages", label: "Merge PDFs…", run: () => setDialog({ kind: "merge" }) },
      { id: "split", group: "Pages", label: "Split or extract pages…", run: () => setDialog({ kind: "split" }), enabled: has },
      { id: "rotate", group: "Pages", label: "Rotate page clockwise", keys: "Ctrl+R", run: () => void rotate(), enabled: editable },
      { id: "delete", group: "Pages", label: "Delete page", run: () => void deletePages(), enabled: editable },
      { id: "undo", group: "Edit", label: "Undo", keys: "Ctrl+Z", run: undo, enabled: !!info?.canUndo },
      { id: "redo", group: "Edit", label: "Redo", keys: "Ctrl+Y", run: redo, enabled: !!info?.canRedo },
      { id: "find", group: "Edit", label: "Find in PDF", keys: "Ctrl+F", run: () => setSearch((s) => s ?? NO_SEARCH), enabled: has },
      { id: "sign", group: "Tools", label: "Sign (signature library)…", run: () => setDialog({ kind: "signatures" }), enabled: editable },
      ...TOOLS.map((t) => ({ id: "tool-" + t.id, group: "Tools", label: t.label, keys: t.key, run: () => pickTool(t.id), enabled: t.id === "select" ? has : editable })),
      { id: "fitw", group: "View", label: "Fit width", keys: "Ctrl+0", run: () => zoomTo("fit-width"), enabled: has },
      { id: "fitp", group: "View", label: "Fit page", keys: "Ctrl+9", run: () => zoomTo("fit-page"), enabled: has },
      { id: "zin", group: "View", label: "Zoom in", keys: "Ctrl+=", run: () => zoomBy(1), enabled: has },
      { id: "zout", group: "View", label: "Zoom out", keys: "Ctrl+-", run: () => zoomBy(-1), enabled: has },
      { id: "z100", group: "View", label: "Actual size (100%)", run: () => zoomTo("custom", 1), enabled: has },
      ...(["single", "spread", "continuous"] as Layout[]).map((l) => ({ id: "lay-" + l, group: "View", label: l === "single" ? "Single page" : l === "spread" ? "Two-page spread" : "Continuous scroll", run: () => patch({ layout: l }), enabled: has })),
      ...(["normal", "dark", "sepia"] as ReadingMode[]).map((m) => ({ id: "mode-" + m, group: "View", label: "Reading mode: " + m[0].toUpperCase() + m.slice(1), run: () => patch({ mode: m }), enabled: has })),
      { id: "sidebar", group: "View", label: "Show or hide sidebar", keys: "F4", run: () => setSidebar((s) => !s), enabled: has },
      { id: "thumbs", group: "View", label: "Page thumbnails", run: () => { setSidebar(true); setPanel("thumbs"); }, enabled: has },
      { id: "outline", group: "View", label: "Bookmarks", run: () => { setSidebar(true); setPanel("outline"); }, enabled: has },
      { id: "comments", group: "View", label: "Comments list", run: () => { setSidebar(true); setPanel("comments"); }, enabled: has },
      { id: "first", group: "Go", label: "First page", keys: "Home", run: () => goTo(0), enabled: has },
      { id: "last", group: "Go", label: "Last page", keys: "End", run: () => goTo((info?.pages.length ?? 1) - 1), enabled: has },
      { id: "theme-ember", group: "Theme", label: "Ember theme", run: () => void saveSettings(normalizeSettings({ ...settings, theme: "ember", custom: DEFAULT_SETTINGS.custom })) },
      { id: "theme-jungle", group: "Theme", label: "Jungle theme", run: () => void saveSettings(normalizeSettings({ ...settings, theme: "jungle", custom: DEFAULT_SETTINGS.custom })) },
      { id: "settings", group: "App", label: "Settings", run: () => setDialog({ kind: "settings" }) },
      { id: "about", group: "App", label: "About TekPDF", run: () => setDialog({ kind: "about" }) },
    ];
    return c;
  })(); // rebuilt every render so each command sees the current document

  // Keyboard shortcuts
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      const typing = !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);
      const ctrl = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      const run = (f: () => void) => { e.preventDefault(); f(); };
      if (ctrl && k === "k") return run(() => setPalette((p) => !p));
      if (ctrl && k === "o") return run(() => void open());
      if (dialog || palette) return;
      if (ctrl && k === "f" && info) return run(() => setSearch((s) => s ?? NO_SEARCH));
      if (ctrl && k === "s" && e.shiftKey && info) return run(() => void saveAs());
      if (ctrl && k === "s" && info) return run(() => void save());
      if (ctrl && k === "w" && info) return run(() => void closeTab(info.id));
      if (ctrl && k === "tab" && tabs.length > 1) return run(() => { const i = tabs.findIndex((x) => x.info.id === active); setActive(tabs[(i + (e.shiftKey ? -1 : 1) + tabs.length) % tabs.length].info.id); });
      if (typing) return;
      if (ctrl && k === "z" && !e.shiftKey) return run(undo);
      if (ctrl && (k === "y" || (k === "z" && e.shiftKey))) return run(redo);
      if (ctrl && k === "c" && selection) return run(() => { void navigator.clipboard?.writeText(selection.text); toast("Copied the selected text."); });
      if (ctrl && (k === "=" || k === "+")) return run(() => zoomBy(1));
      if (ctrl && k === "-") return run(() => zoomBy(-1));
      if (ctrl && k === "0") return run(() => zoomTo("fit-width"));
      if (ctrl && k === "9") return run(() => zoomTo("fit-page"));
      if (ctrl && k === "r" && editable) return run(() => void rotate());
      if (e.key === "F4") return run(() => setSidebar((s) => !s));
      if (e.key === "Escape") { setPendingSig(null); setSelection(null); setTool("select"); return; }
      if (!tab || ctrl || e.altKey) return;
      if (e.key === "PageDown" && tab.layout !== "continuous") return run(() => goTo(tab.page + (tab.layout === "spread" ? 2 : 1)));
      if (e.key === "PageUp" && tab.layout !== "continuous") return run(() => goTo(tab.page - (tab.layout === "spread" ? 2 : 1)));
      if (e.key === "Home") return run(() => goTo(0));
      if (e.key === "End") return run(() => goTo(tab.info.pages.length - 1));
      const tl = TOOLS.find((x) => x.key?.toLowerCase() === k);
      if (tl && (tl.id === "select" || editable)) return run(() => pickTool(tl.id));
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });

  if (!api) return <div className="app loading"><Brand size="lg" /></div>;

  const banners: React.ReactNode[] = [];
  if (info) {
    const k = (s: string) => info.id + ":" + s;
    if (info.readOnly && !dismissed[k("ro")]) banners.push(<Banner key="ro" tone="warn" onDismiss={() => setDismissed({ ...dismissed, [k("ro")]: true })}>This PDF can be read but not edited in TekPDF: {info.readOnly}</Banner>);
    if (info.form.xfa && !dismissed[k("xfa")]) banners.push(<Banner key="xfa" tone="warn" onDismiss={() => setDismissed({ ...dismissed, [k("xfa")]: true })}>This is an older XFA form. TekPDF shows the regular form fields, but parts made only for Adobe's XFA engine may be missing. For the full form, ask the sender for a standard PDF form.</Banner>);
    if (info.form.signed && !dismissed[k("sig")]) banners.push(<Banner key="sig" tone="info" onDismiss={() => setDismissed({ ...dismissed, [k("sig")]: true })}>This PDF carries a digital signature. Saving changes to it will make that signature show as altered; use Save As to keep the original intact.</Banner>);
    if ((info.security.blocked.length || info.security.javascript) && !dismissed[k("sec")]) {
      const kinds = [...new Set(info.security.blocked.map((b) => blockedWords(b.action)))];
      banners.push(<Banner key="sec" tone="info" onDismiss={() => setDismissed({ ...dismissed, [k("sec")]: true })}><Icon name="shield" /> Protected: TekPDF switched off {info.security.blocked.length || 1} unsafe action(s) in this file ({kinds.join(", ") || "a script (JavaScript)"}). Nothing was run.</Banner>);
    }
  }
  if (updateNote) banners.push(<Banner key="upd" tone="info" onDismiss={() => setUpdateNote(false)} actions={<button className="btn small" onClick={() => { setUpdateNote(false); setDialog({ kind: "url", url: LINKS.releases }); }}>Open releases page</button>}>You asked to be reminded to check for TekPDF updates (version {"0.1.0"} here).</Banner>);

  return (
    <div className="app">
      <TitleBar fileName={info?.name ?? "No file open"} dirty={!!info?.dirty} onSettings={() => setDialog({ kind: "settings" })} onAbout={() => setDialog({ kind: "about" })} onClose={() => void closeWindow()} />
      <div className="shell">
        <Toolbar hasDoc={!!info} editable={editable} canUndo={!!info?.canUndo} canRedo={!!info?.canRedo} dirty={!!info?.dirty}
          scale={tab?.scale ?? 1} zoom={tab?.zoom ?? "fit-width"} layout={tab?.layout ?? settings.layout} mode={tab?.mode ?? settings.readingMode}
          tool={pendingSig ? "sign" : tool} color={colors[tool]} sidebar={sidebar}
          onOpen={() => void open()} onSave={() => void save()} onSaveAs={() => void saveAs()} onFlatten={() => void flatten()} onUndo={undo} onRedo={redo}
          onZoomIn={() => zoomBy(1)} onZoomOut={() => zoomBy(-1)} onZoom={(z) => zoomTo(z)} onLayout={(l) => patch({ layout: l })}
          onMode={(m) => (tab ? patch({ mode: m }) : void saveSettings({ ...settings, readingMode: m }))}
          onTool={pickTool} onColor={(c) => setColors({ ...colors, [tool]: c })} onSign={() => setDialog({ kind: "signatures" })}
          onMerge={() => setDialog({ kind: "merge" })} onSplit={() => setDialog({ kind: "split" })} onRotate={() => void rotate()} onDelete={() => void deletePages()}
          onSearch={() => setSearch((s) => s ?? NO_SEARCH)} onSidebar={() => setSidebar(!sidebar)} onPalette={() => setPalette(true)} />
        {tabs.length ? <Tabs tabs={tabs.map((t) => t.info)} active={active} onPick={setActive} onClose={(id) => void closeTab(id)} onOpen={() => void open()} /> : null}
        {search && info ? <SearchBar s={search} onChange={(p) => setSearch({ ...search, ...p })} onRun={() => void runSearch(search)} onStep={stepSearch} onClose={() => setSearch(null)} /> : null}
        {banners}
        <div className="workspace">
          {tab && sidebar ? (
            <Sidebar api={api} info={tab.info} version={tab.version} mode={tab.mode} panel={panel} page={tab.page} selected={picked}
              onPanel={setPanel} onClose={() => setSidebar(false)} onJump={(p) => goTo(p)} onSelect={setPicked}
              onReorder={(o) => void reorder(o)} onRotate={(p) => void rotate(p)} onDelete={(p) => void deletePages(p)}
              onDeleteAnnot={(a) => void deleteAnnot(a)} onEditAnnot={(a) => void editAnnot(a)} />
          ) : null}
          {tab ? (
            <Viewer api={api} tab={tab} tool={tool} color={colors[tool]} author={settings.authorName} hits={search?.hits ?? []} hitIndex={search?.index ?? 0}
              jump={jump} pendingSig={pendingSig} selection={selection} onSelection={setSelection}
              onInfo={setInfo} onPage={(p) => patch({ page: p })} onScale={(s) => updateTab(tab.info.id, (t) => ({ ...t, scale: s }))} onZoom={(s) => zoomTo("custom", s)}
              onLink={(url) => setDialog({ kind: "url", url })} onToast={toast} onError={fail} prompt={prompt}
              onSignPlaced={() => { setPendingSig(null); setTool("select"); toast("Signature placed. Save to keep it."); }} onJumpTo={(p) => goTo(p)} />
          ) : (
            <Home recent={settings.recent} onOpen={() => void open()} onMerge={() => setDialog({ kind: "merge" })} onRecent={(p) => void openPaths(api, [p])} />
          )}
        </div>
        <div className="status">
          {info ? <>
            <span className="st-page">Page <input aria-label="Page number" className="page-input" type="text" key={tab!.page} defaultValue={tab!.page + 1}
              onKeyDown={(e) => { if (e.key === "Enter") { const n = parseInt((e.target as HTMLInputElement).value, 10); if (n >= 1) goTo(n - 1); (e.target as HTMLInputElement).blur(); } }} /> of {info.pages.length}</span>
            <span className="st-msg ellipsis">{pendingSig ? "Click on a page to place the signature (Esc to cancel)." : selection ? "“" + selection.text.slice(0, 80) + "” selected — Ctrl+C copies" : info.path ?? "Not saved yet"}</span>
            {info.annotations.length ? <span>{info.annotations.length} markup(s)</span> : null}
            {info.form.fields.length ? <span>{info.form.fields.length} form field(s)</span> : null}
            <span>{info.dirty ? "Unsaved changes" : "Saved"}</span>
          </> : <span className="st-msg">Offline. Nothing leaves this computer.</span>}
        </div>
      </div>
      <Toasts items={toasts} onDismiss={(id) => setToasts((t) => t.filter((x) => x.id !== id))} />
      {palette ? <CommandPalette commands={commands} onClose={() => setPalette(false)} /> : null}
      {dialog?.kind === "settings" ? <SettingsDialog settings={settings} onChange={(s) => void saveSettings(s)} onClearData={() => void clearData()} onClose={() => setDialog(null)} /> : null}
      {dialog?.kind === "about" ? <AboutDialog api={api} onLink={(u) => void openExternal(u)} onClose={() => setDialog(null)} /> : null}
      {dialog?.kind === "url" ? <UrlConfirm url={dialog.url} onOpen={(u) => void openExternal(u)} onClose={() => setDialog(null)} /> : null}
      {dialog?.kind === "merge" ? <MergeDialog api={api} onMerged={(d) => { addDoc(d); toast("Merged into a new tab. Save it to keep it."); }} onError={fail} onClose={() => setDialog(null)} /> : null}
      {dialog?.kind === "split" && info ? <SplitDialog api={api} info={info} page={tab!.page} onDone={(m) => toast(m)} onError={fail} onClose={() => setDialog(null)} /> : null}
      {dialog?.kind === "signatures" ? <SignatureLibrary api={api} onError={fail} onClose={() => setDialog(null)}
        onUse={(e, png) => { setDialog(null); setPendingSig({ pngB64: png, aspect: e.width / Math.max(1, e.height), name: e.name }); setTool("sign"); toast("Click on the page where the signature goes."); }} /> : null}
      {dialog?.kind === "password" ? <PasswordDialog path={dialog.path} wrong={dialog.wrong} onClose={() => setDialog(null)} onSubmit={async (pw) => {
        const path = dialog.path;
        try {
          const r = await api.openWithPassword(path, pw);
          if (r.needsPassword) setDialog({ kind: "password", path, wrong: true });
          else { setDialog(null); handleOpen(r, settings); }
        } catch (e) { fail(e); }
      }} /> : null}
      {dialog?.kind === "prompt" ? <TextPrompt title={dialog.title} label={dialog.label} initial={dialog.initial} onDone={(v) => { dialog.resolve(v); setDialog(null); }} /> : null}
    </div>
  );
}

function Home({ recent, onOpen, onMerge, onRecent }: { recent: string[]; onOpen(): void; onMerge(): void; onRecent(p: string): void }) {
  return (
    <div className="home">
      <div className="home-card glass">
        <img src="/icon.png" alt="" className="about-icon" />
        <Brand size="lg" />
        <p className="muted">Read, mark up, fill, sign and rearrange PDFs. Offline, free, yours.</p>
        <div className="row-btns center">
          <button className="btn" onClick={onOpen}><Icon name="open" />Open a PDF</button>
          <button className="btn ghost" onClick={onMerge}><Icon name="merge" />Merge PDFs</button>
        </div>
        <p className="hint">Or drop PDF files onto this window. Ctrl+K shows every command.</p>
        {recent.length ? (
          <div className="recent">
            <h3>Recent files</h3>
            <ul>{recent.map((r) => <li key={r}><button className="recent-item" onClick={() => onRecent(r)} title={r}><Icon name="pdf" /><span className="ellipsis">{r.split(/[\\/]/).pop()}</span><span className="muted small ellipsis">{r}</span></button></li>)}</ul>
          </div>
        ) : null}
      </div>
    </div>
  );
}
