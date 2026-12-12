import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Api } from "../lib/api";
import type { DocInfo, Field, Hit, Layout, Link, NewAnnot, PageGeom, Pt, ReadingMode, Rect, Selection } from "../lib/types";
import { bitmapSize, currentPage, fitScale, layoutPages, rectToView, viewRectToPdf, viewToPdf, visible, zoomStep, type Placed } from "../lib/geometry";
import * as A from "../lib/annot";
import type { Tool } from "../lib/annot";
import { blockedWords } from "../lib/links";
import { Icon } from "./Icon";

export type Zoom = "fit-width" | "fit-page" | "custom";
export interface ViewTab { info: DocInfo; version: number; zoom: Zoom; scale: number; page: number; layout: Layout; mode: ReadingMode }
export interface PageSelection extends Selection { page: number }
export interface PendingSig { pngB64: string; aspect: number; name: string }
export interface Jump { page: number; nonce: number; rect?: Rect }

export interface ViewerProps {
  api: Api; tab: ViewTab; tool: Tool; color: string; author: string;
  hits: Hit[]; hitIndex: number; jump: Jump | null; pendingSig: PendingSig | null;
  selection: PageSelection | null; onSelection(s: PageSelection | null): void;
  onInfo(info: DocInfo): void; onPage(page: number): void; onScale(scale: number): void; onZoom(scale: number): void;
  onLink(url: string): void; onToast(text: string, tone?: "info" | "warn" | "error"): void; onError(e: unknown): void;
  prompt(title: string, label: string, initial?: string): Promise<string | null>;
  onSignPlaced(): void; onJumpTo(page: number): void;
}

/** The scrolling desk with the pages on it. Only pages near the window are drawn. */
export function Viewer(p: ViewerProps) {
  const { tab } = p;
  const pages = tab.info.pages;
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 900, h: 700 });
  const [top, setTop] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setSize({ w: el.clientWidth || 900, h: el.clientHeight || 700 });
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const scale = tab.zoom === "custom" ? tab.scale : fitScale(pages, tab.layout, tab.zoom, size.w, size.h);
  useEffect(() => { if (Math.abs(scale - tab.scale) > 1e-4) p.onScale(scale); });
  const lay = useMemo(() => layoutPages(pages, scale, tab.layout, tab.page, size.w), [pages, scale, tab.layout, tab.page, size.w]);

  // Keep the same spot in view when the zoom changes.
  const prev = useRef<{ scale: number; items: Placed[] }>({ scale, items: lay.items });
  useLayoutEffect(() => {
    const el = ref.current;
    const old = prev.current;
    if (el && old.scale !== scale && tab.layout !== "single") {
      const o = old.items.find((i) => i.index === tab.page), n = lay.items.find((i) => i.index === tab.page);
      if (o && n) el.scrollTop = n.top + ((el.scrollTop - o.top) / o.height) * n.height;
    }
    prev.current = { scale, items: lay.items };
  }, [scale, lay, tab.layout, tab.page]);

  // Jump to a page (outline, thumbnails, search hits, links).
  useEffect(() => {
    const el = ref.current;
    if (!p.jump || !el) return;
    if (tab.layout === "single") { p.onPage(p.jump.page); el.scrollTop = 0; return; }
    const it = lay.items.find((i) => i.index === p.jump!.page);
    if (!it) return;
    let y = it.top - 12;
    if (p.jump.rect) y = it.top + rectToView(pages[it.index], scale, p.jump.rect).top - size.h / 3;
    el.scrollTop = Math.max(0, y);
    setTop(el.scrollTop);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.jump?.nonce]);

  // Ctrl + mouse wheel zooms (a native listener, so the page itself does not zoom).
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const wheel = (e: WheelEvent) => { if (!e.ctrlKey) return; e.preventDefault(); p.onZoom(zoomStep(scale, e.deltaY < 0 ? 1 : -1)); };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, [scale, p]);

  const onScroll = () => {
    const el = ref.current;
    if (!el) return;
    setTop(el.scrollTop);
    if (tab.layout !== "single") {
      const cur = currentPage(lay.items, el.scrollTop, el.clientHeight);
      if (cur !== tab.page) p.onPage(cur);
    }
  };

  const shown = new Set(visible(lay.items, top, size.h));
  const hitsByPage = useMemo(() => {
    const m = new Map<number, { rects: Rect[]; current: boolean }[]>();
    p.hits.forEach((h, i) => { const l = m.get(h.page) ?? []; l.push({ rects: h.rects, current: i === p.hitIndex }); m.set(h.page, l); });
    return m;
  }, [p.hits, p.hitIndex]);

  return (
    <div ref={ref} className={"viewer" + (p.pendingSig ? " placing" : "") + " tool-" + p.tool} onScroll={onScroll} data-testid="viewer">
      <div className="viewer-canvas" style={{ width: lay.width, height: lay.height }}>
        {lay.items.filter((it) => shown.has(it.index)).map((it) => (
          <PageView key={tab.info.id + ":" + it.index} {...p} geom={pages[it.index]} box={it} scale={scale}
            hits={hitsByPage.get(it.index) ?? []} />
        ))}
      </div>
    </div>
  );
}

