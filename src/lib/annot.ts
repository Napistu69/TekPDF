// Turning a mouse gesture on a page into a NewAnnot the Rust side writes into the PDF.
import type { NewAnnot, PageGeom, Pt, Rect } from "./types";
import { viewRectToPdf, viewToPdf } from "./geometry";

export type Tool = "select" | "highlight" | "underline" | "strikeOut" | "note" | "ink" | "rectangle" | "arrow" | "callout" | "sign";

export const TOOLS: { id: Tool; label: string; icon: string; key?: string }[] = [
  { id: "select", label: "Select text", icon: "cursor", key: "V" },
  { id: "highlight", label: "Highlight", icon: "highlight", key: "H" },
  { id: "underline", label: "Underline", icon: "underline", key: "U" },
  { id: "strikeOut", label: "Strikeout", icon: "strike", key: "S" },
  { id: "note", label: "Sticky note", icon: "note", key: "N" },
  { id: "ink", label: "Freehand ink", icon: "pen", key: "P" },
  { id: "rectangle", label: "Rectangle", icon: "rect", key: "R" },
  { id: "arrow", label: "Arrow", icon: "arrow", key: "A" },
  { id: "callout", label: "Text callout", icon: "callout", key: "T" },
];

export const DEFAULT_COLOURS: Record<Tool, string> = {
  select: "#ffd400", highlight: "#ffd400", underline: "#1f6feb", strikeOut: "#e5573b", note: "#ffd400",
  ink: "#e5573b", rectangle: "#e5573b", arrow: "#e5573b", callout: "#e5573b", sign: "#000000",
};

export const isMarkup = (t: Tool): t is "highlight" | "underline" | "strikeOut" => t === "highlight" || t === "underline" || t === "strikeOut";
/** Tools that need a press-and-drag on the page. */
export const isDrag = (t: Tool) => t === "rectangle" || t === "arrow" || t === "callout" || t === "ink" || isMarkup(t) || t === "select";

interface Base { page: number; color: string; author: string }
const base = (b: Base, contents = "") => ({ page: b.page, color: b.color, opacity: 1, author: b.author, contents });

export function markup(kind: "highlight" | "underline" | "strikeOut", rects: Rect[], b: Base): NewAnnot | null {
  const good = rects.filter((r) => r[2] > r[0] && r[3] > r[1]);
  return good.length ? { ...base(b), shape: { kind, rects: good } } : null;
}

export function note(g: PageGeom, scale: number, at: Pt, text: string, b: Base): NewAnnot {
  return { ...base(b, text), shape: { kind: "note", at: viewToPdf(g, scale, at) } };
}

/** Ink keeps strokes with at least two points, thinned so a long scribble stays small. */
export function ink(g: PageGeom, scale: number, strokes: Pt[][], b: Base, width = 2): NewAnnot | null {
  const out = strokes.filter((s) => s.length >= 2).map((s) => thin(s, 1.5).map((p) => viewToPdf(g, scale, p)));
  return out.length ? { ...base(b), shape: { kind: "ink", strokes: out, width } } : null;
}

export function thin(points: Pt[], minDist: number): Pt[] {
  const out: Pt[] = [];
  for (const p of points) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(p[0] - last[0], p[1] - last[1]) >= minDist) out.push(p);
  }
  const end = points[points.length - 1];
  if (end && out[out.length - 1] !== end) out.push(end);
  return out;
}

const tiny = (a: Pt, c: Pt) => Math.abs(a[0] - c[0]) < 4 && Math.abs(a[1] - c[1]) < 4;

export function rectangle(g: PageGeom, scale: number, a: Pt, c: Pt, b: Base): NewAnnot | null {
  if (tiny(a, c)) return null;
  return { ...base(b), shape: { kind: "rectangle", rect: viewRectToPdf(g, scale, a, c), width: 2 } };
}

export function arrow(g: PageGeom, scale: number, a: Pt, c: Pt, b: Base): NewAnnot | null {
  if (tiny(a, c)) return null;
  return { ...base(b), shape: { kind: "line", from: viewToPdf(g, scale, a), to: viewToPdf(g, scale, c), width: 2, arrow: true } };
}

/** A callout: press where the line should point, release where the text box goes. A click alone places just the box. */
export function callout(g: PageGeom, scale: number, a: Pt, c: Pt, text: string, b: Base, fontSize = 12): NewAnnot {
  const boxW = 200 * scale, boxH = 60 * scale;
  const pointed = !tiny(a, c);
  const corner: Pt = pointed ? c : a;
  return { ...base(b, text), shape: { kind: "callout", rect: viewRectToPdf(g, scale, corner, [corner[0] + boxW, corner[1] + boxH]), point: pointed ? viewToPdf(g, scale, a) : null, fontSize } };
}

/** A signature image centred on the click, 160 points wide (or narrower to fit the page). */
export function signature(g: PageGeom, scale: number, at: Pt, aspect: number, pngB64: string, b: Base): NewAnnot {
  const wPt = Math.min(160, g.w * 0.8);
  const hPt = wPt / Math.max(0.1, aspect);
  const w = wPt * scale, h = hPt * scale;
  return { ...base(b), shape: { kind: "signature", rect: viewRectToPdf(g, scale, [at[0] - w / 2, at[1] - h / 2], [at[0] + w / 2, at[1] + h / 2]), pngB64 } };
}

/** Plain names for annotation types in the Comments list. */
export function subtypeLabel(s: string): string {
  return ({ Highlight: "Highlight", Underline: "Underline", StrikeOut: "Strikeout", Squiggly: "Squiggly", Text: "Note", Ink: "Ink", Square: "Rectangle", Circle: "Circle", Line: "Arrow", FreeText: "Callout", Stamp: "Signature", Polygon: "Polygon", PolyLine: "Line", Caret: "Caret", FileAttachment: "Attachment" } as Record<string, string>)[s] ?? s;
}

/** Annotations worth listing as comments (not links, form widgets or pop-ups). */
export const isComment = (subtype: string) => !["Link", "Widget", "Popup"].includes(subtype);
