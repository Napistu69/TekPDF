import { describe, expect, it } from "vitest";
import { THEMES, contrastRatio, normalizeSettings, resolveTheme, themeKey, DEFAULT_SETTINGS, applyTheme, BRAND } from "./theme";

describe("themes and settings", () => {
  it("ships Ember (named just 'Ember', the default) and Jungle", () => {
    expect(Object.keys(THEMES)).toEqual(["ember", "jungle"]);
    expect(THEMES.ember.label).toBe("Ember");
    expect(DEFAULT_SETTINGS.theme).toBe("ember");
    const j = THEMES.jungle.vars;
    expect(THEMES.jungle.label).toBe("Jungle");
    expect([j.text, j.accent, j.bg3, j.button]).toEqual(["#ffffff", "#005500", "#00aa00", "#00ff7f"]);
    expect(contrastRatio(j.buttonText, j.button)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(THEMES.ember.vars.buttonText, THEMES.ember.vars.button)).toBeGreaterThanOrEqual(4.5);
    expect(BRAND).toEqual({ gold: "#D9A441", ember: "#E5573B" });
  });

  it("reads old theme names", () => {
    expect(themeKey("TekTribe Ember")).toBe("ember");
    expect(themeKey("Jungle")).toBe("jungle");
    expect(themeKey("custom")).toBe("custom");
    expect(themeKey(42)).toBe("ember");
  });

  it("matches the Rust defaults and keeps the update check off unless switched on", () => {
    expect(DEFAULT_SETTINGS).toMatchObject({ fontFamily: "Segoe UI", fontSize: 14, defaultZoom: "fit-width", layout: "continuous", readingMode: "normal", rememberRecent: true, showSidebar: true, updateCheck: false });
    const s = normalizeSettings({ updateCheck: "yes" as unknown as boolean, fontSize: 99, layout: "zigzag" as never, readingMode: "Dark" as never, defaultZoom: "400" as never, custom: { text: "#ABCDEF", accent: "red", background: null, button: null } });
    expect(s.updateCheck).toBe(false);
    expect(normalizeSettings({}).updateCheck).toBe(false);
    expect(normalizeSettings({ updateCheck: true }).updateCheck).toBe(true);
    expect(s.fontSize).toBe(24);
    expect(s.layout).toBe("continuous");
    expect(s.readingMode).toBe("dark");
    expect(s.defaultZoom).toBe("fit-width");
    expect(s.custom).toEqual({ text: "#abcdef", accent: null, background: null, button: null });
  });

  it("forgets recent files when remembering is off", () => {
    expect(normalizeSettings({ rememberRecent: false, recent: ["a.pdf"] }).recent).toEqual([]);
    expect(normalizeSettings({ recent: ["a.pdf", "", 3 as never] }).recent).toEqual(["a.pdf"]);
  });

  it("applies custom colours on top of a preset with readable button text", () => {
    const v = resolveTheme(normalizeSettings({ theme: "jungle", custom: { text: null, accent: null, background: "#f4efe6", button: "#123456" } }));
    expect(v.light).toBe(true);
    expect(v.buttonText).toBe("#ffffff");
    expect(contrastRatio(v.accentText!, v.bg2)).toBeGreaterThanOrEqual(4.5);
  });

  it("writes the theme as CSS variables", () => {
    const el = document.createElement("div");
    applyTheme(normalizeSettings({ theme: "jungle", fontSize: 18 }), el);
    expect(el.style.getPropertyValue("--button")).toBe("#00ff7f");
    expect(el.style.getPropertyValue("--font-size")).toBe("18px");
  });
});