interface PageProps extends Omit<ViewerProps, "hits" | "hitIndex" | "jump"> { geom: PageGeom; box: Placed; scale: number; hits: { rects: Rect[]; current: boolean }[] }

interface Drag { a: Pt; b: Pt; stroke: Pt[] }

function PageView(p: PageProps) {
  const { api, tab, geom, box, scale } = p;
  const info = tab.info;
  const index = geom.index;
  const canvas = useRef<HTMLCanvasElement>(null);
  const layer = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<"loading" | "ready" | "error">("loading");
  const [error, setError] = useState("");
  const [links, setLinks] = useState<Link[]>([]);
  const [drag, setDrag] = useState<Drag | null>(null);
  const busy = useRef(false);
  const w = Math.round(box.width), h = Math.round(box.height);

  useEffect(() => {
    let dead = false;
    const dpr = typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1;
    const { w: bw, h: bh } = bitmapSize(w, h, dpr);
    const t = setTimeout(async () => {
      try {
        const bmp = await api.renderPage(info.id, index, bw, bh, tab.mode);
        if (dead) return;
        const cv = canvas.current;
        if (cv) {
          cv.width = bmp.width; cv.height = bmp.height;
          const ctx = cv.getContext("2d");
          if (ctx && typeof ImageData !== "undefined") ctx.putImageData(new ImageData(new Uint8ClampedArray(bmp.rgba), bmp.width, bmp.height), 0, 0);
        }
        setState("ready");
      } catch (e) {
        if (!dead) { setState("error"); setError(String(e)); }
      }
    }, 30);
    return () => { dead = true; clearTimeout(t); };
  }, [api, info.id, index, tab.version, tab.mode, w, h]);

  useEffect(() => {
    let dead = false;
    api.pageLinks(info.id, index).then((l) => { if (!dead) setLinks(l); }).catch(() => undefined);
    return () => { dead = true; };
  }, [api, info.id, index, tab.version]);

  const base = { page: index, color: p.color, author: p.author };
  const add = async (a: NewAnnot | null) => {
    if (!a) return;
    try { p.onInfo(await api.addAnnotation(info.id, a)); } catch (e) { p.onError(e); }
  };
  const pt = (e: { clientX: number; clientY: number }): Pt => {
    const r = layer.current!.getBoundingClientRect();
    return [Math.min(Math.max(0, e.clientX - r.left), box.width), Math.min(Math.max(0, e.clientY - r.top), box.height)];
  };
  const editable = !info.readOnly;

  const down = async (e: React.PointerEvent) => {
    if (e.button !== 0 || busy.current) return;
    const at = pt(e);
    if (p.pendingSig) {
      if (!editable) return p.onToast("This PDF can only be viewed, not changed.", "warn");
      busy.current = true;
      await add(A.signature(geom, scale, at, p.pendingSig.aspect, p.pendingSig.pngB64, base));
      busy.current = false;
      p.onSignPlaced();
      return;
    }
    if (p.tool !== "select" && !editable) return p.onToast("This PDF can only be viewed, not changed.", "warn");
    if (p.tool === "note") {
      busy.current = true;
      const text = await p.prompt("Sticky note", "Note text");
      busy.current = false;
      if (text !== null) await add(A.note(geom, scale, at, text, base));
      return;
    }
    if (!A.isDrag(p.tool)) return;
    (e.target as Element).setPointerCapture?.(e.pointerId);
    if (p.tool === "select") p.onSelection(null);
    setDrag({ a: at, b: at, stroke: [at] });
  };
  const move = (e: React.PointerEvent) => {
    if (!drag) return;
    const b = pt(e);
    setDrag({ a: drag.a, b, stroke: p.tool === "ink" ? [...drag.stroke, b] : drag.stroke });
  };
  const up = async () => {
    const d = drag;
    setDrag(null);
    if (!d) return;
    const t = p.tool;
    const tiny = Math.abs(d.a[0] - d.b[0]) < 3 && Math.abs(d.a[1] - d.b[1]) < 3;
    try {
      if (t === "select" || A.isMarkup(t)) {
        if (tiny) return;
        const sel = await api.selectText(info.id, index, viewToPdf(geom, scale, d.a), viewToPdf(geom, scale, d.b));
        if (t === "select") { p.onSelection(sel.text ? { ...sel, page: index } : null); return; }
        const rects = sel.rects.length ? sel.rects : t === "highlight" ? [viewRectToPdf(geom, scale, d.a, d.b)] : [];
        if (!rects.length) return p.onToast("There is no text there to mark.", "warn");
        await add(A.markup(t, rects, base));
      } else if (t === "rectangle") await add(A.rectangle(geom, scale, d.a, d.b, base));
      else if (t === "arrow") await add(A.arrow(geom, scale, d.a, d.b, base));
      else if (t === "ink") await add(A.ink(geom, scale, [d.stroke], base));
      else if (t === "callout") {
        const text = await p.prompt("Text callout", "Callout text");
        if (text !== null && text.trim()) await add(A.callout(geom, scale, d.a, d.b, text, base));
      }
    } catch (e) { p.onError(e); }
  };

  const clickLink = (l: Link) => {
    if (l.kind === "uri") p.onLink(l.target);
    else if (l.kind === "page" && l.page != null) p.onJumpTo(l.page);
    else if (l.kind === "named") {
      const n = l.target.toLowerCase(), last = info.pages.length - 1;
      const to = n === "nextpage" ? index + 1 : n === "prevpage" ? index - 1 : n === "firstpage" ? 0 : n === "lastpage" ? last : -1;
      if (to >= 0 && to <= last) p.onJumpTo(to);
    } else p.onToast("TekPDF blocked " + blockedWords(l.target) + ". Nothing was run.", "warn");
  };

  const sel = p.selection && p.selection.page === index ? p.selection : null;
  const fields = info.form.fields.flatMap((f) => f.widgets.map((wd, wi) => ({ f, wd, wi }))).filter((x) => x.wd.page === index);
  const view = (r: Rect) => rectToView(geom, scale, r);
  const style = (r: Rect) => { const v = view(r); return { left: v.left, top: v.top, width: v.width, height: v.height }; };

  return (
    <div className="page" style={{ left: box.left, top: box.top, width: box.width, height: box.height }} data-page={index + 1} aria-label={"Page " + (index + 1)}>
      <canvas ref={canvas} className="page-canvas" style={{ width: box.width, height: box.height }} />
      {state === "loading" ? <div className="page-wait">Page {index + 1}</div> : null}
      {state === "error" ? <div className="page-wait error">Page {index + 1} could not be drawn. {error}</div> : null}
      <div ref={layer} className="draw-layer" onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={() => setDrag(null)} />
      {p.hits.map((hit, i) => hit.rects.map((r, k) => <div key={i + ":" + k} className={"hit" + (hit.current ? " on" : "")} style={style(r)} />))}
      {sel ? sel.rects.map((r, i) => <div key={"s" + i} className="sel-rect" style={style(r)} />) : null}
      {sel && sel.rects.length ? <SelectionBar at={view(sel.rects[0])} onCopy={() => { void navigator.clipboard?.writeText(sel.text); p.onToast("Copied the selected text."); }}
        onMark={async (kind) => { if (!editable) return p.onToast("This PDF can only be viewed, not changed.", "warn"); await add(A.markup(kind, sel.rects, { ...base, color: A.DEFAULT_COLOURS[kind] })); p.onSelection(null); }} /> : null}
      <div className="link-layer">
        {links.map((l, i) => (
          <button key={i} className={"link-hit " + l.kind} style={style(l.rect)} onClick={() => clickLink(l)}
            title={l.kind === "uri" ? l.target : l.kind === "page" && l.page != null ? "Go to page " + (l.page + 1) : l.kind === "blocked" ? "Blocked: " + l.target : l.target}
            aria-label={l.kind === "uri" ? "Link to " + l.target : l.kind === "page" ? "Link to page " + ((l.page ?? 0) + 1) : "Blocked link"} />
        ))}
      </div>
      <div className="field-layer">
        {fields.map(({ f, wd, wi }) => <FieldInput key={f.name + ":" + wi + ":" + tab.version} field={f} onState={wd.onState} style={style(wd.rect)}
          disabled={!editable || f.readOnly} onFill={async (v) => { try { p.onInfo(await api.fillField(info.id, f.name, v)); } catch (e) { p.onError(e); } }} />)}
      </div>
      {drag ? <DragPreview tool={p.tool} d={drag} w={box.width} h={box.height} color={p.color} /> : null}
      {p.pendingSig ? <div className="sign-hint">Click to place “{p.pendingSig.name}”</div> : null}
    </div>
  );
}

