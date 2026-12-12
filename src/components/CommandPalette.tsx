import { useMemo, useState } from "react";
import { filterCommands, type Command } from "../lib/palette";

/** Ctrl+K: type a few letters of any action and press Enter. */
export function CommandPalette({ commands, onClose }: { commands: Command[]; onClose(): void }) {
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const list = useMemo(() => filterCommands(commands, q), [commands, q]);
  const run = (c: Command | undefined) => { if (!c) return; onClose(); setTimeout(() => c.run(), 0); };
  return (
    <div className="backdrop palette-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="palette glass" role="dialog" aria-modal="true" aria-label="Command palette">
        <input autoFocus type="text" placeholder="Type a command…" aria-label="Command" value={q}
          onChange={(e) => { setQ(e.target.value); setSel(0); }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(list.length - 1, s + 1)); }
            else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(0, s - 1)); }
            else if (e.key === "Enter") { e.preventDefault(); run(list[sel]); }
            else if (e.key === "Escape") { e.preventDefault(); onClose(); }
          }} />
        <ul className="palette-list" role="listbox">
          {list.length ? list.slice(0, 40).map((c, i) => (
            <li key={c.id} role="option" aria-selected={i === sel} className={"palette-item" + (i === sel ? " on" : "")} onMouseEnter={() => setSel(i)} onClick={() => run(c)}>
              <span className="muted small pal-group">{c.group}</span>
              <span className="pal-label">{c.label}</span>
              {c.keys ? <kbd>{c.keys}</kbd> : null}
            </li>
          )) : <li className="hint pad">No command matches “{q}”.</li>}
        </ul>
      </div>
    </div>
  );
}
