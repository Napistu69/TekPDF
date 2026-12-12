import type { DocInfo } from "../lib/types";
import { Icon } from "./Icon";

/** One tab per open PDF. Middle-click or the x closes a tab. */
export function Tabs({ tabs, active, onPick, onClose, onOpen }: { tabs: DocInfo[]; active: number | null; onPick(id: number): void; onClose(id: number): void; onOpen(): void }) {
  return (
    <div className="tabs" role="tablist" aria-label="Open documents">
      {tabs.map((t) => (
        <div key={t.id} role="tab" aria-selected={t.id === active} tabIndex={0} className={"tab" + (t.id === active ? " on" : "")} title={t.path ?? t.name}
          onClick={() => onPick(t.id)} onAuxClick={(e) => { if (e.button === 1) onClose(t.id); }} onKeyDown={(e) => { if (e.key === "Enter") onPick(t.id); }}>
          <Icon name="pdf" />
          <span className="ellipsis">{t.name}</span>
          {t.dirty ? <span className="tb-dirty" aria-label="Unsaved changes" title="Unsaved changes" /> : null}
          <button className="icon-btn tiny ghost tab-x" aria-label={"Close " + t.name} title="Close (Ctrl+W)" onClick={(e) => { e.stopPropagation(); onClose(t.id); }}><Icon name="close" /></button>
        </div>
      ))}
      <button className="icon-btn tiny ghost" aria-label="Open a PDF" title="Open a PDF (Ctrl+O)" onClick={onOpen}><Icon name="plus" /></button>
    </div>
  );
}
