//! Annotations written as standard PDF annotation dictionaries, each with its own appearance
//! stream (/AP /N), so Acrobat, Chrome, Sumatra, Foxit and PDF.js all draw them the same way.
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

use crate::model::{self, n, real, rect_obj, R};

pub type Pt = [f64; 2];
pub type Rect = [f64; 4];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Shape {
    /// Text markup over these rectangles (one per line of text).
    Highlight { rects: Vec<Rect> },
    Underline { rects: Vec<Rect> },
    StrikeOut { rects: Vec<Rect> },
    /// A sticky note whose icon's top-left corner is at `at`.
    Note { at: Pt },
    Ink { strokes: Vec<Vec<Pt>>, width: f64 },
    Rectangle { rect: Rect, width: f64 },
    Line { from: Pt, to: Pt, width: f64, arrow: bool },
    /// A text box with a line pointing at `point`.
    Callout { rect: Rect, point: Option<Pt>, font_size: f64 },
    /// A visual signature image (PNG bytes, base64 on the wire) placed in `rect`.
    Signature { rect: Rect, png_b64: String },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewAnnot {
    pub page: usize,
    pub shape: Shape,
    #[serde(default = "default_colour")]
    pub color: String,
    #[serde(default = "one")]
    pub opacity: f64,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub contents: String,
}
fn default_colour() -> String {
    "#ffd400".into()
}
fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnnotInfo {
    pub page: usize,
    /// Position in the page's /Annots array (the key used to delete it).
    pub index: usize,
    pub subtype: String,
    pub contents: String,
    pub author: String,
    pub modified: String,
    pub rect: Rect,
    pub color: Option<String>,
    pub id: String,
}

/// The /DR an AcroForm needs for Helvetica text.
pub fn helv_dr() -> Dictionary {
    dictionary! { "Font" => dictionary! { "Helv" => helv_font() } }
}

pub fn helv_font() -> Dictionary {
    dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" }
}

/// Text as WinAnsi bytes for a literal string: characters outside it become '?'.
pub fn winansi(s: &str) -> Vec<u8> {
    s.chars().map(|c| {
        let u = c as u32;
        match u {
            0x20..=0x7e | 0xa0..=0xff => u as u8,
            0x2018 => 0x91, 0x2019 => 0x92, 0x201c => 0x93, 0x201d => 0x94, 0x2022 => 0x95,
            0x2013 => 0x96, 0x2014 => 0x97, 0x20ac => 0x80, 0x2026 => 0x85, 0x2122 => 0x99,
            0x0160 => 0x8a, 0x0161 => 0x9a, 0x017d => 0x8e, 0x017e => 0x9e, 0x0152 => 0x8c, 0x0153 => 0x9c, 0x0178 => 0x9f,
            0x0192 => 0x83, 0x201a => 0x82, 0x201e => 0x84, 0x2020 => 0x86, 0x2021 => 0x87, 0x02c6 => 0x88, 0x2030 => 0x89,
            0x2039 => 0x8b, 0x203a => 0x9b, 0x02dc => 0x98,
            _ => b'?',
        }
    }).collect()
}

/// A literal string for a content stream, with ( ) \ escaped.
pub fn lit(bytes: &[u8]) -> String {
    let mut s = String::from("(");
    for &b in bytes {
        match b {
            b'(' | b')' | b'\\' => { s.push('\\'); s.push(b as char); }
            0x20..=0x7e => s.push(b as char),
            _ => s.push_str(&format!("\\{:03o}", b)),
        }
    }
    s.push(')');
    s
}

/// Rough Helvetica width of a string, in em units (good enough to wrap a callout box).
pub fn helv_width(s: &str) -> f64 {
    s.chars().map(|c| match c {
        'i' | 'j' | 'l' | '\'' | '|' | '.' | ',' | ':' | ';' | '!' => 0.24,
        'f' | 't' | 'r' | ' ' | 'I' | '(' | ')' | '[' | ']' | '-' => 0.32,
        'm' | 'w' | 'M' | 'W' | '@' => 0.85,
        'A'..='Z' => 0.68,
        '0'..='9' => 0.556,
        _ => 0.53,
    }).sum()
}

/// Greedy word wrap to `max` points wide.
pub fn wrap(text: &str, size: f64, max: f64) -> Vec<String> {
    let mut lines = vec![];
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if helv_width(&cand) * size <= max || cur.is_empty() {
                cur = cand;
            } else {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            }
        }
        lines.push(cur);
    }
    lines
}

