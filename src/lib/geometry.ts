// Where pages and PDF points land on screen. PDF points have y growing upward from the crop
// box's corner; the screen has y growing downward, and /Rotate turns the page clockwise.
import type { Layout, PageGeom, Pt, Rect } from "./types";

export interface Box { left: number; top: number; width: number; height: number }

/** Page size on screen at this scale (CSS pixels per point), with rotation applied. */
export function viewSize(g: PageGeom, scale: number): { width: number; height: number } {
  const turned = g.rotate % 180 === 90;
  return { width: (turned ? g.h : g.w) * scale, height: (turned ? g.w : g.h) * scale };
}

export function pdfToView(g: PageGeom, scale: number, [x, y]: Pt): Pt {
  const W = g.w * scale, H = g.h * scale;
  const u = (x - g.x0) * scale, v = (g.y0 + g.h - y) * scale;
  switch (g.rotate) {
    case 90: return [H - v, u];
    case 180: return [W - u, H - v];
    case 270: return [v, W - u];
    default: return [u, v];
  }
}

export function viewToPdf(g: PageGeom, scale: number, [vx, vy]: Pt): Pt {
  const W = g.w * scale, H = g.h * scale;
  let u: number, v: number;
  switch (g.rotate) {
    case 90: u = vy; v = H - vx; break;
    case 180: u = W - vx; v = H - vy; break;
    case 270: u = W - vy; v = vx; break;
    default: u = vx; v = vy;
  }
  return [g.x0 + u / scale, g.y0 + g.h - v / scale];
}

/** A PDF rectangle as a screen box. */
export function rectToView(g: PageGeom, scale: number, r: Rect): Box {
  const a = pdfToView(g, scale, [r[0], r[1]]), b = pdfToView(g, scale, [r[2], r[3]]);
  return { left: Math.min(a[0], b[0]), top: Math.min(a[1], b[1]), width: Math.abs(b[0] - a[0]), height: Math.abs(b[1] - a[1]) };
}

/** Two screen points as a normalised PDF rectangle. */
export function viewRectToPdf(g: PageGeom, scale: number, a: Pt, b: Pt): Rect {
  const p = viewToPdf(g, scale, a), q = viewToPdf(g, scale, b);
  return [Math.min(p[0], q[0]), Math.min(p[1], q[1]), Math.max(p[0], q[0]), Math.max(p[1], q[1])];
}

export interface Placed extends Box { index: number }
export interface PageLayout { items: Placed[]; width: number; height: number }

export const PAGE_GAP = 16;
export const PAD = 20;

/** Rows of pages: one per row, two per row (spread), or only the current page (single). */
export function rows(count: number, layout: Layout, current: number): number[][] {
  if (count <= 0) return [];
  if (layout === "single") return [[Math.min(Math.max(0, current), count - 1)]];
  const out: number[][] = [];
  const step = layout === "spread" ? 2 : 1;
  for (let i = 0; i < count; i += step) out.push(Array.from({ length: Math.min(step, count - i) }, (_, k) => i + k));
  return out;
}

/** Every visible page's box inside the scroll area, centred horizontally. */
export function layoutPages(pages: PageGeom[], scale: number, layout: Layout, current: number, containerWidth: number): PageLayout {
  const items: Placed[] = [];
  let y = PAD, maxRow = 0;
  const rws = rows(pages.length, layout, current);
  const sizes = rws.map((r) => r.map((i) => viewSize(pages[i], scale)));
  for (const s of sizes) maxRow = Math.max(maxRow, s.reduce((t, p) => t + p.width, 0) + PAGE_GAP * (s.length - 1));
  const width = Math.max(containerWidth, maxRow + PAD * 2);
  rws.forEach((r, ri) => {
    const s = sizes[ri];
    const rowW = s.reduce((t, p) => t + p.width, 0) + PAGE_GAP * (s.length - 1);
    const rowH = Math.max(...s.map((p) => p.height));
    let x = (width - rowW) / 2;
    r.forEach((index, k) => {
      items.push({ index, left: x, top: y + (rowH - s[k].height) / 2, width: s[k].width, height: s[k].height });
      x += s[k].width + PAGE_GAP;
    });
    y += rowH + PAGE_GAP;
  });
  return { items, width, height: y - PAGE_GAP + PAD };
}

/** Scale that fits the widest row across the window (and, for fit-page, the tallest page down it). */
export function fitScale(pages: PageGeom[], layout: Layout, fit: "fit-width" | "fit-page", containerW: number, containerH: number): number {
  if (!pages.length) return 1;
  let maxW = 0, maxH = 0;
  for (const r of rows(pages.length, layout === "single" ? "continuous" : layout, 0)) {
    const s = r.map((i) => viewSize(pages[i], 1));
    maxW = Math.max(maxW, s.reduce((t, p) => t + p.width, 0) + PAGE_GAP * (s.length - 1));
    maxH = Math.max(maxH, ...s.map((p) => p.height));
  }
  const sw = (containerW - PAD * 2) / maxW;
  const scale = fit === "fit-page" ? Math.min(sw, (containerH - PAD * 2) / maxH) : sw;
  return clampScale(scale);
}

export const MIN_SCALE = 0.1;
export const MAX_SCALE = 8;
export function clampScale(s: number): number {
  return Number.isFinite(s) ? Math.min(MAX_SCALE, Math.max(MIN_SCALE, s)) : 1;
}

/** Next zoom step in or out (25% ... 800%). */
const STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5, 6, 8];
export function zoomStep(scale: number, dir: 1 | -1): number {
  if (dir > 0) return STEPS.find((s) => s > scale + 0.001) ?? MAX_SCALE;
  return [...STEPS].reverse().find((s) => s < scale - 0.001) ?? 0.25;
}

/** Pages that touch the viewport (plus a margin), so only those get drawn. */
export function visible(items: Placed[], top: number, height: number, margin = 600): number[] {
  return items.filter((p) => p.top + p.height >= top - margin && p.top <= top + height + margin).map((p) => p.index);
}

/** The page the reader is looking at: the first one reaching past a third of the window. */
export function currentPage(items: Placed[], top: number, height: number): number {
  const line = top + height / 3;
  for (const p of items) if (p.top + p.height + PAGE_GAP / 2 >= line) return p.index;
  return items.length ? items[items.length - 1].index : 0;
}

/** Bitmap size for a page box at this device pixel ratio, kept inside the renderer's limits. */
export function bitmapSize(width: number, height: number, dpr: number): { w: number; h: number } {
  let w = Math.max(1, Math.round(width * dpr)), h = Math.max(1, Math.round(height * dpr));
  const maxSide = 12000, maxPx = 40_000_000;
  const k = Math.min(1, maxSide / Math.max(w, h), Math.sqrt(maxPx / (w * h)));
  if (k < 1) { w = Math.max(1, Math.floor(w * k)); h = Math.max(1, Math.floor(h * k)); }
  return { w, h };
}
