// Page lists the way people type them ("1-3, 5, 9-"), mirroring pages::parse_groups in Rust so
// the dialogs can explain a mistake before anything is written.

/** Groups of zero-based page indices, one per comma-separated part. Throws a plain message. */
export function parseGroups(spec: string, count: number): number[][] {
  const groups: number[][] = [];
  for (const part of spec.split(/[,;]/).map((p) => p.trim()).filter(Boolean)) {
    const bad = () => new Error('"' + part + '" is not a page range. Use numbers like 1-3, 5, 9-.');
    const num = (s: string) => {
      const t = s.trim().toLowerCase();
      if (t === "end" || t === "last") return count;
      if (!/^\d+$/.test(t)) throw bad();
      return parseInt(t, 10);
    };
    const dash = part.indexOf("-");
    const [a, b] = dash >= 0
      ? [part.slice(0, dash).trim() ? num(part.slice(0, dash)) : 1, part.slice(dash + 1).trim() ? num(part.slice(dash + 1)) : count]
      : [num(part), num(part)];
    if (a < 1 || b < 1 || a > count || b > count) throw new Error('"' + part + '" is outside pages 1 to ' + count + ".");
    const g: number[] = [];
    if (a <= b) for (let i = a; i <= b; i++) g.push(i - 1);
    else for (let i = a; i >= b; i--) g.push(i - 1);
    groups.push(g);
  }
  if (!groups.length) throw new Error("Type at least one page number, for example 1-3, 5.");
  return groups;
}

/** One flat list, each page once, in the order typed. */
export function parsePageList(spec: string, count: number): number[] {
  const seen = new Set<number>();
  const out: number[] = [];
  for (const g of parseGroups(spec, count)) for (const i of g) if (!seen.has(i)) { seen.add(i); out.push(i); }
  return out;
}

export function everyN(count: number, n: number): number[][] {
  if (!(n >= 1)) throw new Error("Pages per file must be at least 1.");
  const out: number[][] = [];
  for (let i = 0; i < count; i += n) out.push(Array.from({ length: Math.min(n, count - i) }, (_, k) => i + k));
  return out;
}

/** The new page order after dragging page `from` to slot `to` (both zero-based, in the current order). */
export function moveItem(count: number, from: number, to: number): number[] {
  const order = Array.from({ length: count }, (_, i) => i);
  if (from < 0 || from >= count) return order;
  const [m] = order.splice(from, 1);
  order.splice(Math.min(Math.max(0, to), count - 1), 0, m);
  return order;
}

export function isIdentity(order: number[]): boolean {
  return order.every((v, i) => v === i);
}

/** "1-3, 5" for a set of zero-based pages (for messages). */
export function describePages(list: number[]): string {
  const s = [...new Set(list)].sort((a, b) => a - b);
  const parts: string[] = [];
  for (let i = 0; i < s.length; i++) {
    let j = i;
    while (j + 1 < s.length && s[j + 1] === s[j] + 1) j++;
    parts.push(i === j ? String(s[i] + 1) : s[i] + 1 + "-" + (s[j] + 1));
    i = j;
  }
  return parts.join(", ");
}

export function formatBytes(n: number): string {
  if (n < 1024) return n + " B";
  if (n < 1024 * 1024) return (n / 1024).toFixed(n < 10240 ? 1 : 0) + " KB";
  return (n / (1024 * 1024)).toFixed(1) + " MB";
}