function SelectionBar({ at, onCopy, onMark }: { at: { left: number; top: number }; onCopy(): void; onMark(k: "highlight" | "underline" | "strikeOut"): void }) {
  return (
    <div className="sel-bar glass" style={{ left: Math.max(0, at.left), top: Math.max(0, at.top - 40) }} onPointerDown={(e) => e.stopPropagation()}>
      <button className="tool" title="Copy (Ctrl+C)" aria-label="Copy" onClick={onCopy}><Icon name="copy" /></button>
      <button className="tool" title="Highlight" aria-label="Highlight selection" onClick={() => onMark("highlight")}><Icon name="highlight" /></button>
      <button className="tool" title="Underline" aria-label="Underline selection" onClick={() => onMark("underline")}><Icon name="underline" /></button>
      <button className="tool" title="Strikeout" aria-label="Strike out selection" onClick={() => onMark("strikeOut")}><Icon name="strike" /></button>
    </div>
  );
}

function DragPreview({ tool, d, w, h, color }: { tool: Tool; d: Drag; w: number; h: number; color: string }) {
  const x = Math.min(d.a[0], d.b[0]), y = Math.min(d.a[1], d.b[1]), bw = Math.abs(d.b[0] - d.a[0]), bh = Math.abs(d.b[1] - d.a[1]);
  return (
    <svg className="drag-preview" width={w} height={h} aria-hidden="true">
      {tool === "ink" ? <polyline points={d.stroke.map((q) => q.join(",")).join(" ")} fill="none" stroke={color} strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" /> : null}
      {tool === "arrow" ? <line x1={d.a[0]} y1={d.a[1]} x2={d.b[0]} y2={d.b[1]} stroke={color} strokeWidth={2} /> : null}
      {tool === "rectangle" ? <rect x={x} y={y} width={bw} height={bh} fill="none" stroke={color} strokeWidth={2} /> : null}
      {tool === "callout" ? <><line x1={d.a[0]} y1={d.a[1]} x2={d.b[0]} y2={d.b[1]} stroke={color} strokeWidth={1.5} /><rect x={d.b[0]} y={d.b[1]} width={120} height={36} fill="none" stroke={color} strokeDasharray="4 3" /></> : null}
      {tool === "select" || A.isMarkup(tool) ? <rect x={x} y={y} width={bw} height={bh} className="marquee" /> : null}
    </svg>
  );
}

/** A live form field over the drawn one. Text shows only while typing; the PDF draws the saved value. */
function FieldInput({ field, onState, style, disabled, onFill }: { field: Field; onState: string | null; style: React.CSSProperties; disabled: boolean; onFill(v: string): void }) {
  const label = field.name + (field.required ? " (required)" : "");
  if (field.kind === "button" || field.kind === "signature") return null;
  if (field.kind === "checkbox" || field.kind === "radio") {
    const on = !!onState && field.value === onState;
    return <button className={"ff ff-check" + (on ? " on" : "")} style={style} role={field.kind === "radio" ? "radio" : "checkbox"} aria-checked={on} aria-label={label} title={label} disabled={disabled}
      onClick={() => onFill(field.kind === "checkbox" ? (on ? "Off" : onState ?? "Yes") : onState ?? "Off")} />;
  }
  if (field.kind === "combo" || field.kind === "list") {
    return (
      <select className="ff ff-text" style={style} aria-label={label} title={label} disabled={disabled} defaultValue={field.value} onChange={(e) => onFill(e.target.value)}>
        {field.options.some((o) => o.value === field.value) ? null : <option value={field.value}>{field.value}</option>}
        {field.options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
      </select>
    );
  }
  const commit = (v: string) => { if (v !== field.value) onFill(v); };
  const common = { className: "ff ff-text", style, "aria-label": label, title: label, disabled, defaultValue: field.value, maxLength: field.maxLen ?? undefined };
  return field.multiline
    ? <textarea {...common} onBlur={(e) => commit(e.target.value)} />
    : <input {...common} type={field.password ? "password" : "text"} onBlur={(e) => commit(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />;
}

/** Used by the thumbnails: draw one page small. */
export function useThumb(api: Api, id: number, page: number, version: number, w: number, h: number, mode: ReadingMode, show: boolean) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [ready, setReady] = useState(false);
  const draw = useCallback(async () => {
    const dpr = typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1;
    const { w: bw, h: bh } = bitmapSize(w, h, dpr);
    const bmp = await api.renderPage(id, page, bw, bh, mode);
    const cv = ref.current;
    if (!cv) return;
    cv.width = bmp.width; cv.height = bmp.height;
    const ctx = cv.getContext("2d");
    if (ctx && typeof ImageData !== "undefined") ctx.putImageData(new ImageData(new Uint8ClampedArray(bmp.rgba), bmp.width, bmp.height), 0, 0);
    setReady(true);
  }, [api, id, page, w, h, mode]);
  useEffect(() => { if (show) draw().catch(() => undefined); }, [draw, show, version]);
  return { ref, ready };
}

