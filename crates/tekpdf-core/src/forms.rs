//! AcroForm fields: read them, fill them (with fresh appearance streams so every viewer shows
//! the value), and flatten a copy so values become ordinary page content.
//! XFA forms are detected and reported, never run.
use std::collections::{HashMap, HashSet};

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::Serialize;

use crate::annots::{self, helv_font, lit, winansi, Rect};
use crate::model::{self, n, R};

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub page: usize,
    pub rect: Rect,
    /// For check boxes and radio buttons: the "on" state this widget stands for.
    pub on_state: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: String,
    /// "text" | "checkbox" | "radio" | "combo" | "list" | "button" | "signature"
    pub kind: String,
    pub value: String,
    pub options: Vec<Choice>,
    pub read_only: bool,
    pub required: bool,
    pub multiline: bool,
    pub password: bool,
    pub editable: bool,
    pub max_len: Option<i64>,
    pub widgets: Vec<Widget>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormInfo {
    pub fields: Vec<Field>,
    /// The form also carries XFA, which TekPDF never runs.
    pub xfa: bool,
    /// At least one digital signature is present (editing will invalidate it).
    pub signed: bool,
}

const FF_READONLY: i64 = 1;
const FF_REQUIRED: i64 = 2;
const FF_MULTILINE: i64 = 1 << 12;
const FF_PASSWORD: i64 = 1 << 13;
const FF_RADIO: i64 = 1 << 15;
const FF_PUSH: i64 = 1 << 16;
const FF_COMBO: i64 = 1 << 17;
const FF_EDIT: i64 = 1 << 18;

#[derive(Clone, Default)]
struct Inh {
    ft: Option<String>,
    ff: i64,
    da: Option<String>,
    q: i64,
}

struct Raw {
    name: String,
    id: ObjectId,
    widgets: Vec<ObjectId>,
    inh: Inh,
}

fn acroform(doc: &Document) -> Option<&Dictionary> {
    doc.catalog().ok().and_then(|c| model::dict_get(doc, c, b"AcroForm")).and_then(|o| o.as_dict().ok())
}

pub fn has_xfa(doc: &Document) -> bool {
    acroform(doc).map(|a| a.has(b"XFA")).unwrap_or(false)
}

fn is_widget(d: &Dictionary) -> bool {
    d.get(b"Subtype").ok().and_then(|s| s.as_name().ok()) == Some(b"Widget".as_slice())
}

fn collect(doc: &Document, id: ObjectId, parent: &str, inh: &Inh, depth: u32, seen: &mut HashSet<ObjectId>, out: &mut Vec<Raw>) {
    if depth > 32 || !seen.insert(id) {
        return;
    }
    let Ok(d) = doc.get_dictionary(id) else { return };
    let mut inh = inh.clone();
    if let Some(ft) = model::name_of(doc, d, b"FT") {
        inh.ft = Some(ft);
    }
    if let Some(ff) = model::dict_get(doc, d, b"Ff").and_then(|o| o.as_i64().ok()) {
        inh.ff = ff;
    }
    if let Some(da) = model::text_of(doc, d, b"DA") {
        inh.da = Some(da);
    }
    if let Some(q) = model::dict_get(doc, d, b"Q").and_then(|o| o.as_i64().ok()) {
        inh.q = q;
    }
    let partial = model::text_of(doc, d, b"T");
    let name = match (&partial, parent.is_empty()) {
        (Some(t), true) => t.clone(),
        (Some(t), false) => format!("{parent}.{t}"),
        (None, _) => parent.to_string(),
    };
    let kids: Vec<ObjectId> = model::dict_get(doc, d, b"Kids").and_then(|k| k.as_array().ok()).map(|a| a.iter().filter_map(|k| k.as_reference().ok()).collect()).unwrap_or_default();
    let child_fields: Vec<ObjectId> = kids.iter().copied().filter(|k| doc.get_dictionary(*k).map(|kd| kd.has(b"T") || !is_widget(kd)).unwrap_or(false)).collect();
    if !child_fields.is_empty() {
        for k in child_fields {
            collect(doc, k, &name, &inh, depth + 1, seen, out);
        }
        return;
    }
    let widgets = if kids.is_empty() { if is_widget(d) { vec![id] } else { vec![] } } else { kids };
    if partial.is_some() || !widgets.is_empty() {
        out.push(Raw { name, id, widgets, inh });
    }
}

