import { useEffect, useState } from "react";
import type { Api } from "../lib/api";
import { LINKS, VERSION } from "../lib/api";
import type { AppInfo, DocInfo, Settings } from "../lib/types";
import { FONT_FAMILIES, MAX_FONT, MIN_FONT, THEMES, normalizeSettings, resolveTheme } from "../lib/theme";
import { checkUrl } from "../lib/links";
import { describePages, everyN, parseGroups, parsePageList } from "../lib/pages";
import { Icon } from "./Icon";
import { Modal } from "./Modal";

export function Brand({ size = "md" }: { size?: "md" | "lg" }) {
  return <span className={"brand brand-" + size}><span className="tek">Tek</span><span className="pdf">PDF</span></span>;
}

/** Before any link leaves TekPDF: the whole address, in plain view, and a clear choice. */
export function UrlConfirm({ url, onOpen, onClose }: { url: string; onOpen(url: string): void; onClose(): void }) {
  const c = checkUrl(url);
  return (
    <Modal title="Open this link?" onClose={onClose}>
      {c.ok ? (
        <div className="form-col">
          <p className="hint">This PDF wants to open a {c.scheme === "mailto" ? "new email" : "web page"} in your browser. Check the full address first:</p>
          <code className="url-box" data-testid="confirm-url">{c.url}</code>
          <p className="small">{c.scheme === "mailto" ? "To: " : "Website: "}<b>{c.host}</b></p>
          {c.scheme === "http" ? <p className="small warn-text"><Icon name="warn" /> This address is not secure (http, not https).</p> : null}
          <div className="row-btns">
            <button className="btn" onClick={() => { onOpen(c.url); onClose(); }} autoFocus><Icon name="external" />Open in browser</button>
            <button className="btn ghost" onClick={() => { void navigator.clipboard?.writeText(c.url); onClose(); }}><Icon name="copy" />Copy address</button>
            <button className="btn ghost" onClick={onClose}>Cancel</button>
          </div>
        </div>
      ) : (
        <div className="form-col">
          <p className="warn-text"><Icon name="shield" /> {c.reason}</p>
          <code className="url-box">{url.slice(0, 300)}</code>
          <div className="row-btns"><button className="btn" onClick={onClose}>OK</button></div>
        </div>
      )}
    </Modal>
  );
}

export function PasswordDialog({ path, wrong, onSubmit, onClose }: { path: string; wrong: boolean; onSubmit(pw: string): void; onClose(): void }) {
  const [pw, setPw] = useState("");
  return (
    <Modal title="This PDF is locked" onClose={onClose}>
      <form className="form-col" onSubmit={(e) => { e.preventDefault(); onSubmit(pw); }}>
        <p className="hint">{path.split(/[\\/]/).pop()} needs its password to open.</p>
        <label>Password<input type="password" autoFocus value={pw} onChange={(e) => setPw(e.target.value)} aria-label="Password" /></label>
        {wrong ? <p className="small warn-text">That password did not work. Try again.</p> : null}
        <div className="row-btns"><button className="btn" type="submit" disabled={!pw}>Open</button><button type="button" className="btn ghost" onClick={onClose}>Cancel</button></div>
      </form>
    </Modal>
  );
}

/** A one-line (or multi-line) question, for notes and callouts. */
export function TextPrompt({ title, label, initial, onDone }: { title: string; label: string; initial?: string; onDone(v: string | null): void }) {
  const [v, setV] = useState(initial ?? "");
  return (
    <Modal title={title} onClose={() => onDone(null)}>
      <form className="form-col" onSubmit={(e) => { e.preventDefault(); onDone(v); }}>
        <label>{label}<textarea autoFocus rows={4} value={v} aria-label={label} onChange={(e) => setV(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); onDone(v); } }} /></label>
        <p className="hint">Ctrl+Enter to finish.</p>
        <div className="row-btns"><button className="btn" type="submit">OK</button><button type="button" className="btn ghost" onClick={() => onDone(null)}>Cancel</button></div>
      </form>
    </Modal>
  );
}

