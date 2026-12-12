import { describe, expect, it } from "vitest";
import * as A from "./annot";
import type { PageGeom } from "./types";

const g: PageGeom = { index: 0, x0: 0, y0: 0, w: 612, h: 792, rotate: 0 };
const b = { page: 0, color: "#ff0000", author: "Weaver" };

describe("annotation gestures", () => {
  it("offers every tool in the plan, each with a shortcut", () => {
    expect(A.TOOLS.map((t) => t.id)).toEqual(["select", "highlight", "underline", "strikeOut", "note", "ink", "rectangle", "arrow", "callout"]);
    expect(new Set(A.TOOLS.map((t) => t.key)).size).toBe(A.TOOLS.length);
  });
  it("makes markups from text boxes and skips empty ones", () => {
    expect(A.markup("highlight", [[1, 1, 1, 5]], b)).toBeNull();
    const m = A.markup("strikeOut", [[10, 10, 50, 20]], b)!;
    expect(m.shape).toEqual({ kind: "strikeOut", rects: [[10, 10, 50, 20]] });
    expect(m).toMatchObject({ page: 0, color: "#ff0000", author: "Weaver", opacity: 1 });
  });
  it("places notes, rectangles, arrows and callouts in PDF points", () => {
    expect(A.note(g, 2, [20, 40], "hi", b)).toMatchObject({ contents: "hi", shape: { kind: "note", at: [10, 772] } });
    expect(A.rectangle(g, 1, [10, 10], [11, 11], b)).toBeNull();
    expect(A.rectangle(g, 1, [10, 10], [110, 60], b)!.shape).toEqual({ kind: "rectangle", rect: [10, 732, 110, 782], width: 2 });
    expect(A.arrow(g, 1, [0, 0], [100, 100], b)!.shape).toMatchObject({ kind: "line", from: [0, 792], to: [100, 692], arrow: true });
    const c = A.callout(g, 1, [100, 100], [300, 300], "look", b);
    expect(c.shape).toMatchObject({ kind: "callout", point: [100, 692], fontSize: 12 });
    expect(A.callout(g, 1, [100, 100], [101, 100], "x", b).shape).toMatchObject({ point: null });
  });
  it("keeps ink small and drops single dots", () => {
    expect(A.ink(g, 1, [[[1, 1]]], b)).toBeNull();
    const pts: [number, number][] = Array.from({ length: 100 }, (_, i) => [i * 0.2, 0]);
    const ink = A.ink(g, 1, [pts], b)!;
    const s = ink.shape.kind === "ink" ? ink.shape.strokes[0] : [];
    expect(s.length).toBeLessThan(20);
    expect(s[s.length - 1][0]).toBeCloseTo(19.8);
  });
  it("centres a signature on the click at a sensible size", () => {
    const s = A.signature(g, 1, [306, 396], 3, "AAA", b);
    expect(s.shape).toMatchObject({ kind: "signature", pngB64: "AAA" });
    if (s.shape.kind === "signature") {
      const [x0, y0, x1, y1] = s.shape.rect;
      expect(x1 - x0).toBeCloseTo(160); expect(y1 - y0).toBeCloseTo(160 / 3); expect((x0 + x1) / 2).toBeCloseTo(306);
    }
  });
  it("lists only real comments with plain names", () => {
    expect(A.isComment("Link")).toBe(false);
    expect(A.isComment("Widget")).toBe(false);
    expect(A.isComment("Highlight")).toBe(true);
    expect(A.subtypeLabel("FreeText")).toBe("Callout");
    expect(A.subtypeLabel("Square")).toBe("Rectangle");
  });
});
