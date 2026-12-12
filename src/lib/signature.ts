// Helpers for the signature library.
export type Stroke = [number, number][];

/** Handwriting-style fonts that ship with Windows, with fallbacks for other systems. */
export const SIG_FONTS = [
  { label: "Script", css: '"Segoe Script", "Brush Script MT", cursive' },
  { label: "Handwriting", css: '"Lucida Handwriting", "Segoe Print", cursive' },
  { label: "Ink", css: '"Ink Free", "Segoe Print", cursive' },
  { label: "Brush", css: '"Brush Script MT", "Segoe Script", cursive' },
  { label: "Plain", css: '"Segoe UI", system-ui, sans-serif' },
];

/** The box around all strokes, with padding; null when there is nothing drawn. */
export function strokesBounds(strokes: Stroke[], pad = 0): { x: number; y: number; w: number; h: number } | null {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const s of strokes) for (const [x, y] of s) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); }
  if (!Number.isFinite(x0)) return null;
  return { x: x0 - pad, y: y0 - pad, w: Math.max(1, x1 - x0) + pad * 2, h: Math.max(1, y1 - y0) + pad * 2 };
}

/** PNG files start with these eight bytes. */
export function isPng(b: Uint8Array): boolean {
  const sig = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
  return b.length > 8 && sig.every((v, i) => b[i] === v);
}
