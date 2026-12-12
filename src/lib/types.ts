// Shapes the Rust side sends and receives (crates/tekpdf-core, src-tauri/src/lib.rs).
// The Rust test response_shapes_match_the_frontend checks the field names on its side.

/** [left, bottom, right, top] in PDF points (y grows upward). */
export type Rect = [number, number, number, number];
export type Pt = [number, number];

export interface PageGeom { index: number; x0: number; y0: number; w: number; h: number; rotate: number }
export interface OutlineItem { title: string; page: number | null; level: number }
export interface Widget { page: number; rect: Rect; onState: string | null }
export interface Choice { value: string; label: string }
export type FieldKind = "text" | "checkbox" | "radio" | "combo" | "list" | "button" | "signature";
export interface Field {
  name: string; kind: FieldKind; value: string; options: Choice[]; readOnly: boolean; required: boolean;
  multiline: boolean; password: boolean; editable: boolean; maxLen: number | null; widgets: Widget[];
}
export interface FormInfo { fields: Field[]; xfa: boolean; signed: boolean }
export interface AnnotInfo { page: number; index: number; subtype: string; contents: string; author: string; modified: string; rect: Rect; color: string | null; id: string }
export interface Blocked { action: string; place: string }
export interface SecurityReport { blocked: Blocked[]; javascript: boolean; embeddedFiles: number; media: number }

export interface DocInfo {
  id: number; name: string; path: string | null; size: number; pages: PageGeom[]; outline: OutlineItem[]; form: FormInfo;
  annotations: AnnotInfo[]; security: SecurityReport; dirty: boolean; canUndo: boolean; canRedo: boolean; readOnly: string | null;
}
export interface OpenResult { path: string; info: DocInfo | null; error: string | null; needsPassword: boolean }
export interface Hit { page: number; rects: Rect[]; context: string }
export interface Selection { rects: Rect[]; text: string }
export type LinkKind = "uri" | "page" | "named" | "blocked";
export interface Link { rect: Rect; kind: LinkKind | string; target: string; page: number | null }

export type Shape =
  | { kind: "highlight" | "underline" | "strikeOut"; rects: Rect[] }
  | { kind: "note"; at: Pt }
  | { kind: "ink"; strokes: Pt[][]; width: number }
  | { kind: "rectangle"; rect: Rect; width: number }
  | { kind: "line"; from: Pt; to: Pt; width: number; arrow: boolean }
  | { kind: "callout"; rect: Rect; point: Pt | null; fontSize: number }
  | { kind: "signature"; rect: Rect; pngB64: string };
export interface NewAnnot { page: number; shape: Shape; color?: string; opacity?: number; author?: string; contents?: string }

export type ThemeName = "ember" | "jungle" | "custom";
export type ZoomSetting = "fit-width" | "fit-page" | "100";
export type Layout = "continuous" | "single" | "spread";
export type ReadingMode = "normal" | "dark" | "sepia";
export interface CustomColours { text: string | null; accent: string | null; background: string | null; button: string | null }
export interface Settings {
  theme: ThemeName; custom: CustomColours; fontFamily: string; fontSize: number; defaultZoom: ZoomSetting; layout: Layout;
  readingMode: ReadingMode; authorName: string; rememberRecent: boolean; showSidebar: boolean; updateCheck: boolean; recent: string[];
}
export interface SigEntry { id: string; name: string; kind: "draw" | "type" | "image" | string; created: string; width: number; height: number }
export interface LibraryInfo { path: string; sha256: string; release: string; version: string; platform: string }
export interface AppInfo { version: string; pdfium: LibraryInfo | null; pdfiumError: string | null; os: string }
/** A rendered page: the pixels the Rust side drew. */
export interface Bitmap { width: number; height: number; rgba: Uint8ClampedArray }