fn raw_fields(doc: &Document) -> Vec<Raw> {
    let mut out = vec![];
    let Some(af) = acroform(doc) else { return out };
    let mut inh = Inh { da: model::text_of(doc, af, b"DA"), ..Default::default() };
    if let Some(q) = model::dict_get(doc, af, b"Q").and_then(|o| o.as_i64().ok()) {
        inh.q = q;
    }
    let mut seen = HashSet::new();
    for f in model::dict_get(doc, af, b"Fields").and_then(|o| o.as_array().ok()).cloned().unwrap_or_default() {
        if let Ok(id) = f.as_reference() {
            collect(doc, id, "", &inh, 0, &mut seen, &mut out);
        }
    }
    out
}

fn kind_of(inh: &Inh) -> &'static str {
    match inh.ft.as_deref() {
        Some("Tx") => "text",
        Some("Btn") if inh.ff & FF_PUSH != 0 => "button",
        Some("Btn") if inh.ff & FF_RADIO != 0 => "radio",
        Some("Btn") => "checkbox",
        Some("Ch") if inh.ff & FF_COMBO != 0 => "combo",
        Some("Ch") => "list",
        Some("Sig") => "signature",
        _ => "text",
    }
}

/// The non-Off appearance state names of a check box or radio widget.
fn on_states(doc: &Document, widget: ObjectId) -> Vec<String> {
    let Ok(d) = doc.get_dictionary(widget) else { return vec![] };
    let n = model::dict_get(doc, d, b"AP").and_then(|ap| ap.as_dict().ok()).and_then(|ap| model::dict_get(doc, ap, b"N")).and_then(|n| n.as_dict().ok());
    n.map(|n| n.iter().map(|(k, _)| String::from_utf8_lossy(k).into_owned()).filter(|k| k != "Off").collect()).unwrap_or_default()
}

