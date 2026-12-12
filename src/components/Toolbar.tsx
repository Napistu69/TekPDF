import type { Layout, ReadingMode } from "../lib/types";
import { TOOLS, type Tool } from "../lib/annot";
import type { Zoom } from "./Viewer";
import { Icon } from "./Icon";
import { Menu } from "./Menu";

export interface ToolbarProps {
  hasDoc: boolean; editable: boolean; canUndo: boolean; canRedo: boolean; dirty: boolean;
  scale: number; zoom: Zoom; layout: Layout; mode: ReadingMode; tool: Tool; color: string; sidebar: boolean;
  onOpen(): void; onSave(): void; onSaveAs(): void; onFlatten(): void; onUndo(): void; onRedo(): void;
  onZoomIn(): void; onZoomOut(): void; onZoom(z: Zoom): void; onLayout(l: Layout): void; onMode(m: ReadingMode): void;
  onTool(t: Tool): void; onColor(c: string): void; onSign(): void; onMerge(): void; onSplit(): void; onRotate(): void; onDelete(): void;
  onSearch(): void; onSidebar(): void; onPalette(): void;
}

const B = ({ icon, label, keys, onClick, disabled, on, text }: { icon: string; label: string; keys?: string; onClick(): void; disabled?: boolean; on?: boolean; text?: string }) => (
  <button className={"tool" + (on ? " on" : "")} title={label + (keys ? " (" + keys + ")" : "")} aria-label={label} aria-pressed={on} disabled={disabled} onClick={onClick}>
    <Icon name={icon} />{text ? <span className="tool-text">{text}</span> : null}
  </button>
);

/** Everything TekPDF does, in groups. Hover any button for its name and shortcut. */
export function Toolbar(p: ToolbarProps) {
  const d = !p.hasDoc, ed = p.hasDoc && p.editable;
  return (
    <div className="toolbar glass" role="toolbar" aria-label="TekPDF tools">
      <B icon="sidebar" label="Sidebar" keys="F4" onClick={p.onSidebar} on={p.sidebar && p.hasDoc} disabled={d} />
      <span className="tsep" />
      <B icon="open" label="Open" keys="Ctrl+O" onClick={p.onOpen} />
      <B icon="save" label="Save" keys="Ctrl+S" onClick={p.onSave} disabled={d || !p.editable} />
      <Menu icon="more" title="More file actions" items={[
        { label: "Save As…", icon: "save", keys: "Ctrl+Shift+S", onClick: p.onSaveAs, disabled: d },
        { label: "Save flattened copy…", icon: "flatten", onClick: p.onFlatten, disabled: !ed },
        "sep",
        { label: "Merge PDFs…", icon: "merge", onClick: p.onMerge },
        { label: "Split or extract pages…", icon: "split", onClick: p.onSplit, disabled: d },
      ]} />
      <span className="tsep" />
      <B icon="undo" label="Undo" keys="Ctrl+Z" onClick={p.onUndo} disabled={!p.canUndo} />
      <B icon="redo" label="Redo" keys="Ctrl+Y" onClick={p.onRedo} disabled={!p.canRedo} />
      <span className="tsep" />
      <B icon="zoomout" label="Zoom out" keys="Ctrl+-" onClick={p.onZoomOut} disabled={d} />
      <span className="zoom-pct" aria-label="Zoom level">{p.hasDoc ? Math.round(p.scale * 100) + "%" : "—"}</span>
      <B icon="zoomin" label="Zoom in" keys="Ctrl+=" onClick={p.onZoomIn} disabled={d} />
      <B icon="fitwidth" label="Fit width" keys="Ctrl+0" onClick={() => p.onZoom("fit-width")} on={p.zoom === "fit-width"} disabled={d} />
      <B icon="fitpage" label="Fit page" keys="Ctrl+9" onClick={() => p.onZoom("fit-page")} on={p.zoom === "fit-page"} disabled={d} />
      <span className="tsep" />
      <div className="seg" role="group" aria-label="Page layout">
        {(["single", "spread", "continuous"] as Layout[]).map((l) => (
          <button key={l} className={p.layout === l ? "on" : ""} aria-pressed={p.layout === l} title={l === "single" ? "One page at a time" : l === "spread" ? "Two pages side by side" : "Continuous scroll"} onClick={() => p.onLayout(l)} disabled={d}>
            <Icon name={l} />
          </button>
        ))}
      </div>
      <div className="seg" role="group" aria-label="Reading mode">
        {(["normal", "dark", "sepia"] as ReadingMode[]).map((m) => (
          <button key={m} className={p.mode === m ? "on" : ""} aria-pressed={p.mode === m} title={m === "normal" ? "Normal pages" : m === "dark" ? "Dark pages (easy on the eyes)" : "Sepia pages (warm paper)"} onClick={() => p.onMode(m)}>
            <Icon name={m === "normal" ? "sun" : m === "dark" ? "moon" : "sepia"} />
          </button>
        ))}
      </div>
      <span className="tsep" />
      {TOOLS.map((t) => <B key={t.id} icon={t.icon} label={t.label} keys={t.key} onClick={() => p.onTool(t.id)} on={p.tool === t.id} disabled={t.id === "select" ? d : !ed} />)}
      <label className="tool color-tool" title="Markup colour">
        <span className="color-dot" style={{ background: p.color }} />
        <input type="color" aria-label="Markup colour" value={p.color} onChange={(e) => p.onColor(e.target.value)} disabled={!ed} />
      </label>
      <B icon="sign" label="Sign" text="Sign" onClick={p.onSign} on={p.tool === "sign"} disabled={!ed} />
      <span className="tsep" />
      <B icon="merge" label="Merge PDFs" onClick={p.onMerge} />
      <B icon="split" label="Split or extract pages" onClick={p.onSplit} disabled={d} />
      <B icon="rotate" label="Rotate page clockwise" keys="Ctrl+R" onClick={p.onRotate} disabled={!ed} />
      <B icon="trash" label="Delete page" onClick={p.onDelete} disabled={!ed} />
      <span className="tb-flex" />
      <B icon="search" label="Find" keys="Ctrl+F" onClick={p.onSearch} disabled={d} />
      <B icon="palette" label="Command palette" keys="Ctrl+K" onClick={p.onPalette} />
    </div>
  );
}