fn union(rects: &[Rect], pad: f64) -> Rect {
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for q in rects {
        r = [r[0].min(q[0]), r[1].min(q[1]), r[2].max(q[2]), r[3].max(q[3])];
    }
    [r[0] - pad, r[1] - pad, r[2] + pad, r[3] + pad]
}

fn norm(r: Rect) -> Rect {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

fn finite(v: &[f64]) -> R<()> {
    if v.iter().all(|x| x.is_finite() && x.abs() < 1e6) { Ok(()) } else { Err("That position is off the page.".into()) }
}

/// A Form XObject for an appearance, with its stream compressed.
pub fn form_xobject(doc: &mut Document, bbox: Rect, content: String, resources: Dictionary) -> ObjectId {
    let mut s = Stream::new(dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "FormType" => 1,
        "BBox" => rect_obj(bbox),
        "Resources" => resources,
    }, content.into_bytes());
    let _ = s.compress();
    doc.add_object(Object::Stream(s))
}

fn colour_ops(c: [f64; 3]) -> (String, String) {
    (format!("{} {} {} rg", n(c[0]), n(c[1]), n(c[2])), format!("{} {} {} RG", n(c[0]), n(c[1]), n(c[2])))
}

fn alpha_gs(opacity: f64, multiply: bool) -> Dictionary {
    let mut gs = dictionary! { "Type" => "ExtGState", "CA" => real(opacity), "ca" => real(opacity) };
    if multiply {
        gs.set("BM", "Multiply");
    }
    dictionary! { "ExtGState" => dictionary! { "GS0" => gs } }
}

fn arrow_head(from: Pt, to: Pt, len: f64) -> String {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (ux, uy) = (dx / l, dy / l);
    let a = 25f64.to_radians();
    let (c, s) = (a.cos(), a.sin());
    let p1 = [to[0] - len * (ux * c - uy * s), to[1] - len * (uy * c + ux * s)];
    let p2 = [to[0] - len * (ux * c + uy * s), to[1] - len * (uy * c - ux * s)];
    format!("{} {} m {} {} l {} {} l S\n", n(p1[0]), n(p1[1]), n(to[0]), n(to[1]), n(p2[0]), n(p2[1]))
}

/// Decoded PNG as 8-bit RGB plus an 8-bit alpha channel.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub alpha: Vec<u8>,
}

pub fn decode_png(bytes: &[u8]) -> R<Picture> {
    if bytes.len() > crate::limits::MAX_SIGNATURE_BYTES {
        return Err("That image is over 5 MB.".into());
    }
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| format!("That is not a PNG image I can read: {e}"))?;
    let (w, h) = (reader.info().width, reader.info().height);
    let side = crate::limits::MAX_SIGNATURE_SIDE;
    if w == 0 || h == 0 || w > side || h > side {
        return Err(format!("Signature images can be up to {side} x {side} pixels."));
    }
    let mut buf = vec![0; reader.output_buffer_size().ok_or("That PNG is too large.")?];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("That PNG is damaged: {e}"))?;
    let px = (w * h) as usize;
    let (mut rgb, mut alpha) = (Vec::with_capacity(px * 3), Vec::with_capacity(px));
    let data = &buf[..info.buffer_size()];
    match info.color_type {
        png::ColorType::Rgba => data.chunks(4).for_each(|p| { rgb.extend_from_slice(&p[..3]); alpha.push(p[3]); }),
        png::ColorType::Rgb => data.chunks(3).for_each(|p| { rgb.extend_from_slice(p); alpha.push(255); }),
        png::ColorType::GrayscaleAlpha => data.chunks(2).for_each(|p| { rgb.extend_from_slice(&[p[0]; 3]); alpha.push(p[1]); }),
        png::ColorType::Grayscale => data.iter().for_each(|&g| { rgb.extend_from_slice(&[g; 3]); alpha.push(255); }),
        png::ColorType::Indexed => return Err("That PNG uses a palette I could not expand.".into()),
    }
    if rgb.len() != px * 3 {
        return Err("That PNG is damaged.".into());
    }
    Ok(Picture { width: w, height: h, rgb, alpha })
}

