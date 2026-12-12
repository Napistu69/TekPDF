import { afterEach, describe, expect, it } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import App from "./App";
import { mockApi, type Api } from "./lib/api";

let root: Root | null = null;
let host: HTMLDivElement | null = null;
afterEach(() => { act(() => root?.unmount()); host?.remove(); root = null; host = null; });

const settle = async (ms = 60) => { await act(async () => { await new Promise((r) => setTimeout(r, ms)); }); };
async function mount(api: Api) {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<App api={api} />));
  await settle();
  return host;
}
const $ = (sel: string) => document.querySelector(sel) as HTMLElement | null;
const $$ = (sel: string) => [...document.querySelectorAll(sel)] as HTMLElement[];
const byLabel = (label: string) => $('[aria-label="' + label + '"]');
const byText = (tag: string, text: string | RegExp) => $$(tag).find((e) => (typeof text === "string" ? e.textContent?.trim() === text : text.test(e.textContent ?? ""))) ?? null;
async function click(el: Element | null) { expect(el, "element to click").toBeTruthy(); await act(async () => { (el as HTMLElement).click(); }); await settle(); }
async function type(el: Element | null, value: string) {
  expect(el).toBeTruthy();
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  await act(async () => { Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value); el!.dispatchEvent(new Event("input", { bubbles: true })); });
}
async function key(k: string, opts: KeyboardEventInit = {}, target: EventTarget = window) {
  await act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...opts })); });
  await settle();
}
async function openSample(api: Api) { await mount(api); await click(byText("button", "Open a PDF")); }