/** Pick PDFs, put them in order, merge into a new tab (nothing is written until you save it). */
export function MergeDialog({ api, onMerged, onError, onClose }: { api: Api; onMerged(info: DocInfo): void; onError(e: unknown): void; onClose(): void }) {
  const [files, setFiles] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const add = async () => { const p = await api.pickOpen(true, "Choose PDFs to merge"); if (p.length) setFiles((f) => [...f, ...p.filter((x) => !f.includes(x))]); };
  const move = (i: number, d: number) => setFiles((f) => { const n = [...f]; const j = i + d; if (j < 0 || j >= n.length) return f; [n[i], n[j]] = [n[j], n[i]]; return n; });
  return (
    <Modal title="Merge PDFs" onClose={onClose} wide>
      <div className="form-col">
        <p className="hint">Add the PDFs in the order you want them. The merged file opens in a new tab; save it wherever you like.</p>
        <ol className="merge-list">
          {files.map((f, i) => (
            <li key={f}>
              <span className="ellipsis" title={f}>{f.split(/[\\/]/).pop()}</span>
              <span className="muted small ellipsis">{f}</span>
              <button className="icon-btn tiny ghost" aria-label="Move up" title="Move up" disabled={i === 0} onClick={() => move(i, -1)}><Icon name="up" /></button>
              <button className="icon-btn tiny ghost" aria-label="Move down" title="Move down" disabled={i === files.length - 1} onClick={() => move(i, 1)}><Icon name="down" /></button>
              <button className="icon-btn tiny ghost danger" aria-label="Remove" title="Remove" onClick={() => setFiles(files.filter((x) => x !== f))}><Icon name="close" /></button>
            </li>
          ))}
        </ol>
        {!files.length ? <p className="hint">No files yet.</p> : null}
        <div className="row-btns">
          <button className="btn ghost" onClick={() => void add()}><Icon name="plus" />Add PDFs…</button>
          <button className="btn" disabled={files.length < 2 || busy} onClick={async () => {
            setBusy(true);
            try { onMerged(await api.mergeFiles(files)); onClose(); } catch (e) { onError(e); } finally { setBusy(false); }
          }}><Icon name="merge" />{busy ? "Merging…" : "Merge " + files.length + " files"}</button>
        </div>
      </div>
    </Modal>
  );
}

