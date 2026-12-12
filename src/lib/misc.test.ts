import { describe, expect, it } from "vitest";
import { filterCommands, score, type Command } from "./palette";
import { bytesToB64, b64ToBytes, dataUrlB64 } from "./b64";
import { isPng, strokesBounds, SIG_FONTS } from "./signature";

const cmd = (label: string, group = "File", enabled = true): Command => ({ id: label, label, group, run: () => undefined, enabled });

describe("command palette search", () => {
  it("finds commands by a few letters, best match first", () => {
    const list = [cmd("Open PDF…"), cmd("Save As…"), cmd("Rotate page clockwise", "Pages"), cmd("Fit width", "View"), cmd("Hidden", "X", false)];
    expect(filterCommands(list, "rot")[0].label).toBe("Rotate page clockwise");
    expect(filterCommands(list, "sv")[0].label).toBe("Save As…");
    expect(filterCommands(list, "pages")[0].label).toBe("Rotate page clockwise");
    expect(filterCommands(list, "").map((c) => c.label)).not.toContain("Hidden");
    expect(filterCommands(list, "zzzz")).toEqual([]);
    expect(score("open", "Open PDF")).toBeGreaterThan(score("open", "Reopen"));
  });
});

describe("bytes and signatures", () => {
  it("round-trips base64, even for big images", () => {
    const big = new Uint8Array(200_000).map((_, i) => i % 251);
    expect(b64ToBytes(bytesToB64(big))).toEqual(big);
    expect(dataUrlB64("data:image/png;base64,QUJD")).toBe("QUJD");
  });
  it("checks PNGs and measures strokes", () => {
    expect(isPng(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0]))).toBe(true);
    expect(isPng(new TextEncoder().encode("GIF89a...."))).toBe(false);
    expect(strokesBounds([], 2)).toBeNull();
    expect(strokesBounds([[[10, 10], [30, 20]]], 2)).toEqual({ x: 8, y: 8, w: 24, h: 14 });
    expect(SIG_FONTS.length).toBeGreaterThanOrEqual(4);
  });
});
