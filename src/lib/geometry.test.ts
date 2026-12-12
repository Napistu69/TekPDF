import { describe, expect, it } from "vitest";
import { bitmapSize, clampScale, currentPage, fitScale, layoutPages, pdfToView, rectToView, rows, viewRectToPdf, viewSize, viewToPdf, visible, zoomStep, PAD } from "./geometry";
import type { PageGeom, Pt } from "./types";

const letter = (rotate = 0, x0 = 0, y0 = 0): PageGeom => ({ index: 0, x0, y0, w: 612, h: 792, rotate });
const near = (a: Pt, b: Pt) => { expect(a[0]).toBeCloseTo(b[0], 6); expect(a[1]).toBeCloseTo(b[1], 6); };

describe("page geometry", () => {
  it("puts the PDF origin at the bottom-left of an unrotated page", () => {
    near(pdfToView(letter(), 1, [0, 0]), [0, 792]);
    near(pdfToView(letter(), 2, [612, 792]), [1224, 0]);
    near(pdfToView(letter(0, 10, 20), 1, [10, 20]), [0, 792]);
  });
  it("turns pages clockwise for /Rotate and swaps their size", () => {
    expect(viewSize(letter(90), 1)).toEqual({ width: 792, height: 612 });
    // The PDF's top-left corner moves to the top-right after a quarter turn clockwise.
    near(pdfToView(letter(90), 1, [0, 792]), [792, 0]);
    near(pdfToView(letter(180), 1, [0, 792]), [612, 792]);
    near(pdfToView(letter(270), 1, [0, 792]), [0, 612]);
  });
  it("maps screen points back to the same PDF points at any rotation and scale", () => {
    for (const r of [0, 90, 180, 270]) for (const s of [0.5, 1, 1.75]) for (const p of [[0, 0], [100, 700], [612, 792], [300.5, 12.25]] as Pt[]) {
      near(viewToPdf(letter(r, 5, 7), s, pdfToView(letter(r, 5, 7), s, [p[0] + 5, p[1] + 7])), [p[0] + 5, p[1] + 7]);
    }
  });
  it("turns rectangles into screen boxes and back", () => {
    const g = letter(90);
    const box = rectToView(g, 1, [100, 100, 200, 150]);
    expect(box.width).toBeCloseTo(50); expect(box.height).toBeCloseTo(100);
    const r = viewRectToPdf(g, 1, [box.left, box.top], [box.left + box.width, box.top + box.height]);
    r.forEach((v, i) => expect(v).toBeCloseTo([100, 100, 200, 150][i]));
  });
});

describe("layout", () => {
  const pages = [0, 1, 2, 3, 4].map((i) => ({ ...letter(), index: i }));
  it("groups pages into rows for each view", () => {
    expect(rows(5, "continuous", 0)).toEqual([[0], [1], [2], [3], [4]]);
    expect(rows(5, "spread", 0)).toEqual([[0, 1], [2, 3], [4]]);
    expect(rows(5, "single", 3)).toEqual([[3]]);
    expect(rows(0, "continuous", 0)).toEqual([]);
  });
  it("stacks pages centred, and finds the visible and current page", () => {
    const l = layoutPages(pages, 1, "continuous", 0, 1000);
    expect(l.items).toHaveLength(5);
    expect(l.items[0].left).toBe((1000 - 612) / 2);
    expect(l.items[1].top).toBeGreaterThan(l.items[0].top + 792);
    expect(visible(l.items, 0, 900, 0)).toEqual([0, 1]);
    expect(visible(l.items, 0, 700, 0)).toEqual([0]);
    expect(currentPage(l.items, l.items[2].top, 800)).toBe(2);
    const s = layoutPages(pages, 1, "spread", 0, 1000);
    expect(s.items[1].left).toBeGreaterThan(s.items[0].left + 612);
    expect(s.width).toBeGreaterThan(1224);
  });
  it("fits width and page", () => {
    expect(fitScale(pages, "continuous", "fit-width", 612 + PAD * 2, 400)).toBeCloseTo(1);
    expect(fitScale(pages, "continuous", "fit-page", 2000, 792 + PAD * 2)).toBeCloseTo(1);
    expect(fitScale(pages, "spread", "fit-width", 2000, 1000)).toBeLessThan(fitScale(pages, "continuous", "fit-width", 2000, 1000));
  });
  it("zooms in steps and stays inside the limits", () => {
    expect(zoomStep(1, 1)).toBe(1.1);
    expect(zoomStep(1, -1)).toBe(0.9);
    expect(clampScale(100)).toBe(8);
    expect(clampScale(NaN)).toBe(1);
  });
  it("draws crisp on 4K (150% scaling) without asking for absurd bitmaps", () => {
    expect(bitmapSize(612, 792, 1.5)).toEqual({ w: 918, h: 1188 });
    const huge = bitmapSize(20000, 20000, 2);
    expect(Math.max(huge.w, huge.h)).toBeLessThanOrEqual(12000);
    expect(huge.w * huge.h).toBeLessThanOrEqual(40_000_000);
  });
});
