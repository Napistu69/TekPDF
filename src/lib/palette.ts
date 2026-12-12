// The quick command palette: every action by name, found by typing a few letters.
export interface Command { id: string; label: string; group: string; keys?: string; run(): void; enabled?: boolean }

/** Score how well `query` matches `text` (letters in order; word starts and runs count more). 0 = no match. */
export function score(query: string, text: string): number {
  const q = query.trim().toLowerCase();
  if (!q) return 1;
  const t = text.toLowerCase();
  if (t.includes(q)) return 1000 - t.indexOf(q) + (t.startsWith(q) ? 500 : 0);
  let ti = 0, s = 0, run = 0;
  for (const ch of q) {
    if (ch === " ") continue;
    const at = t.indexOf(ch, ti);
    if (at < 0) return 0;
    run = at === ti ? run + 1 : 0;
    s += 10 + run * 5 + (at === 0 || t[at - 1] === " " ? 15 : 0);
    ti = at + 1;
  }
  return s;
}

export function filterCommands(cmds: Command[], query: string): Command[] {
  return cmds
    .filter((c) => c.enabled !== false)
    .map((c) => ({ c, s: Math.max(score(query, c.label), score(query, c.group + " " + c.label) - 5) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => b.s - a.s)
    .map((x) => x.c);
}
