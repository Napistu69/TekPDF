import { describe, expect, it } from "vitest";
import { blockedWords, checkUrl } from "./links";

describe("link safety (same rules as security::check_url)", () => {
  it("allows only web and email links", () => {
    expect(checkUrl("https://overseer.ae/x?y=1")).toMatchObject({ ok: true, scheme: "https", host: "overseer.ae" });
    expect(checkUrl("http://example.com")).toMatchObject({ ok: true, scheme: "http" });
    expect(checkUrl("mailto:a@b.c")).toMatchObject({ ok: true, scheme: "mailto", host: "a@b.c" });
    expect(checkUrl("https://user@evil.example/path")).toMatchObject({ ok: true, host: "evil.example" });
    for (const bad of ["file:///C:/Windows/system32/calc.exe", "javascript:alert(1)", "smb://share/x", "https:///nohost", "mailto:", "", "https://exa mple.com", "https://аpple.com", "https://a.com/\u202e"]) {
      expect(checkUrl(bad).ok, bad).toBe(false);
    }
    const r = checkUrl("file:///x");
    expect(!r.ok && r.reason).toContain('"file:"');
  });
  it("names blocked actions in plain words", () => {
    expect(blockedWords("JavaScript")).toContain("script");
    expect(blockedWords("Launch")).toContain("program");
    expect(blockedWords("SubmitForm")).toContain("form data");
    expect(blockedWords("GoToR")).toContain("another file");
  });
});