/// The field's value, looking up the parent chain like viewers do.
fn value_of(doc: &Document, id: ObjectId) -> Option<Object> {
    let mut cur = id;
    for _ in 0..32 {
        let d = doc.get_dictionary(cur).ok()?;
        if let Some(v) = model::dict_get(doc, d, b"V") {
            return Some(v.clone());
        }
        cur = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn obj_to_string(o: &Object) -> String {
    match o {
        Object::Name(n) => String::from_utf8_lossy(n).into_owned(),
        Object::String(s, _) => model::decode_text(s),
        Object::Array(a) => a.first().map(obj_to_string).unwrap_or_default(),
        _ => String::new(),
    }
}

pub fn read(doc: &Document) -> FormInfo {
    let pages = model::annot_page_map(doc);
    let mut fields = vec![];
    let mut signed = false;
    for r in raw_fields(doc) {
        let kind = kind_of(&r.inh);
        let d = doc.get_dictionary(r.id).ok();
        let value = value_of(doc, r.id).map(|v| obj_to_string(&v)).unwrap_or_default();
        if kind == "signature" && value_of(doc, r.id).is_some() {
            signed = true;
        }
        let options = d.and_then(|d| model::dict_get(doc, d, b"Opt")).and_then(|o| o.as_array().ok()).map(|a| {
            a.iter().map(|o| match model::deref(doc, o) {
                Object::Array(p) if p.len() >= 2 => Choice { value: obj_to_string(model::deref(doc, &p[0])), label: obj_to_string(model::deref(doc, &p[1])) },
                other => { let s = obj_to_string(other); Choice { value: s.clone(), label: s } }
            }).collect()
        }).unwrap_or_default();
        let widgets = r.widgets.iter().filter_map(|w| {
            let wd = doc.get_dictionary(*w).ok()?;
            let rect = wd.get(b"Rect").ok().and_then(|x| model::rect_of(doc, x))?;
            let page = pages.get(w).copied().or_else(|| wd.get(b"P").ok().and_then(|p| p.as_reference().ok()).and_then(|p| model::page_index_map(doc).get(&p).copied()))?;
            let on_state = if kind == "checkbox" || kind == "radio" { on_states(doc, *w).into_iter().next() } else { None };
            Some(Widget { page, rect, on_state })
        }).collect();
        fields.push(Field {
            name: r.name,
            kind: kind.into(),
            value,
            options,
            read_only: r.inh.ff & FF_READONLY != 0,
            required: r.inh.ff & FF_REQUIRED != 0,
            multiline: r.inh.ff & FF_MULTILINE != 0,
            password: r.inh.ff & FF_PASSWORD != 0,
            editable: r.inh.ff & FF_EDIT != 0,
            max_len: d.and_then(|d| model::dict_get(doc, d, b"MaxLen")).and_then(|o| o.as_i64().ok()),
            widgets,
        });
    }
    FormInfo { fields, xfa: has_xfa(doc), signed }
}

/// "/Helv 12 Tf 0 g" -> ("Helv", 12, "0 g").
pub fn parse_da(da: &str) -> (String, f64, String) {
    let toks: Vec<&str> = da.split_whitespace().collect();
    let mut font = "Helv".to_string();
    let mut size = 0.0;
    let mut rest = vec![];
    let mut i = 0;
    while i < toks.len() {
        if i + 2 < toks.len() && toks[i].starts_with('/') && toks[i + 2] == "Tf" {
            font = toks[i][1..].to_string();
            size = toks[i + 1].parse().unwrap_or(0.0);
            i += 3;
            continue;
        }
        rest.push(toks[i]);
        i += 1;
    }
    let colour = rest.join(" ");
    (font, size, if colour.is_empty() { "0 g".into() } else { colour })
}

/// Make sure the AcroForm /DR has a font called `name` (adding Helvetica as Helv if not)
/// and return (name, font object) for the appearance's resources.
fn ensure_font(doc: &mut Document, name: &str) -> R<(String, Object)> {
    let af = model::acroform_id(doc).ok_or("This PDF has no form.")?;
    let dr = doc.get_dictionary(af).ok().and_then(|d| model::dict_get(doc, d, b"DR")).and_then(|o| o.as_dict().ok()).cloned().unwrap_or_default();
    let fonts = model::dict_get(doc, &dr, b"Font").and_then(|o| o.as_dict().ok()).cloned().unwrap_or_default();
    if let Ok(f) = fonts.get(name.as_bytes()) {
        return Ok((name.to_string(), f.clone()));
    }
    if let Ok(f) = fonts.get(b"Helv") {
        return Ok(("Helv".into(), f.clone()));
    }
    let fid = doc.add_object(Object::Dictionary(helv_font()));
    let mut fonts = fonts;
    fonts.set("Helv", Object::Reference(fid));
    let mut dr = dr;
    dr.set("Font", Object::Dictionary(fonts));
    doc.get_dictionary_mut(af).map_err(|e| e.to_string())?.set("DR", Object::Dictionary(dr));
    Ok(("Helv".into(), Object::Reference(fid)))
}

fn text_appearance(doc: &mut Document, widget: ObjectId, text: &str, inh: &Inh, multiline: bool, password: bool) -> R<()> {
    let rect = doc.get_dictionary(widget).ok().and_then(|d| d.get(b"Rect").ok().and_then(|r| model::rect_of(doc, r))).ok_or("A form field has no position.")?;
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    let (font, size, colour) = parse_da(inh.da.as_deref().unwrap_or("/Helv 0 Tf 0 g"));
    let (font, fobj) = ensure_font(doc, &font)?;
    let shown: String = if password { "*".repeat(text.chars().count()) } else { text.to_string() };
    let fs = if size > 0.0 { size } else if multiline { 10.0 } else { ((h - 4.0) * 0.72).clamp(4.0, 12.0) };
    let mut body = format!("/Tx BMC\nq 1 1 {} {} re W n\nBT /{font} {} Tf {colour} {} TL\n", n((w - 2.0).max(0.0)), n((h - 2.0).max(0.0)), n(fs), n(fs * 1.15));
    let lines = if multiline { annots::wrap(&shown, fs, w - 4.0) } else { vec![shown.replace('\n', " ")] };
    let first_y = if multiline { h - 2.0 - fs * 0.9 } else { (h - fs * 0.72) / 2.0 };
    for (i, l) in lines.iter().enumerate() {
        let lw = annots::helv_width(l) * fs;
        let x = match inh.q { 1 => (w - lw) / 2.0, 2 => w - 2.0 - lw, _ => 2.0 }.max(2.0);
        let y = first_y - i as f64 * fs * 1.15;
        body += &format!("1 0 0 1 {} {} Tm {} Tj\n", n(x), n(y), lit(&winansi(l)));
    }
    body += "ET Q\nEMC\n";
    let mut fonts = Dictionary::new();
    fonts.set(font.as_bytes().to_vec(), fobj);
    let ap = annots::form_xobject(doc, [0.0, 0.0, w, h], body, dictionary! { "Font" => fonts });
    let wd = doc.get_dictionary_mut(widget).map_err(|e| e.to_string())?;
    wd.set("AP", dictionary! { "N" => Object::Reference(ap) });
    Ok(())
}

/// Give a check box widget a standard Yes/Off look when it has none.
fn ensure_check_appearance(doc: &mut Document, widget: ObjectId) -> R<()> {
    if !on_states(doc, widget).is_empty() {
        return Ok(());
    }
    let rect = doc.get_dictionary(widget).ok().and_then(|d| d.get(b"Rect").ok().and_then(|r| model::rect_of(doc, r))).ok_or("A form field has no position.")?;
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    let fs = (h.min(w) * 0.8).max(4.0);
    let res = dictionary! { "Font" => dictionary! { "ZaDb" => dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "ZapfDingbats" } } };
    let on = annots::form_xobject(doc, [0.0, 0.0, w, h], format!("q BT /ZaDb {} Tf 0 g {} {} Td (4) Tj ET Q\n", n(fs), n((w - fs * 0.8) / 2.0), n((h - fs * 0.7) / 2.0)), res);
    let off = annots::form_xobject(doc, [0.0, 0.0, w, h], String::new(), Dictionary::new());
    doc.get_dictionary_mut(widget).map_err(|e| e.to_string())?.set("AP", dictionary! { "N" => dictionary! { "Yes" => Object::Reference(on), "Off" => Object::Reference(off) } });
    Ok(())
}

/// Fill one field. Check boxes take their on-state name (often "Yes") or "Off"; radios take
/// the state of the button to select; text and lists take the text or option value.
pub fn set_value(doc: &mut Document, name: &str, value: &str) -> R<()> {
    let raws = raw_fields(doc);
    let r = raws.iter().find(|r| r.name == name).ok_or_else(|| format!("There is no field called \"{name}\"."))?;
    if r.inh.ff & FF_READONLY != 0 {
        return Err(format!("\"{name}\" is read-only."));
    }
    let kind = kind_of(&r.inh);
    match kind {
        "text" | "combo" | "list" => {
            if value.chars().count() > 100_000 {
                return Err("That is too much text for one field.".into());
            }
            if kind != "text" && r.inh.ff & FF_EDIT == 0 {
                let info = read(doc);
                let f = info.fields.iter().find(|f| f.name == name).unwrap();
                if !value.is_empty() && !f.options.iter().any(|o| o.value == value) {
                    return Err(format!("\"{value}\" is not one of the choices."));
                }
            }
            let max = doc.get_dictionary(r.id).ok().and_then(|d| model::dict_get(doc, d, b"MaxLen")).and_then(|o| o.as_i64().ok());
            let value: String = match max { Some(m) if m > 0 => value.chars().take(m as usize).collect(), _ => value.to_string() };
            doc.get_dictionary_mut(r.id).map_err(|e| e.to_string())?.set("V", model::text_obj(&value));
            let shown = if kind == "text" { value.clone() } else {
                let info = read(doc);
                info.fields.iter().find(|f| f.name == name).and_then(|f| f.options.iter().find(|o| o.value == value).map(|o| o.label.clone())).unwrap_or(value.clone())
            };
            for w in r.widgets.clone() {
                text_appearance(doc, w, &shown, &r.inh, r.inh.ff & FF_MULTILINE != 0 && kind == "text", r.inh.ff & FF_PASSWORD != 0)?;
            }
        }
        "checkbox" | "radio" => {
            for w in &r.widgets {
                if kind == "checkbox" {
                    ensure_check_appearance(doc, *w)?;
                }
            }
            let mut all_states: Vec<String> = r.widgets.iter().flat_map(|w| on_states(doc, *w)).collect();
            all_states.dedup();
            let v = if value.is_empty() || value == "Off" { "Off".to_string() } else if all_states.iter().any(|s| s == value) { value.to_string() } else if kind == "checkbox" && matches!(value, "true" | "on" | "yes" | "1") && !all_states.is_empty() { all_states[0].clone() } else {
                return Err(format!("\"{value}\" is not a choice for \"{name}\" (choices: {}).", all_states.join(", ")));
            };
            doc.get_dictionary_mut(r.id).map_err(|e| e.to_string())?.set("V", Object::Name(v.clone().into_bytes()));
            for w in r.widgets.clone() {
                let has = on_states(doc, w).contains(&v);
                doc.get_dictionary_mut(w).map_err(|e| e.to_string())?.set("AS", Object::Name(if has { v.clone().into_bytes() } else { b"Off".to_vec() }));
            }
        }
        "signature" => return Err("Digital signature fields are signed with a certificate, which comes in a later version. Use Add signature image for a visual signature.".into()),
        _ => return Err(format!("\"{name}\" is a button, not something to fill.")),
    }
    Ok(())
}

fn transform_bbox(b: Rect, m: [f64; 6]) -> Rect {
    let pts = [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]].map(|p| [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]);
    let xs = pts.map(|p| p[0]);
    let ys = pts.map(|p| p[1]);
    [xs.iter().cloned().fold(f64::MAX, f64::min), ys.iter().cloned().fold(f64::MAX, f64::min), xs.iter().cloned().fold(f64::MIN, f64::max), ys.iter().cloned().fold(f64::MIN, f64::max)]
}