fn image_xobject(doc: &mut Document, pic: &Picture) -> ObjectId {
    let mut mask = Stream::new(dictionary! {
        "Type" => "XObject", "Subtype" => "Image", "Width" => pic.width as i64, "Height" => pic.height as i64,
        "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
    }, pic.alpha.clone());
    let _ = mask.compress();
    let mask_id = doc.add_object(Object::Stream(mask));
    let mut img = Stream::new(dictionary! {
        "Type" => "XObject", "Subtype" => "Image", "Width" => pic.width as i64, "Height" => pic.height as i64,
        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "SMask" => Object::Reference(mask_id),
    }, pic.rgb.clone());
    let _ = img.compress();
    doc.add_object(Object::Stream(img))
}

/// Add one annotation; returns its object id.
pub fn add(doc: &mut Document, a: &NewAnnot) -> R<ObjectId> {
    let page = model::page_id(doc, a.page)?;
    let c = model::rgb(&a.color);
    let (fill, stroke) = colour_ops(c);
    let opacity = if a.opacity.is_finite() { a.opacity.clamp(0.1, 1.0) } else { 1.0 };
    let mut d = dictionary! {
        "Type" => "Annot",
        "P" => Object::Reference(page),
        "NM" => model::text_obj(&model::unique_id("tekpdf")),
        "M" => Object::string_literal(model::pdf_date_now()),
        "CreationDate" => Object::string_literal(model::pdf_date_now()),
        "F" => 4,
        "C" => vec![real(c[0]), real(c[1]), real(c[2])],
    };
    if !a.author.trim().is_empty() {
        d.set("T", model::text_obj(a.author.trim()));
    }
    if !a.contents.is_empty() {
        d.set("Contents", model::text_obj(&a.contents));
    }
    if opacity < 1.0 {
        d.set("CA", real(opacity));
    }
    let (subtype, rect, ap) = match &a.shape {
        Shape::Highlight { rects } | Shape::Underline { rects } | Shape::StrikeOut { rects } => {
            if rects.is_empty() {
                return Err("No text was under that selection.".into());
            }
            let rects: Vec<Rect> = rects.iter().map(|r| norm(*r)).collect();
            finite(&rects.concat())?;
            let quads: Vec<Object> = rects.iter().flat_map(|r| [r[0], r[3], r[2], r[3], r[0], r[1], r[2], r[1]]).map(real).collect();
            d.set("QuadPoints", quads);
            let rect = union(&rects, 1.0);
            let (sub, content, res) = match &a.shape {
                Shape::Highlight { .. } => {
                    let mut s = format!("/GS0 gs {fill}\n");
                    for r in &rects {
                        s += &format!("{} {} {} {} re f\n", n(r[0]), n(r[1]), n(r[2] - r[0]), n(r[3] - r[1]));
                    }
                    ("Highlight", s, alpha_gs(opacity, true))
                }
                other => {
                    let mut s = format!("/GS0 gs {stroke}\n");
                    for r in &rects {
                        let h = r[3] - r[1];
                        let t = (h / 16.0).max(0.6);
                        let y = if matches!(other, Shape::Underline { .. }) { r[1] + t } else { r[1] + h * 0.45 };
                        s += &format!("{} w {} {} m {} {} l S\n", n(t), n(r[0]), n(y), n(r[2]), n(y));
                    }
                    (if matches!(other, Shape::Underline { .. }) { "Underline" } else { "StrikeOut" }, s, alpha_gs(opacity, false))
                }
            };
            let ap = form_xobject(doc, rect, content, res);
            (sub, rect, ap)
        }
        Shape::Note { at } => {
            finite(at)?;
            let rect = [at[0], at[1] - 20.0, at[0] + 20.0, at[1]];
            d.set("Name", "Comment");
            d.set("F", 4 | 8 | 16);
            d.set("Open", false);
            let content = format!(
                "{fill} 0.25 0.25 0.25 RG 0.8 w\n1 5 18 14 re B\n{fill} 4 5.4 m 3 1 l 9 5.4 l f\n1 1 1 RG 1.2 w 4.5 15 m 15.5 15 l S 4.5 12 m 15.5 12 l S 4.5 9 m 12 9 l S\n"
            );
            let ap = form_xobject(doc, [0.0, 0.0, 20.0, 20.0], content, Dictionary::new());
            ("Text", rect, ap)
        }
        Shape::Ink { strokes, width } => {
            let strokes: Vec<&Vec<Pt>> = strokes.iter().filter(|s| !s.is_empty()).collect();
            if strokes.is_empty() {
                return Err("Nothing was drawn.".into());
            }
            let w = width.clamp(0.25, 24.0);
            let all: Vec<Rect> = strokes.iter().flat_map(|s| s.iter().map(|p| [p[0], p[1], p[0], p[1]])).collect();
            finite(&all.concat())?;
            let rect = union(&all, w + 1.0);
            d.set("InkList", strokes.iter().map(|s| Object::Array(s.iter().flat_map(|p| [real(p[0]), real(p[1])]).collect())).collect::<Vec<_>>());
            d.set("BS", dictionary! { "W" => real(w), "S" => "S" });
            let mut content = format!("/GS0 gs {stroke} {} w 1 J 1 j\n", n(w));
            for s in &strokes {
                content += &format!("{} {} m ", n(s[0][0]), n(s[0][1]));
                if s.len() == 1 {
                    content += &format!("{} {} l ", n(s[0][0] + 0.01), n(s[0][1]));
                }
                for p in &s[1..] {
                    content += &format!("{} {} l ", n(p[0]), n(p[1]));
                }
                content += "S\n";
            }
            let ap = form_xobject(doc, rect, content, alpha_gs(opacity, false));
            ("Ink", rect, ap)
        }
        Shape::Rectangle { rect, width } => {
            let r = norm(*rect);
            finite(&r)?;
            let w = width.clamp(0.25, 24.0);
            d.set("BS", dictionary! { "W" => real(w), "S" => "S" });
            let content = format!("/GS0 gs {stroke} {} w {} {} {} {} re S\n", n(w), n(r[0] + w / 2.0), n(r[1] + w / 2.0), n(r[2] - r[0] - w), n(r[3] - r[1] - w));
            let ap = form_xobject(doc, r, content, alpha_gs(opacity, false));
            ("Square", r, ap)
        }
        Shape::Line { from, to, width, arrow } => {
            finite(&[from[0], from[1], to[0], to[1]])?;
            let w = width.clamp(0.25, 24.0);
            let head = (w * 4.0).max(8.0);
            let rect = union(&[[from[0], from[1], from[0], from[1]], [to[0], to[1], to[0], to[1]]], head + w);
            d.set("L", vec![real(from[0]), real(from[1]), real(to[0]), real(to[1])]);
            d.set("BS", dictionary! { "W" => real(w), "S" => "S" });
            d.set("LE", vec![Object::Name(b"None".to_vec()), Object::Name(if *arrow { b"OpenArrow".to_vec() } else { b"None".to_vec() })]);
            d.set("IC", vec![real(c[0]), real(c[1]), real(c[2])]);
            let mut content = format!("/GS0 gs {stroke} {} w 1 J 1 j {} {} m {} {} l S\n", n(w), n(from[0]), n(from[1]), n(to[0]), n(to[1]));
            if *arrow {
                content += &arrow_head(*from, *to, head);
            }
            let ap = form_xobject(doc, rect, content, alpha_gs(opacity, false));
            ("Line", rect, ap)
        }
        Shape::Callout { rect, point, font_size } => {
            let b = norm(*rect);
            finite(&b)?;
            if b[2] - b[0] < 12.0 || b[3] - b[1] < 10.0 {
                return Err("Make the text box a little bigger.".into());
            }
            let fs = font_size.clamp(6.0, 72.0);
            let text = if a.contents.trim().is_empty() { "Comment".to_string() } else { a.contents.clone() };
            d.set("Contents", model::text_obj(&text));
            d.set("DA", Object::string_literal(format!("0 0 0 rg /Helv {} Tf", n(fs))));
            let mut outer = b;
            let mut line = String::new();
            if let Some(p) = point {
                finite(p)?;
                let mid_y = (b[1] + b[3]) / 2.0;
                let end = if p[0] < b[0] { [b[0], mid_y] } else if p[0] > b[2] { [b[2], mid_y] } else if p[1] > b[3] { [(b[0] + b[2]) / 2.0, b[3]] } else { [(b[0] + b[2]) / 2.0, b[1]] };
                let knee = [(p[0] + end[0]) / 2.0, end[1]];
                d.set("IT", "FreeTextCallout");
                d.set("CL", [p[0], p[1], knee[0], knee[1], end[0], end[1]].iter().map(|v| real(*v)).collect::<Vec<_>>());
                d.set("LE", "OpenArrow");
                outer = union(&[b, [p[0], p[1], p[0], p[1]]], 10.0);
                line = format!("{stroke} 1 w {} {} m {} {} l {} {} l S\n", n(end[0]), n(end[1]), n(knee[0]), n(knee[1]), n(p[0]), n(p[1]));
                line += &arrow_head(knee, *p, 8.0);
            }
            d.set("RD", vec![real(b[0] - outer[0]), real(b[1] - outer[1]), real(outer[2] - b[2]), real(outer[3] - b[3])]);
            let pad = 4.0;
            let lines = wrap(&text, fs, b[2] - b[0] - 2.0 * pad);
            let mut content = format!("1 1 1 rg {stroke} 1 w {} {} {} {} re B\n", n(b[0] + 0.5), n(b[1] + 0.5), n(b[2] - b[0] - 1.0), n(b[3] - b[1] - 1.0));
            content += &format!("q {} {} {} {} re W n BT /Helv {} Tf 0 0 0 rg {} TL {} {} Td\n", n(b[0]), n(b[1]), n(b[2] - b[0]), n(b[3] - b[1]), n(fs), n(fs * 1.2), n(b[0] + pad), n(b[3] - pad - fs * 0.85));
            for (i, l) in lines.iter().enumerate() {
                if i > 0 {
                    content += "T* ";
                }
                content += &format!("{} Tj\n", lit(&winansi(l)));
            }
            content += "ET Q\n";
            content += &line;
            let res = dictionary! { "Font" => dictionary! { "Helv" => helv_font() } };
            let ap = form_xobject(doc, outer, content, res);
            ("FreeText", outer, ap)
        }
        Shape::Signature { rect, png_b64 } => {
            let r = norm(*rect);
            finite(&r)?;
            if r[2] - r[0] < 4.0 || r[3] - r[1] < 4.0 {
                return Err("Make the signature a little bigger.".into());
            }
            let bytes = b64_decode(png_b64)?;
            let pic = decode_png(&bytes)?;
            let img = image_xobject(doc, &pic);
            d.set("Name", "TekSignature");
            if a.contents.is_empty() {
                d.set("Contents", model::text_obj("Signature image"));
            }
            let content = format!("q {} 0 0 {} {} {} cm /Im0 Do Q\n", n(r[2] - r[0]), n(r[3] - r[1]), n(r[0]), n(r[1]));
            let res = dictionary! { "XObject" => dictionary! { "Im0" => Object::Reference(img) } };
            let ap = form_xobject(doc, r, content, res);
            ("Stamp", r, ap)
        }
    };
    d.set("Subtype", subtype);
    d.set("Rect", rect_obj(rect));
    d.set("AP", dictionary! { "N" => Object::Reference(ap) });
    let id = doc.add_object(Object::Dictionary(d));
    model::annots_mut(doc, page)?.push(Object::Reference(id));
    Ok(id)
}

