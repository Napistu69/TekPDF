import { describe, expect, it, vi } from "vitest";
import libRs from "../../src-tauri/src/lib.rs?raw";

const calls: { cmd: string; args: Record<string, unknown> | undefined }[] = [];
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
    calls.push({ cmd, args });
    if (cmd === "render_page") { const b = new Uint8Array(8 + 4); b[0] = 1; b[4] = 1; return b.buffer; }
    if (cmd.endsWith("settings") || cmd === "clear_local_data") return {};
    return [];
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(async () => null), save: vi.fn(async () => null), ask: vi.fn(async () => true) }));

import { COMMANDS, decodeBitmap, mockApi, tauriApi, type Api } from "./api";

/** The commands lib.rs registers, with each one's parameter names as the window must send them. */
function rustCommands(): Map<string, string[]> {
  const handler = /generate_handler!\[([^\]]*)\]/.exec(libRs)![1].split(",").map((s) => s.trim()).filter(Boolean);
  const out = new Map<string, string[]>();
  for (const name of handler) {
    const m = new RegExp("fn " + name + "\\(([^)]*)\\)").exec(libRs);
    if (!m) throw new Error("no fn " + name);
    const params = m[1].split(",").map((p) => p.trim()).filter(Boolean)
      .filter((p) => !/:\s*(State<|AppHandle)/.test(p))
      .map((p) => p.split(":")[0].trim().replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase()));
    out.set(name, params);
  }
  return out;
}

const SAMPLE: Record<string, unknown[]> = {
  openFiles: [["a.pdf"]], openWithPassword: ["a.pdf", "pw"], docInfo: [1], closeDoc: [1], renderPage: [1, 0, 1, 1, "normal"],
  search: [1, "q", true, false], selectText: [1, 0, [0, 0], [1, 1]], pageText: [1, 0], pageLinks: [1, 0],
  addAnnotation: [1, { page: 0, shape: { kind: "note", at: [1, 2] } }], deleteAnnotation: [1, 0, 0], setAnnotationText: [1, 0, 0, "t"],
  fillField: [1, "n", "v"], rotatePages: [1, [0], 90], deletePages: [1, [0]], reorderPages: [1, [0]], undo: [1], redo: [1],
  saveDoc: [1, null], saveFlattenedCopy: [1, "p"], extractPages: [1, "1", "p"], splitDoc: [1, "1", null, "b"], mergeFiles: [["a", "b"]],
  openExternal: ["https://overseer.ae"], getSettings: [], setSettings: [{}], clearLocalData: [], sigList: [], sigAdd: ["n", "draw", "AA=="],
  sigGet: ["id"], sigRemove: ["id"], startupFiles: [], appInfo: [],
};

describe("the bridge to the Rust side", () => {
  it("covers all 33 commands in lib.rs, no more and no fewer", () => {
    const rust = rustCommands();
    expect(rust.size).toBe(33);
    expect(new Set(Object.values(COMMANDS))).toEqual(new Set(rust.keys()));
  });

  it("sends every argument under the exact name Rust expects", async () => {
    const api = await tauriApi();
    const rust = rustCommands();
    for (const [method, cmd] of Object.entries(COMMANDS)) {
      calls.length = 0;
      await (api[method as keyof Api] as (...a: unknown[]) => Promise<unknown>)(...SAMPLE[method]);
      const call = calls.find((c) => c.cmd === cmd);
      expect(call, method).toBeTruthy();
      expect(Object.keys(call!.args ?? {}).sort(), cmd).toEqual([...rust.get(cmd)!].sort());
    }
  });

  it("reads page pixels with their size header", () => {
    const b = new Uint8Array(8 + 2 * 1 * 4);
    b[0] = 2; b[4] = 1; b[8] = 255;
    const bmp = decodeBitmap(b.buffer);
    expect([bmp.width, bmp.height, bmp.rgba.length, bmp.rgba[0]]).toEqual([2, 1, 8, 255]);
    expect(() => decodeBitmap(new Uint8Array(9))).toThrow(/wrong size/);
    expect(() => decodeBitmap(new Uint8Array(3))).toThrow(/empty/);
  });
});

describe("preview backend", () => {
  it("opens, edits, undoes and saves like the real one", async () => {
    const api = mockApi({ pages: 3 });
    const [r] = await api.openFiles(["C:/a/Report.pdf"]);
    const id = r.info!.id;
    expect(r.info!.pages).toHaveLength(3);
    let d = await api.deletePages(id, [1]);
    expect(d.pages.map((p) => p.index)).toEqual([0, 1]);
    expect(d.dirty && d.canUndo).toBe(true);
    await expect(api.deletePages(id, [0, 1])).rejects.toThrow(/at least one page/);
    d = await api.undo(id);
    expect(d.pages).toHaveLength(3);
    d = await api.saveDoc(id, null);
    expect(d.dirty).toBe(false);
    expect((await api.openFiles(["C:/a/Report.pdf"]))[0].info!.id).toBe(id);
    expect((await api.openFiles(["C:/a/locked.pdf"]))[0].needsPassword).toBe(true);
    expect((await api.openFiles(["C:/a/broken.pdf"]))[0].error).toMatch(/not a PDF/);
    await expect(api.openExternal("file:///etc/passwd")).rejects.toThrow(/blocked/);
    expect((await api.getSettings()).updateCheck).toBe(false);
  });
});
