import { useEffect, useRef } from "react";
import { Icon } from "./Icon";

/** A glass dialog. Esc closes it; focus moves inside on open. */
export function Modal({ title, onClose, children, wide, className }: { title: React.ReactNode; onClose(): void; children: React.ReactNode; wide?: boolean; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = ref.current;
    const first = el?.querySelector<HTMLElement>("[autofocus], input, select, textarea, button:not(.modal-x)");
    first?.focus();
  }, []);
  return (
    <div className="backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={ref} className={"modal glass" + (wide ? " wide" : "") + (className ? " " + className : "")} role="dialog" aria-modal="true" aria-label={typeof title === "string" ? title : undefined}
        onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); onClose(); } }}>
        <div className="modal-head">
          <h2>{title}</h2>
          <button className="icon-btn ghost modal-x" aria-label="Close" title="Close" onClick={onClose}><Icon name="close" /></button>
        </div>
        <div className="modal-body">{children}</div>
      </div>
    </div>
  );
}

export function Banner({ tone, children, actions, onDismiss }: { tone: "warn" | "info"; children: React.ReactNode; actions?: React.ReactNode; onDismiss?(): void }) {
  return (
    <div className={"banner glass " + tone} role="status">
      <Icon name={tone === "warn" ? "warn" : "info"} />
      <div className="banner-text">{children}</div>
      <div className="banner-actions">{actions}{onDismiss ? <button className="icon-btn tiny ghost" aria-label="Dismiss" title="Dismiss" onClick={onDismiss}><Icon name="close" /></button> : null}</div>
    </div>
  );
}