const SKIP: [&str; 3] = ["Link", "Widget", "Popup"];

/// Comments and markup on every page (links, form widgets and popups are left out).
pub fn list(doc: &Document) -> Vec<AnnotInfo> {
    let mut out = vec![];
    for (pi, page) in model::page_ids(doc).into_iter().enumerate() {
        for (i, a) in model::annot_refs(doc, page).iter().enumerate() {
            let Ok(d) = model::deref(doc, a).as_dict() else { continue };
            let subtype = model::name_of(doc, d, b"Subtype").unwrap_or_default();
            if SKIP.contains(&subtype.as_str()) || subtype.is_empty() {
                continue;
            }
            let color = model::dict_get(doc, d, b"C").and_then(|c| c.as_array().ok()).filter(|c| c.len() == 3).map(|c| {
                let v: Vec<u8> = c.iter().map(|x| (model::num(doc, x).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8).collect();
                format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2])
            });
            let id = model::text_of(doc, d, b"NM").unwrap_or_else(|| a.as_reference().map(|r| format!("{} {}", r.0, r.1)).unwrap_or_else(|_| format!("p{pi}-{i}")));
            out.push(AnnotInfo {
                page: pi,
                index: i,
                subtype,
                contents: model::text_of(doc, d, b"Contents").unwrap_or_default(),
                author: model::text_of(doc, d, b"T").unwrap_or_default(),
                modified: model::text_of(doc, d, b"M").unwrap_or_default(),
                rect: d.get(b"Rect").ok().and_then(|r| model::rect_of(doc, r)).unwrap_or([0.0; 4]),
                color,
                id,
            });
        }
    }
    out
}