/** Split into several files, or pull some pages out into one new file. */
export function SplitDialog({ api, info, page, onDone, onError, onClose }: { api: Api; info: DocInfo; page: number; onDone(msg: string): void; onError(e: unknown): void; onClose(): void }) {
  const count = info.pages.length;
  const [mode, setMode] = useState<"extract" | "ranges" | "every">("extract");
  const [spec, setSpec] = useState(String(page + 1));
  const [every, setEvery] = useState(1);
  const [busy, setBusy] = useState(false);
  let preview = "", problem = "";
  try {
    if (mode === "extract") preview = parsePageList(spec, count).length + " page(s): " + describePages(parsePageList(spec, count)) + " → one new PDF";
    else if (mode === "ranges") preview = parseGroups(spec, count).length + " new PDFs";
    else preview = everyN(count, every).length + " new PDFs of up to " + every + " page(s)";
  } catch (e) { problem = e instanceof Error ? e.message : String(e); }
  const stem = info.name.replace(/\.pdf$/i, "");
  const go = async () => {
    setBusy(true);
    try {
      if (mode === "extract") {
        const path = await api.pickSave(stem + "-pages.pdf", "Save extracted pages as");
        if (!path) return;
        const n = await api.extractPages(info.id, spec, path);
        onDone("Saved " + n + " page(s) to " + path);
      } else {
        const base = await api.pickSave(stem + ".pdf", "Choose a name; parts are saved beside it as name-part1.pdf, name-part2.pdf…");
        if (!base) return;
        const out = await api.splitDoc(info.id, mode === "ranges" ? spec : null, mode === "every" ? every : null, base);
        onDone("Split into " + out.length + " files beside " + base);
      }
      onClose();
    } catch (e) { onError(e); } finally { setBusy(false); }
  };
  return (
    <Modal title="Split or extract pages" onClose={onClose}>
      <div className="form-col">
        <div className="seg" role="group" aria-label="What to do">
          <button className={mode === "extract" ? "on" : ""} onClick={() => setMode("extract")}>Extract pages</button>
          <button className={mode === "ranges" ? "on" : ""} onClick={() => setMode("ranges")}>Split by ranges</button>
          <button className={mode === "every" ? "on" : ""} onClick={() => setMode("every")}>Split every N pages</button>
        </div>
        {mode === "every"
          ? <label>Pages per file<input type="number" min={1} max={count} value={every} onChange={(e) => setEvery(Math.max(1, Number(e.target.value) || 1))} /></label>
          : <label>{mode === "extract" ? "Pages to extract" : "Ranges (one file each)"}<input type="text" value={spec} onChange={(e) => setSpec(e.target.value)} placeholder="e.g. 1-3, 5, 9-" /></label>}
        <p className="hint">This PDF has {count} pages. Your original file is not changed.</p>
        {problem ? <p className="small warn-text">{problem}</p> : <p className="small">{preview}</p>}
        <div className="row-btns"><button className="btn" disabled={!!problem || busy} onClick={() => void go()}><Icon name={mode === "extract" ? "extract" : "split"} />{busy ? "Working…" : mode === "extract" ? "Extract…" : "Split…"}</button><button className="btn ghost" onClick={onClose}>Cancel</button></div>
      </div>
    </Modal>
  );
}

