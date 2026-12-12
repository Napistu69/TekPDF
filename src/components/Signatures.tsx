import { useEffect, useRef, useState } from "react";
import type { Api } from "../lib/api";
import type { SigEntry } from "../lib/types";
import { bytesToB64, dataUrlB64 } from "../lib/b64";
import { isPng, SIG_FONTS, strokesBounds, type Stroke } from "../lib/signature";
import { Icon } from "./Icon";
import { Modal } from "./Modal";

/** Visual signatures kept on this computer only: draw one, type one, or import a PNG. */
export function SignatureLibrary({ api, onUse, onError, onClose }: { api: Api; onUse(entry: SigEntry, pngB64: string): void; onError(e: unknown): void; onClose(): void }) {
  const [list, setList] = useState<SigEntry[]>([]);
  const [previews, setPreviews] = useState<Record<string, string>>({});
  const [tab, setTab] = useState<"draw" | "type" | "image">("draw");
  const [name, setName] = useState("");
  const refresh = async () => {
    const l = await api.sigList();
    setList(l);
    const pv: Record<string, string> = {};
    for (const e of l) { try { pv[e.id] = await api.sigGet(e.id); } catch { /* shown without a preview */ } }
    setPreviews(pv);
  };
  useEffect(() => { refresh().catch(onError); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const save = async (kind: "draw" | "type" | "image", pngB64: string | null) => {
    if (!pngB64) return onError(new Error("There is nothing to save yet."));
    try { await api.sigAdd(name.trim() || (kind === "type" ? "Typed signature" : "Signature"), kind, pngB64); setName(""); await refresh(); } catch (e) { onError(e); }
  };
  return (
    <Modal title="Signatures" onClose={onClose} wide>
      <div className="form-col">
        <p className="hint">A visual signature is a picture of your signature placed on the page. Signatures stay on this computer; "Clear all local data" in Settings removes them.</p>
        {list.length ? (
          <ul className="sig-list">
            {list.map((e) => (
              <li key={e.id} className="sig-item">
                <div className="sig-preview">{previews[e.id] ? <img alt={e.name} src={"data:image/png;base64," + previews[e.id]} /> : null}</div>
                <span className="ellipsis">{e.name}</span>
                <span className="muted small">{e.kind === "draw" ? "Drawn" : e.kind === "type" ? "Typed" : "Image"}</span>
                <button className="btn small" onClick={async () => { try { onUse(e, previews[e.id] ?? (await api.sigGet(e.id))); } catch (err) { onError(err); } }}>Use</button>
                <button className="icon-btn tiny ghost danger" aria-label={"Delete " + e.name} title="Delete" onClick={async () => { try { await api.sigRemove(e.id); await refresh(); } catch (err) { onError(err); } }}><Icon name="trash" /></button>
              </li>
            ))}
          </ul>
        ) : <p className="hint">No saved signatures yet. Make one below.</p>}
        <h3>New signature</h3>
        <div className="seg" role="group" aria-label="How to make it">
          <button className={tab === "draw" ? "on" : ""} onClick={() => setTab("draw")}>Draw</button>
          <button className={tab === "type" ? "on" : ""} onClick={() => setTab("type")}>Type</button>
          <button className={tab === "image" ? "on" : ""} onClick={() => setTab("image")}>Import PNG</button>
        </div>
        <label>Name (for your list)<input type="text" value={name} maxLength={60} placeholder="e.g. Full signature" onChange={(e) => setName(e.target.value)} /></label>
        {tab === "draw" ? <DrawPad onSave={(png) => void save("draw", png)} /> : tab === "type" ? <TypePad onSave={(png) => void save("type", png)} /> : <ImagePick onSave={(png) => void save("image", png)} onError={onError} />}
      </div>
    </Modal>
  );
}

const PAD_W = 520, PAD_H = 170;

function DrawPad({ onSave }: { onSave(png: string | null): void }) {
  const cv = useRef<HTMLCanvasElement>(null);
  const [strokes, setStrokes] = useState<Stroke[]>([]);
  const drawing = useRef<Stroke | null>(null);
  const paint = (all: Stroke[]) => {
    const ctx = cv.current?.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, PAD_W, PAD_H);
    ctx.strokeStyle = "#111"; ctx.lineWidth = 2.6; ctx.lineCap = "round"; ctx.lineJoin = "round";
    for (const s of all) { ctx.beginPath(); s.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.stroke(); }
  };
  const at = (e: React.PointerEvent): [number, number] => { const r = cv.current!.getBoundingClientRect(); return [((e.clientX - r.left) * PAD_W) / (r.width || PAD_W), ((e.clientY - r.top) * PAD_H) / (r.height || PAD_H)]; };
  const exportPng = (): string | null => {
    const b = strokesBounds(strokes, 6);
    if (!b || !cv.current) return null;
    const out = document.createElement("canvas");
    out.width = Math.ceil(b.w * 2); out.height = Math.ceil(b.h * 2);
    const ctx = out.getContext("2d");
    if (!ctx) return null;
    ctx.scale(2, 2); ctx.translate(-b.x, -b.y);
    ctx.strokeStyle = "#111"; ctx.lineWidth = 2.6; ctx.lineCap = "round"; ctx.lineJoin = "round";
    for (const s of strokes) { ctx.beginPath(); s.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.stroke(); }
    return dataUrlB64(out.toDataURL("image/png"));
  };
  return (
    <div className="form-col">
      <canvas ref={cv} width={PAD_W} height={PAD_H} className="sig-pad" aria-label="Draw your signature here"
        onPointerDown={(e) => { (e.target as Element).setPointerCapture?.(e.pointerId); drawing.current = [at(e)]; }}
        onPointerMove={(e) => { if (!drawing.current) return; drawing.current.push(at(e)); paint([...strokes, drawing.current]); }}
        onPointerUp={() => { if (drawing.current && drawing.current.length > 1) setStrokes([...strokes, drawing.current]); drawing.current = null; }} />
      <div className="row-btns">
        <button className="btn" disabled={!strokes.length} onClick={() => onSave(exportPng())}>Save signature</button>
        <button className="btn ghost" onClick={() => { setStrokes([]); paint([]); }}>Clear</button>
        <span className="hint">Sign with your mouse, pen or finger.</span>
      </div>
    </div>
  );
}

function TypePad({ onSave }: { onSave(png: string | null): void }) {
  const [text, setText] = useState("");
  const [font, setFont] = useState(SIG_FONTS[0].css);
  const exportPng = (): string | null => {
    if (!text.trim()) return null;
    const out = document.createElement("canvas");
    const ctx = out.getContext("2d");
    if (!ctx) return null;
    const size = 96;
    ctx.font = size + "px " + font;
    const w = Math.ceil(ctx.measureText(text).width) + 40;
    out.width = w; out.height = Math.ceil(size * 1.6);
    const c2 = out.getContext("2d")!;
    c2.font = size + "px " + font; c2.fillStyle = "#111"; c2.textBaseline = "middle";
    c2.fillText(text, 20, out.height / 2);
    return dataUrlB64(out.toDataURL("image/png"));
  };
  return (
    <div className="form-col">
      <div className="form-row">
        <label>Your signature<input type="text" value={text} maxLength={80} placeholder="Type your name" onChange={(e) => setText(e.target.value)} /></label>
        <label>Style<select value={font} onChange={(e) => setFont(e.target.value)}>{SIG_FONTS.map((f) => <option key={f.css} value={f.css}>{f.label}</option>)}</select></label>
      </div>
      <div className="sig-typed" style={{ fontFamily: font }}>{text || "Your Name"}</div>
      <div className="row-btns"><button className="btn" disabled={!text.trim()} onClick={() => onSave(exportPng())}>Save signature</button></div>
    </div>
  );
}

function ImagePick({ onSave, onError }: { onSave(png: string | null): void; onError(e: unknown): void }) {
  const [png, setPng] = useState<string | null>(null);
  return (
    <div className="form-col">
      <label>PNG image (a transparent background looks best)
        <input type="file" accept="image/png" onChange={async (e) => {
          const f = e.target.files?.[0];
          if (!f) return;
          if (f.size > 5 * 1024 * 1024) return onError(new Error("That image is over 5 MB. Choose a smaller PNG."));
          const bytes = new Uint8Array(await f.arrayBuffer());
          if (!isPng(bytes)) return onError(new Error("That file is not a PNG image."));
          setPng(bytesToB64(bytes));
        }} />
      </label>
      {png ? <div className="sig-preview big"><img alt="Imported signature" src={"data:image/png;base64," + png} /></div> : null}
      <div className="row-btns"><button className="btn" disabled={!png} onClick={() => onSave(png)}>Save signature</button></div>
    </div>
  );
}

