import { useEffect, useRef, useState } from "react";
import type { Api } from "../lib/api";
import type { AnnotInfo, DocInfo, ReadingMode } from "../lib/types";
import { viewSize } from "../lib/geometry";
import { moveItem, isIdentity } from "../lib/pages";
import { isComment, subtypeLabel } from "../lib/annot";
import { useThumb } from "./Viewer";
import { Icon } from "./Icon";

export type SidePanel = "thumbs" | "outline" | "comments";

export interface SidebarProps {
  api: Api; info: DocInfo; version: number; mode: ReadingMode; panel: SidePanel; page: number; selected: number[];
  onPanel(p: SidePanel): void; onClose(): void; onJump(page: number): void; onSelect(pages: number[]): void;
  onReorder(order: number[]): void; onRotate(pages: number[]): void; onDelete(pages: number[]): void;
  onDeleteAnnot(a: AnnotInfo): void; onEditAnnot(a: AnnotInfo): void;
}

/** The left panel: page thumbnails, the PDF's bookmarks, and the comments list. */
export function Sidebar(p: SidebarProps) {
  const comments = p.info.annotations.filter((a) => isComment(a.subtype));
  return (
    <aside className="sidebar glass" aria-label="Sidebar">
      <div className="side-tabs" role="tablist">
        <button role="tab" aria-selected={p.panel === "thumbs"} className={"side-tab" + (p.panel === "thumbs" ? " on" : "")} onClick={() => p.onPanel("thumbs")} title="Pages"><Icon name="thumbs" /><span>Pages</span></button>
        <button role="tab" aria-selected={p.panel === "outline"} className={"side-tab" + (p.panel === "outline" ? " on" : "")} onClick={() => p.onPanel("outline")} title="Bookmarks"><Icon name="bookmark" /><span>Bookmarks</span></button>
        <button role="tab" aria-selected={p.panel === "comments"} className={"side-tab" + (p.panel === "comments" ? " on" : "")} onClick={() => p.onPanel("comments")} title="Comments">
          <Icon name="comments" /><span>Comments</span>{comments.length ? <span className="badge">{comments.length}</span> : null}
        </button>
        <button className="icon-btn tiny ghost side-x" aria-label="Hide sidebar" title="Hide sidebar (F4)" onClick={p.onClose}><Icon name="close" /></button>
      </div>
      {p.panel === "thumbs" ? <Thumbnails {...p} /> : p.panel === "outline" ? <Outline {...p} /> : <Comments {...p} comments={comments} />}
    </aside>
  );
}