/// Remove the annotation at (page, index) and its popup.
pub fn delete(doc: &mut Document, page: usize, index: usize) -> R<()> {
    let pid = model::page_id(doc, page)?;
    let arr = model::annot_refs(doc, pid);
    let target = arr.get(index).ok_or("That comment is no longer there.")?.clone();
    let popup = model::deref(doc, &target).as_dict().ok().and_then(|d| d.get(b"Popup").ok()).and_then(|p| p.as_reference().ok());
    let annots = model::annots_mut(doc, pid)?;
    annots.remove(index);
    if let Some(p) = popup {
        annots.retain(|a| a.as_reference().ok() != Some(p));
    }
    if let Ok(id) = target.as_reference() {
        doc.objects.remove(&id);
    }
    model::sanitize_dangling(doc);
    Ok(())
}

/// Change a comment's text.
pub fn set_contents(doc: &mut Document, page: usize, index: usize, text: &str) -> R<()> {
    let pid = model::page_id(doc, page)?;
    let target = model::annot_refs(doc, pid).get(index).cloned().ok_or("That comment is no longer there.")?;
    let id = target.as_reference().map_err(|_| "That comment cannot be edited.")?;
    let d = doc.get_dictionary_mut(id).map_err(|e| e.to_string())?;
    d.set("Contents", model::text_obj(text));
    d.set("M", Object::string_literal(model::pdf_date_now()));
    Ok(())
}

pub fn b64_decode(s: &str) -> R<Vec<u8>> {
    // Small standard-alphabet decoder (data: URLs allowed), so the core needs no extra crate.
    let s = s.trim();
    let s = s.split_once("base64,").map(|(_, b)| b).unwrap_or(s);
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return Err("Bad image data.".into()),
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_helpers() {
        assert_eq!(lit(b"a(b)c\\"), "(a\\(b\\)c\\\\)");
        assert_eq!(winansi("é€ॐš"), vec![0xe9, 0x80, b'?', 0x9a]);
        let lines = wrap("one two three four five six seven", 10.0, 60.0);
        assert!(lines.len() > 1 && lines.iter().all(|l| !l.is_empty()));
        assert_eq!(b64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(b64_decode("data:image/png;base64,aGk=").unwrap(), b"hi");
        assert!(b64_decode("**").is_err());
    }
}