describe("TekPDF window", () => {
  it("starts on a home screen with the split-colour title and opens a PDF into a tab", async () => {
    await mount(mockApi());
    expect($(".tb-title .tek")?.textContent).toBe("Tek");
    expect($(".tb-title .pdf")?.textContent).toBe("PDF");
    expect(byText("button", "Open a PDF")).toBeTruthy();
    await click(byText("button", "Open a PDF"));
    expect($(".tab.on")?.textContent).toContain("Sample.pdf");
    expect($$(".page").length).toBeGreaterThan(0);
    expect($(".status")?.textContent).toContain("of 3");
    expect($$(".thumb")).toHaveLength(3);
  });

  it("has every tool in the plan on the toolbar", async () => {
    await openSample(mockApi());
    for (const l of ["Open", "Save", "More file actions", "Undo", "Redo", "Zoom in", "Zoom out", "Fit width", "Fit page", "Select text", "Highlight", "Underline", "Strikeout", "Sticky note",
      "Freehand ink", "Rectangle", "Arrow", "Text callout", "Sign", "Merge PDFs", "Split or extract pages", "Rotate page clockwise", "Delete page", "Find", "Command palette", "Page layout", "Reading mode", "Markup colour"]) {
      expect(byLabel(l), l).toBeTruthy();
    }
    await click($('[aria-label="Page layout"] button[title="Two pages side by side"]'));
    expect($('[aria-label="Page layout"] .on')?.getAttribute("title")).toBe("Two pages side by side");
    await click($('[aria-label="Reading mode"] button[title^="Sepia"]'));
    expect($('[aria-label="Reading mode"] .on')?.getAttribute("title")).toMatch(/Sepia/);
    await click(byLabel("Zoom in"));
    expect(byLabel("Fit width")?.getAttribute("aria-pressed")).toBe("false");
    await click(byLabel("Fit width"));
    expect(byLabel("Fit width")?.getAttribute("aria-pressed")).toBe("true");
  });

  it("runs any command from the Ctrl+K palette (here: the Jungle theme)", async () => {
    await mount(mockApi());
    await key("k", { ctrlKey: true });
    const input = byLabel("Command") as HTMLInputElement;
    expect(input).toBeTruthy();
    await type(input, "jungle");
    await key("Enter", {}, input);
    await settle();
    expect(document.documentElement.style.getPropertyValue("--button")).toBe("#00ff7f");
    expect(document.documentElement.style.getPropertyValue("--text")).toBe("#ffffff");
  });

  it("finds words with Ctrl+F and steps through the matches", async () => {
    await openSample(mockApi());
    await key("f", { ctrlKey: true });
    const input = byLabel("Find in this PDF") as HTMLInputElement;
    await type(input, "fox");
    await key("Enter", {}, input);
    expect($(".find-count")?.textContent).toBe("1 of 3");
    await key("Enter", {}, input);
    expect($(".find-count")?.textContent).toBe("2 of 3");
    expect($$(".hit").length).toBeGreaterThan(0);
  });

  it("shows the full address before opening a link, and blocks unsafe actions", async () => {
    const api = mockApi({ links: [{ rect: [72, 700, 200, 714], kind: "uri", target: "https://overseer.ae/tribe?x=1", page: null }, { rect: [72, 600, 200, 614], kind: "blocked", target: "Launch", page: null }] });
    await openSample(api);
    await click($('.link-hit.uri'));
    expect($('[data-testid="confirm-url"]')?.textContent).toBe("https://overseer.ae/tribe?x=1");
    expect(api.external).toEqual([]);
    await click(byText("button", "Open in browser"));
    expect(api.external).toEqual(["https://overseer.ae/tribe?x=1"]);
    await click($('.link-hit.blocked'));
    expect($(".toasts")?.textContent).toMatch(/blocked a program launch/);
    expect(api.external).toHaveLength(1);
  });

  it("deletes, rotates and undoes pages from the thumbnails", async () => {
    await openSample(mockApi());
    await click(byLabel("Delete page 2"));
    expect($$(".thumb")).toHaveLength(2);
    expect($(".tab.on .tb-dirty")).toBeTruthy();
    await click(byLabel("Undo"));
    expect($$(".thumb")).toHaveLength(3);
    await click(byLabel("Rotate page 1"));
    expect($(".toasts")?.textContent).toMatch(/Rotated page 1/);
  });

  it("fills form fields through the overlay", async () => {
    const api = mockApi();
    await openSample(api);
    const name = byLabel("Name") as HTMLInputElement;
    expect(name).toBeTruthy();
    await type(name, "Napištu");
    await act(async () => { name.dispatchEvent(new FocusEvent("focusout", { bubbles: true })); });
    await settle();
    const id = Number((await api.openFiles(["C:/Samples/Sample.pdf"]))[0].info!.id);
    expect((await api.docInfo(id)).form.fields[0].value).toBe("Napištu");
    await click(byLabel("Agree"));
    expect((await api.docInfo(id)).form.fields[1].value).toBe("Yes");
  });

  it("warns about XFA forms and tells you what was switched off", async () => {
    const api = mockApi();
    const real = api.openFiles;
    api.openFiles = async (p) => (await real(p)).map((r) => (r.info ? { ...r, info: { ...r.info, form: { ...r.info.form, xfa: true }, security: { blocked: [{ action: "JavaScript", place: "OpenAction" }], javascript: true, embeddedFiles: 0, media: 0 } } } : r));
    await openSample(api);
    expect(byText(".banner", /older XFA form/)).toBeTruthy();
    expect(byText(".banner", /switched off 1 unsafe action/)).toBeTruthy();
  });

  it("asks for a password and opens a locked PDF", async () => {
    await openSample(mockApi({ pickOpen: ["C:/x/locked.pdf"] }));
    const pw = byLabel("Password") as HTMLInputElement;
    expect(pw).toBeTruthy();
    await type(pw, "nope");
    await click(byText("button", "Open"));
    expect(byText("p", /did not work/)).toBeTruthy();
    await type(byLabel("Password"), "secret");
    await click(byText("button", "Open"));
    expect($(".tab.on")?.textContent).toContain("unlocked.pdf");
  });

  it("merges PDFs into a new unsaved tab", async () => {
    await mount(mockApi({ pickOpen: ["C:/a/one.pdf", "C:/a/two.pdf"] }));
    await click(byText("button", "Merge PDFs"));
    await click(byText("button", "Add PDFs…"));
    expect($$(".merge-list li")).toHaveLength(2);
    await click(byText("button", "Merge 2 files"));
    expect($(".tab.on")?.textContent).toContain("Merged.pdf");
    expect($$(".thumb")).toHaveLength(6);
  });

  it("extracts and splits pages with a preview of what will happen", async () => {
    const api = mockApi();
    await openSample(api);
    await click(byLabel("Split or extract pages"));
    await type($(".modal input[type=text]"), "1-2");
    expect(byText("p", /2 page\(s\): 1-2/)).toBeTruthy();
    await type($(".modal input[type=text]"), "1-9");
    expect(byText("p", /outside pages 1 to 3/)).toBeTruthy();
    await type($(".modal input[type=text]"), "2-3");
    await click(byText("button", "Extract…"));
    expect(api.saved).toContain("Sample-pages.pdf");
  });

  it("keeps signatures in a local library and places one on the page", async () => {
    const api = mockApi();
    await openSample(api);
    await click(byLabel("Sign"));
    await click(byText(".modal button", "Import PNG"));
    const file = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3])], "sig.png", { type: "image/png" });
    const input = $(".modal input[type=file]") as HTMLInputElement;
    Object.defineProperty(input, "files", { value: [file] });
    await act(async () => { input.dispatchEvent(new Event("change", { bubbles: true })); });
    await settle();
    await click(byText(".modal button", "Save signature"));
    expect($$(".sig-item")).toHaveLength(1);
    await click(byText(".sig-item button", "Use"));
    expect($(".status")?.textContent).toMatch(/place the signature/);
    const layer = $(".draw-layer")!;
    await act(async () => { layer.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, clientX: 50, clientY: 50 })); });
    await settle();
    expect($(".status")?.textContent).toMatch(/1 markup/);
    await click($('.side-tab[title="Comments"]'));
    expect(byText(".comment", /Signature/)).toBeTruthy();
  });

  it("has Settings with Ember and Jungle, update check off, and clear-all-data", async () => {
    const api = mockApi();
    await mount(api);
    await click(byLabel("Settings"));
    const cards = $$(".theme-card").map((c) => c.textContent?.replace("Aa", ""));
    expect(cards).toEqual(["Ember", "Jungle"]);
    expect($$(".color-row input[type=color]")).toHaveLength(4);
    const update = byText("label", /check for updates/)!.querySelector("input") as HTMLInputElement;
    expect(update.checked).toBe(false);
    await click($$(".theme-card")[1]);
    expect((await api.getSettings()).theme).toBe("jungle");
    await click(byText("button", "Clear all local data…"));
    expect((await api.getSettings()).theme).toBe("ember");
  });

  it("has About with the GitHub and overseer.ae links and the MIT licence", async () => {
    const api = mockApi();
    await mount(api);
    await click(byLabel("About TekPDF"));
    expect($(".modal")?.textContent).toMatch(/MIT License/);
    await click(byText(".modal button", "GitHub"));
    await click(byText(".modal button", "overseer.ae"));
    expect(api.external).toEqual(["https://github.com/Napistu69/TekPDF", "https://overseer.ae"]);
  });
});
