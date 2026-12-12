import { useEffect, useRef } from "react";
import type { Hit } from "../lib/types";
import { Icon } from "./Icon";

export interface SearchState { query: string; matchCase: boolean; wholeWord: boolean; hits: Hit[]; index: number; busy: boolean; done: boolean }

/** Ctrl+F: find words in the PDF. Enter goes to the next match, Shift+Enter to the previous. */
export function SearchBar({ s, onChange, onRun, onStep, onClose }: { s: SearchState; onChange(p: Partial<SearchState>): void; onRun(): void; onStep(d: 1 | -1): void; onClose(): void }) {
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => { input.current?.focus(); input.current?.select(); }, []);
  const count = s.busy ? "Searching…" : !s.done ? "" : s.hits.length ? (s.index + 1) + " of " + s.hits.length : "No matches";
  return (
    <div className="findbar glass" role="search">
      <Icon name="search" />
      <input ref={input} type="text" placeholder="Find in this PDF" aria-label="Find in this PDF" value={s.query}
        onChange={(e) => onChange({ query: e.target.value, done: false })}
        onKeyDown={(e) => {
          if (e.key === "Enter") { e.preventDefault(); if (!s.done) onRun(); else onStep(e.shiftKey ? -1 : 1); }
          if (e.key === "Escape") { e.preventDefault(); onClose(); }
        }} />
      <label className="check small"><input type="checkbox" checked={s.matchCase} onChange={(e) => onChange({ matchCase: e.target.checked, done: false })} />Match case</label>
      <label className="check small"><input type="checkbox" checked={s.wholeWord} onChange={(e) => onChange({ wholeWord: e.target.checked, done: false })} />Whole words</label>
      <span className="find-count" aria-live="polite">{count}</span>
      <button className="icon-btn tiny" aria-label="Previous match" title="Previous (Shift+Enter)" disabled={!s.hits.length} onClick={() => onStep(-1)}><Icon name="up" /></button>
      <button className="icon-btn tiny" aria-label="Next match" title="Next (Enter)" disabled={!s.hits.length} onClick={() => onStep(1)}><Icon name="down" /></button>
      {s.hits[s.index] ? <span className="find-ctx ellipsis muted small" title={s.hits[s.index].context}>p. {s.hits[s.index].page + 1}: {s.hits[s.index].context}</span> : <span className="find-ctx" />}
      <button className="icon-btn tiny ghost" aria-label="Close find" title="Close (Esc)" onClick={onClose}><Icon name="close" /></button>
    </div>
  );
}