export function SettingsDialog({ settings, onChange, onClearData, onClose }: { settings: Settings; onChange(s: Settings): void; onClearData(): void; onClose(): void }) {
  const set = (p: Partial<Settings>) => onChange(normalizeSettings({ ...settings, ...p }));
  const v = resolveTheme(settings);
  const colour = (k: keyof Settings["custom"], label: string, fallback: string) => (
    <label className="pick">{label}
      <input type="color" aria-label={label + " colour"} value={settings.custom[k] ?? fallback} onChange={(e) => set({ custom: { ...settings.custom, [k]: e.target.value } })} />
    </label>
  );
  return (
    <Modal title="Settings" onClose={onClose} wide>
      <div className="form-col">
        <div className="set-group">
          <h3>Theme</h3>
          <div className="theme-cards">
            {Object.entries(THEMES).map(([k, t]) => (
              <button key={k} className={"theme-card" + (settings.theme === k ? " on" : "")} aria-pressed={settings.theme === k}
                style={{ background: "linear-gradient(135deg, " + t.vars.bg1 + ", " + t.vars.bg3 + ")", color: t.vars.text }}
                onClick={() => set({ theme: k as Settings["theme"], custom: { text: null, accent: null, background: null, button: null } })}>
                <span className="tc-chip" style={{ background: t.vars.button, color: t.vars.buttonText }}>Aa</span>{t.label}
              </button>
            ))}
          </div>
          <h3>Custom colours</h3>
          <div className="color-row">
            {colour("text", "Text", v.text)}{colour("accent", "Accent", v.accent)}{colour("background", "Background", v.bg2)}{colour("button", "Buttons", v.button)}
          </div>
          <div className="row-btns"><button className="btn ghost small" onClick={() => set({ custom: { text: null, accent: null, background: null, button: null } })}>Reset colours</button></div>
        </div>
        <div className="set-group">
          <h3>Text</h3>
          <div className="form-row">
            <label>Font<select value={settings.fontFamily} onChange={(e) => set({ fontFamily: e.target.value })}>{FONT_FAMILIES.map((f) => <option key={f}>{f}</option>)}</select></label>
            <label>Size<input type="number" min={MIN_FONT} max={MAX_FONT} value={settings.fontSize} onChange={(e) => set({ fontSize: Number(e.target.value) })} /></label>
          </div>
        </div>
        <div className="set-group">
          <h3>Reading</h3>
          <div className="form-row">
            <label>Start zoom<select value={settings.defaultZoom} onChange={(e) => set({ defaultZoom: e.target.value as Settings["defaultZoom"] })}>
              <option value="fit-width">Fit width</option><option value="fit-page">Fit page</option><option value="100">100%</option></select></label>
            <label>Page layout<select value={settings.layout} onChange={(e) => set({ layout: e.target.value as Settings["layout"] })}>
              <option value="continuous">Continuous</option><option value="single">Single page</option><option value="spread">Two-page spread</option></select></label>
            <label>Reading mode<select aria-label="Default reading mode" value={settings.readingMode} onChange={(e) => set({ readingMode: e.target.value as Settings["readingMode"] })}>
              <option value="normal">Normal</option><option value="dark">Dark</option><option value="sepia">Sepia</option></select></label>
          </div>
          <label className="check"><input type="checkbox" checked={settings.showSidebar} onChange={(e) => set({ showSidebar: e.target.checked })} />Show the sidebar when a PDF opens</label>
        </div>
        <div className="set-group">
          <h3>Comments and privacy</h3>
          <label>Your name on comments<input type="text" value={settings.authorName} maxLength={60} placeholder="(left blank: no name)" onChange={(e) => onChange({ ...settings, authorName: e.target.value })} onBlur={() => set({})} /></label>
          <label className="check"><input type="checkbox" checked={settings.rememberRecent} onChange={(e) => set({ rememberRecent: e.target.checked })} />Remember recently opened files</label>
          <label className="check"><input type="checkbox" checked={settings.updateCheck} onChange={(e) => set({ updateCheck: e.target.checked })} />Remind me to check for updates (off by default)</label>
          <p className="hint">TekPDF never goes online by itself. With the reminder on, it offers to open the releases page in your browser when it starts.</p>
          <div className="row-btns"><button className="btn ghost danger" onClick={onClearData}><Icon name="trash" />Clear all local data…</button></div>
          <p className="hint">Removes your settings, recent files list and saved signatures from this computer. Your PDFs are not touched.</p>
        </div>
      </div>
    </Modal>
  );
}

export function AboutDialog({ api, onLink, onClose }: { api: Api; onLink(url: string): void; onClose(): void }) {
  const [info, setInfo] = useState<AppInfo | null>(null);
  useEffect(() => { api.appInfo().then(setInfo).catch(() => undefined); }, [api]);
  return (
    <Modal title="About" onClose={onClose}>
      <div className="about">
        <img src="/icon.png" alt="" className="about-icon" />
        <Brand size="lg" />
        <p className="muted">Version {info?.version ?? VERSION}</p>
        <p>A fast, private PDF reader and editor for Windows. Read, mark up, fill forms, sign, and rearrange pages, all offline. No accounts, no subscriptions, no tracking.</p>
        <p className="small muted">{info?.pdfium ? "PDF engine: PDFium " + info.pdfium.version + " (" + info.pdfium.release + "), scripts and XFA switched off." : info?.pdfiumError ?? ""}</p>
        <p className="small">Free and open source under the MIT License. © 2026 Napištu / TekTribe.</p>
        <div className="row-btns center">
          <button className="btn" onClick={() => onLink(LINKS.github)}><Icon name="external" />GitHub</button>
          <button className="btn ghost" onClick={() => onLink(LINKS.overseer)}><Icon name="external" />overseer.ae</button>
          <button className="btn ghost" onClick={() => onLink(LINKS.releases)}><Icon name="external" />Check for updates</button>
        </div>
        <p className="hint">Links open in your browser after you confirm. TekPDF itself never connects to the internet.</p>
      </div>
    </Modal>
  );
}