/// The normal appearance stream an annotation shows right now.
fn current_appearance(doc: &Document, d: &Dictionary) -> Option<ObjectId> {
    let ap = model::dict_get(doc, d, b"AP")?.as_dict().ok()?;
    let n = ap.get(b"N").ok()?;
    if let Ok(id) = n.as_reference() {
        if doc.get_object(id).ok()?.as_stream().is_ok() {
            return Some(id);
        }
    }
    let states = model::deref(doc, n).as_dict().ok()?;
    let as_ = d.get(b"AS").ok().and_then(|a| a.as_name().ok())?;
    states.get(as_).ok()?.as_reference().ok()
}

/// Burn form fields and markup into the page content, then drop the form. Links stay.
/// Returns how many annotations were flattened.
pub fn flatten(doc: &mut Document) -> R<usize> {
    // Fields that hold a value but were never given a look (common in generated forms) get
    // one first, so the value is not lost when the form goes away.
    for r in raw_fields(doc) {
        let kind = kind_of(&r.inh);
        if !matches!(kind, "text" | "combo" | "list") {
            continue;
        }
        let value = value_of(doc, r.id).map(|v| obj_to_string(&v)).unwrap_or_default();
        if value.is_empty() {
            continue;
        }
        for w in r.widgets.clone() {
            let has_ap = doc.get_dictionary(w).map(|d| d.has(b"AP")).unwrap_or(true);
            if !has_ap {
                text_appearance(doc, w, &value, &r.inh, r.inh.ff & FF_MULTILINE != 0, r.inh.ff & FF_PASSWORD != 0)?;
            }
        }
    }
    let mut count = 0;
    for (pi, page) in model::page_ids(doc).into_iter().enumerate() {
        let annots = model::annot_refs(doc, page);
        if annots.is_empty() {
            continue;
        }
        let mut kept = vec![];
        let mut ops = String::new();
        let mut xobjs: Vec<(String, ObjectId)> = vec![];
        for a in annots {
            let Ok(d) = model::deref(doc, &a).as_dict().cloned() else { continue };
            let subtype = model::name_of(doc, &d, b"Subtype").unwrap_or_default();
            if subtype == "Link" {
                kept.push(a);
                continue;
            }
            if subtype == "Popup" {
                continue;
            }
            let flags = model::dict_get(doc, &d, b"F").and_then(|f| f.as_i64().ok()).unwrap_or(0);
            if flags & (2 | 32) != 0 {
                continue; // hidden or no-view: nothing to burn in
            }
            let Some(ap) = current_appearance(doc, &d) else {
                if subtype != "Widget" {
                    kept.push(a);
                }
                continue;
            };
            let Some(rect) = d.get(b"Rect").ok().and_then(|r| model::rect_of(doc, r)) else { continue };
            let sd = doc.get_object(ap).ok().and_then(|o| o.as_stream().ok()).map(|s| s.dict.clone()).unwrap_or_default();
            let Some(bbox) = sd.get(b"BBox").ok().and_then(|b| model::rect_of(doc, b)) else { continue };
            let m: [f64; 6] = model::dict_get(doc, &sd, b"Matrix").and_then(|m| m.as_array().ok()).filter(|m| m.len() == 6).map(|m| {
                let v: Vec<f64> = m.iter().map(|x| model::num(doc, x).unwrap_or(0.0)).collect();
                [v[0], v[1], v[2], v[3], v[4], v[5]]
            }).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            let tb = transform_bbox(bbox, m);
            let (bw, bh) = (tb[2] - tb[0], tb[3] - tb[1]);
            if bw <= 0.0 || bh <= 0.0 {
                continue;
            }
            let sx = (rect[2] - rect[0]) / bw;
            let sy = (rect[3] - rect[1]) / bh;
            let name = format!("TekFlat{pi}x{}", xobjs.len());
            ops += &format!("q {} 0 0 {} {} {} cm /{name} Do Q\n", n(sx), n(sy), n(rect[0] - tb[0] * sx), n(rect[1] - tb[1] * sy));
            xobjs.push((name, ap));
            count += 1;
        }
        if !xobjs.is_empty() {
            // Resources: a direct copy we can extend.
            let res = model::inherited_raw(doc, page, b"Resources").map(|r| model::deref(doc, &r).clone()).and_then(|r| r.as_dict().ok().cloned()).unwrap_or_default();
            let mut res = res;
            let mut xd = model::dict_get(doc, &res, b"XObject").and_then(|x| x.as_dict().ok()).cloned().unwrap_or_default();
            for (nm, id) in &xobjs {
                xd.set(nm.as_bytes().to_vec(), Object::Reference(*id));
            }
            res.set("XObject", Object::Dictionary(xd));
            let old: Vec<Object> = match doc.get_dictionary(page).ok().and_then(|d| d.get(b"Contents").ok()).cloned() {
                Some(Object::Reference(id)) => match doc.get_object(id) {
                    Ok(Object::Array(a)) => a.clone(),
                    _ => vec![Object::Reference(id)],
                },
                Some(Object::Array(a)) => a,
                _ => vec![],
            };
            let q = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), b"q\n".to_vec())));
            let mut tail = Stream::new(Dictionary::new(), format!("Q\n{ops}").into_bytes());
            let _ = tail.compress();
            let tail = doc.add_object(Object::Stream(tail));
            let mut contents = vec![Object::Reference(q)];
            contents.extend(old);
            contents.push(Object::Reference(tail));
            let pd = doc.get_dictionary_mut(page).map_err(|e| e.to_string())?;
            pd.set("Resources", Object::Dictionary(res));
            pd.set("Contents", Object::Array(contents));
        }
        doc.get_dictionary_mut(page).map_err(|e| e.to_string())?.set("Annots", Object::Array(kept));
    }
    if let Ok(cat) = doc.catalog_mut() {
        cat.remove(b"AcroForm");
    }
    model::sanitize_dangling(doc);
    doc.prune_objects();
    Ok(count)
}

/// Field name -> value, for quick checks.
pub fn values(doc: &Document) -> HashMap<String, String> {
    read(doc).fields.into_iter().map(|f| (f.name, f.value)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_appearance_strings_parse() {
        assert_eq!(parse_da("/Helv 12 Tf 0 g"), ("Helv".into(), 12.0, "0 g".into()));
        assert_eq!(parse_da("0 0 1 rg /F1 0 Tf"), ("F1".into(), 0.0, "0 0 1 rg".into()));
        assert_eq!(parse_da(""), ("Helv".into(), 0.0, "0 g".into()));
    }

    #[test]
    fn bbox_transform_handles_rotation() {
        let r = transform_bbox([0.0, 0.0, 10.0, 20.0], [0.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
        assert_eq!(r, [-20.0, 0.0, 0.0, 10.0]);
    }
}
