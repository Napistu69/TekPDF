import { useEffect, useRef, useState } from "react";
import { Icon } from "./Icon";

export interface MenuItem { label: string; icon?: string; keys?: string; onClick(): void; disabled?: boolean }

/** A small drop-down of actions. Closes on pick, Esc or a click elsewhere. */
export function Menu({ label, icon, items, title }: { label?: string; icon: string; items: (MenuItem | "sep")[]; title: string }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const off = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", off);
    return () => document.removeEventListener("mousedown", off);
  }, [open]);
  return (
    <div className="menu" ref={ref} onKeyDown={(e) => { if (e.key === "Escape") setOpen(false); }}>
      <button className={"tool" + (open ? " on" : "")} aria-haspopup="menu" aria-expanded={open} title={title} aria-label={title} onClick={() => setOpen(!open)}>
        <Icon name={icon} />{label ? <span className="tool-text">{label}</span> : null}<Icon name="down" />
      </button>
      {open ? (
        <div className="menu-pop glass" role="menu">
          {items.map((it, i) => it === "sep" ? <div key={i} className="menu-sep" /> : (
            <button key={i} role="menuitem" className="menu-item" disabled={it.disabled} onClick={() => { setOpen(false); it.onClick(); }}>
              <span className="mi-icon">{it.icon ? <Icon name={it.icon} /> : null}</span>
              <span className="mi-label">{it.label}</span>
              {it.keys ? <kbd>{it.keys}</kbd> : null}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