function Thumbnails(p: SidebarProps) {
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const editable = !p.info.readOnly;
  const pick = (i: number, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) p.onSelect(p.selected.includes(i) ? p.selected.filter((x) => x !== i) : [...p.selected, i]);
    else if (e.shiftKey && p.selected.length) {
      const a = p.selected[p.selected.length - 1];
      const [lo, hi] = a < i ? [a, i] : [i, a];
      p.onSelect(Array.from({ length: hi - lo + 1 }, (_, k) => lo + k));
    } else { p.onSelect([i]); p.onJump(i); }
  };
  return (
    <div className="thumbs" role="listbox" aria-label="Pages" aria-multiselectable="true">
      {p.info.pages.map((g, i) => (
        <div key={i} role="option" aria-selected={p.selected.includes(i)} className={"thumb" + (i === p.page ? " current" : "") + (p.selected.includes(i) ? " picked" : "") + (over === i && dragFrom !== null ? " drop" : "")}
          draggable={editable} onClick={(e) => pick(i, e)}
          onDragStart={(e) => { setDragFrom(i); e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", String(i)); }}
          onDragOver={(e) => { if (dragFrom !== null) { e.preventDefault(); setOver(i); } }}
          onDragLeave={() => setOver((o) => (o === i ? null : o))}
          onDrop={(e) => { e.preventDefault(); const from = dragFrom; setDragFrom(null); setOver(null); if (from === null) return; const order = moveItem(p.info.pages.length, from, i); if (!isIdentity(order)) p.onReorder(order); }}
          onDragEnd={() => { setDragFrom(null); setOver(null); }}>
          <Thumb api={p.api} id={p.info.id} index={i} version={p.version} mode={p.mode} w={viewSize(g, 1).width} h={viewSize(g, 1).height} />
          <div className="thumb-foot">
            <span className="thumb-num">{i + 1}</span>
            {editable ? (
              <span className="thumb-acts">
                <button className="icon-btn tiny ghost" title="Rotate clockwise" aria-label={"Rotate page " + (i + 1)} onClick={(e) => { e.stopPropagation(); p.onRotate(p.selected.includes(i) ? p.selected : [i]); }}><Icon name="rotate" /></button>
                <button className="icon-btn tiny ghost danger" title="Delete page" aria-label={"Delete page " + (i + 1)} onClick={(e) => { e.stopPropagation(); p.onDelete(p.selected.includes(i) ? p.selected : [i]); }}><Icon name="trash" /></button>
              </span>
            ) : null}
          </div>
        </div>
      ))}
      {editable ? <p className="hint pad">Drag pages to reorder. Ctrl-click or Shift-click to pick several.</p> : null}
    </div>
  );
}

const THUMB_W = 132;
function Thumb({ api, id, index, version, mode, w, h }: { api: Api; id: number; index: number; version: number; mode: ReadingMode; w: number; h: number }) {
  const tw = THUMB_W, th = Math.round((THUMB_W * h) / w);
  const holder = useRef<HTMLDivElement>(null);
  const [show, setShow] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    if (show || !holder.current) return;
    const io = new IntersectionObserver((es) => { if (es.some((e) => e.isIntersecting)) { setShow(true); io.disconnect(); } }, { rootMargin: "400px" });
    io.observe(holder.current);
    return () => io.disconnect();
  }, [show]);
  const { ref, ready } = useThumb(api, id, index, version, tw, th, mode, show);
  return (
    <div ref={holder} className="thumb-img" style={{ width: tw, height: th }}>
      <canvas ref={ref} style={{ width: tw, height: th, opacity: ready ? 1 : 0 }} aria-label={"Page " + (index + 1) + " preview"} />
    </div>
  );
}

function Outline(p: SidebarProps) {
  if (!p.info.outline.length) return <p className="hint pad">This PDF has no bookmarks.</p>;
  return (
    <ul className="outline-list">
      {p.info.outline.map((o, i) => (
        <li key={i}>
          <button className={"ol-item lvl-" + Math.min(o.level, 3)} style={{ paddingLeft: 0.6 + o.level * 0.9 + "rem" }} disabled={o.page == null}
            onClick={() => o.page != null && p.onJump(o.page)} title={o.page != null ? "Page " + (o.page + 1) : "No page"}>
            <span className="ellipsis">{o.title || "(untitled)"}</span>
            {o.page != null ? <span className="ol-page">{o.page + 1}</span> : null}
          </button>
        </li>
      ))}
    </ul>
  );
}

function Comments(p: SidebarProps & { comments: AnnotInfo[] }) {
  if (!p.comments.length) return <p className="hint pad">No comments or markups yet. Pick a tool on the toolbar and mark up a page.</p>;
  const editable = !p.info.readOnly;
  return (
    <ul className="comment-list">
      {p.comments.map((a) => (
        <li key={a.page + ":" + a.index + ":" + a.id} className="comment">
          <button className="comment-main" onClick={() => p.onJump(a.page)} title={"Go to page " + (a.page + 1)}>
            <span className="comment-head">
              <span className="swatch" style={{ background: a.color ?? "transparent" }} />
              <b>{subtypeLabel(a.subtype)}</b>
              <span className="muted small">p. {a.page + 1}{a.author ? " · " + a.author : ""}</span>
            </span>
            {a.contents ? <span className="comment-text">{a.contents}</span> : null}
          </button>
          {editable ? (
            <span className="comment-acts">
              <button className="icon-btn tiny ghost" title="Edit text" aria-label="Edit comment text" onClick={() => p.onEditAnnot(a)}><Icon name="note" /></button>
              <button className="icon-btn tiny ghost danger" title="Delete" aria-label="Delete comment" onClick={() => p.onDeleteAnnot(a)}><Icon name="trash" /></button>
            </span>
          ) : null}
        </li>
      ))}
    </ul>
  );
}
