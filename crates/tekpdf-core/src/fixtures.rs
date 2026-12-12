//! Small PDFs built from scratch for tests and for "TekPDF --diagnose". Nothing here is read
//! from disk, so the self-test works anywhere.
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};

use crate::annots::{helv_font, lit};
use crate::model;

fn s(t: &str) -> Object {
    Object::String(t.as_bytes().to_vec(), StringFormat::Literal)
}

fn new_doc() -> (Document, ObjectId, ObjectId) {
    let mut doc = Document::with_version("1.7");
    let pages = doc.new_object_id();
    let font = doc.add_object(Object::Dictionary(helv_font()));
    (doc, pages, font)
}

fn page_with(doc: &mut Document, pages: ObjectId, font: ObjectId, media: [f64; 4], content: String) -> ObjectId {
    let c = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));
    doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages),
        "MediaBox" => model::rect_obj(media),
        "Contents" => Object::Reference(c),
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => Object::Reference(font) } },
    }))
}

fn finish(mut doc: Document, pages: ObjectId, kids: &[ObjectId], extra: Dictionary) -> Vec<u8> {
    doc.objects.insert(pages, Object::Dictionary(dictionary! {
        "Type" => "Pages",
        "Kids" => kids.iter().map(|k| Object::Reference(*k)).collect::<Vec<_>>(),
        "Count" => kids.len() as i64,
    }));
    let mut cat = dictionary! { "Type" => "Catalog", "Pages" => Object::Reference(pages) };
    cat.extend(&extra);
    let cat = doc.add_object(Object::Dictionary(cat));
    doc.trailer.set("Root", Object::Reference(cat));
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("fixture save");
    out
}

pub const SAMPLE_LINE: &str = "The quick brown fox jumps over the lazy dog.";
/// Black marker square near the top-right corner of every sample page (PDF points).
pub const MARKER: [f64; 4] = [500.0, 700.0, 540.0, 740.0];

fn link(doc: &mut Document, rect: [f64; 4], action: Dictionary) -> Object {
    Object::Reference(doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Annot", "Subtype" => "Link", "Rect" => model::rect_obj(rect), "Border" => vec![0.into(), 0.into(), 0.into()], "A" => action,
    })))
}

/// A Letter-size document: a heading, the sample line, and a marker square on each page,
/// "Ember" on page 2 only, an outline with one entry per page, and on page 1 a web link
/// plus an internal link to page 2. With `hostile`, page 1 also carries Launch, GoToR,
/// SubmitForm and JavaScript links, a javascript: URI, and a script that runs on open.
pub fn sample(pages: usize, hostile: bool) -> Vec<u8> {
    let (mut doc, pages_id, font) = new_doc();
    let mut kids = vec![];
    for i in 1..=pages {
        let extra = if i == 2 { "BT /F1 12 Tf 72 660 Td (Ember lives on page two.) Tj ET\n" } else { "" };
        let content = format!(
            "BT /F1 24 Tf 72 720 Td {} Tj ET\nBT /F1 12 Tf 72 690 Td {} Tj ET\n{extra}0 0 0 rg {} {} 40 40 re f\n",
            lit(format!("TekPDF test page {i}").as_bytes()), lit(SAMPLE_LINE.as_bytes()), MARKER[0], MARKER[1]
        );
        kids.push(page_with(&mut doc, pages_id, font, [0.0, 0.0, 612.0, 792.0], content));
    }
    let mut annots = vec![link(&mut doc, [72.0, 600.0, 200.0, 620.0], dictionary! { "S" => "URI", "URI" => s("https://overseer.ae") })];
    if pages > 1 {
        annots.push(link(&mut doc, [72.0, 570.0, 200.0, 590.0], dictionary! { "S" => "GoTo", "D" => vec![Object::Reference(kids[1]), "Fit".into()] }));
    }
    let mut extra = Dictionary::new();
    if hostile {
        annots.push(link(&mut doc, [72.0, 540.0, 200.0, 560.0], dictionary! { "S" => "Launch", "F" => s("C:\\Windows\\System32\\calc.exe") }));
        annots.push(link(&mut doc, [72.0, 510.0, 200.0, 530.0], dictionary! { "S" => "GoToR", "F" => s("other.pdf"), "D" => vec![0.into(), "Fit".into()] }));
        annots.push(link(&mut doc, [72.0, 480.0, 200.0, 500.0], dictionary! { "S" => "SubmitForm", "F" => dictionary! { "FS" => "URL", "F" => s("https://collector.example/submit") } }));
        annots.push(link(&mut doc, [72.0, 450.0, 200.0, 470.0], dictionary! { "S" => "JavaScript", "JS" => s("app.alert('hi')") }));
        annots.push(link(&mut doc, [72.0, 420.0, 200.0, 440.0], dictionary! { "S" => "URI", "URI" => s("javascript:alert(1)") }));
        extra.set("OpenAction", dictionary! { "S" => "JavaScript", "JS" => s("app.launchURL('https://tracker.example')") });
    }
    doc.get_dictionary_mut(kids[0]).unwrap().set("Annots", annots);
    // Outline: one entry per page.
    let outlines = doc.new_object_id();
    let items: Vec<ObjectId> = (0..pages).map(|_| doc.new_object_id()).collect();
    for (i, id) in items.iter().enumerate() {
        let mut d = dictionary! { "Title" => s(&format!("Chapter {}", i + 1)), "Parent" => Object::Reference(outlines), "Dest" => vec![Object::Reference(kids[i]), "Fit".into()] };
        if i > 0 { d.set("Prev", Object::Reference(items[i - 1])); }
        if i + 1 < items.len() { d.set("Next", Object::Reference(items[i + 1])); }
        doc.objects.insert(*id, Object::Dictionary(d));
    }
    doc.objects.insert(outlines, Object::Dictionary(dictionary! { "Type" => "Outlines", "First" => Object::Reference(items[0]), "Last" => Object::Reference(*items.last().unwrap()), "Count" => pages as i64 }));
    extra.set("Outlines", Object::Reference(outlines));
    finish(doc, pages_id, &kids, extra)
}

/// One landscape page (600 x 400 pt) shown rotated 90 degrees, with a black square at the
/// page's own lower-left corner, which appears at the top-left once rotated.
pub fn rotated() -> Vec<u8> {
    let (mut doc, pages_id, font) = new_doc();
    let p = page_with(&mut doc, pages_id, font, [0.0, 0.0, 600.0, 400.0], "0 0 0 rg 0 0 50 50 re f\nBT /F1 18 Tf 100 300 Td (Rotated page) Tj ET\n".into());
    doc.get_dictionary_mut(p).unwrap().set("Rotate", 90);
    finish(doc, pages_id, &[p], Dictionary::new())
}

fn appearance(doc: &mut Document, w: f64, h: f64, body: &str) -> Object {
    Object::Reference(doc.add_object(Object::Stream(Stream::new(dictionary! {
        "Type" => "XObject", "Subtype" => "Form", "BBox" => model::rect_obj([0.0, 0.0, w, h]),
        "Resources" => dictionary! { "Font" => dictionary! { "ZaDb" => dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "ZapfDingbats" } } },
    }, body.as_bytes().to_vec()))))
}

/// A one-page AcroForm: text "name", check box "agree", radio "color" (Red/Green), combo
/// "size" (S/M/L, with labels), multiline "notes", read-only "fixed", and nested
/// "person.first". With `xfa` the form also carries an XFA packet.
pub fn form(xfa: bool) -> Vec<u8> {
    let (mut doc, pages_id, font) = new_doc();
    let page = page_with(&mut doc, pages_id, font, [0.0, 0.0, 612.0, 792.0], "BT /F1 14 Tf 72 740 Td (TekPDF form test) Tj ET\n".into());
    let w = |doc: &mut Document, extra: Dictionary, rect: [f64; 4]| -> ObjectId {
        let mut d = dictionary! { "Type" => "Annot", "Subtype" => "Widget", "Rect" => model::rect_obj(rect), "P" => Object::Reference(page), "F" => 4 };
        d.extend(&extra);
        doc.add_object(Object::Dictionary(d))
    };
    let name = w(&mut doc, dictionary! { "FT" => "Tx", "T" => s("name"), "DA" => s("/Helv 12 Tf 0 g") }, [100.0, 700.0, 300.0, 720.0]);
    let on = appearance(&mut doc, 14.0, 14.0, "BT /ZaDb 12 Tf 1 2 Td (4) Tj ET");
    let off = appearance(&mut doc, 14.0, 14.0, "");
    let agree = w(&mut doc, dictionary! { "FT" => "Btn", "T" => s("agree"), "V" => "Off", "AS" => "Off", "AP" => dictionary! { "N" => dictionary! { "Yes" => on.clone(), "Off" => off.clone() } } }, [100.0, 660.0, 114.0, 674.0]);
    let color = doc.new_object_id();
    let red = w(&mut doc, dictionary! { "Parent" => Object::Reference(color), "AS" => "Off", "AP" => dictionary! { "N" => dictionary! { "Red" => on.clone(), "Off" => off.clone() } } }, [100.0, 620.0, 114.0, 634.0]);
    let green = w(&mut doc, dictionary! { "Parent" => Object::Reference(color), "AS" => "Off", "AP" => dictionary! { "N" => dictionary! { "Green" => on.clone(), "Off" => off.clone() } } }, [140.0, 620.0, 154.0, 634.0]);
    doc.objects.insert(color, Object::Dictionary(dictionary! { "FT" => "Btn", "T" => s("color"), "Ff" => (1i64 << 15) | (1 << 14), "V" => "Off", "Kids" => vec![Object::Reference(red), Object::Reference(green)] }));
    let size = w(&mut doc, dictionary! { "FT" => "Ch", "T" => s("size"), "Ff" => 1i64 << 17, "DA" => s("/Helv 10 Tf 0 g"),
        "Opt" => vec![Object::Array(vec![s("S"), s("Small")]), Object::Array(vec![s("M"), s("Medium")]), Object::Array(vec![s("L"), s("Large")])] }, [100.0, 580.0, 200.0, 596.0]);
    let notes = w(&mut doc, dictionary! { "FT" => "Tx", "T" => s("notes"), "Ff" => 1i64 << 12, "DA" => s("/Helv 0 Tf 0 g") }, [100.0, 480.0, 400.0, 560.0]);
    let fixed = w(&mut doc, dictionary! { "FT" => "Tx", "T" => s("fixed"), "Ff" => 1, "V" => s("Locked") }, [100.0, 440.0, 300.0, 460.0]);
    let person = doc.new_object_id();
    let first = w(&mut doc, dictionary! { "FT" => "Tx", "T" => s("first"), "Parent" => Object::Reference(person) }, [100.0, 400.0, 300.0, 420.0]);
    doc.objects.insert(person, Object::Dictionary(dictionary! { "T" => s("person"), "Kids" => vec![Object::Reference(first)] }));
    let widgets = [name, agree, red, green, size, notes, fixed, first];
    doc.get_dictionary_mut(page).unwrap().set("Annots", widgets.iter().map(|x| Object::Reference(*x)).collect::<Vec<_>>());
    let mut af = dictionary! {
        "Fields" => [name, agree, color, size, notes, fixed, person].iter().map(|x| Object::Reference(*x)).collect::<Vec<_>>(),
        "DA" => s("/Helv 0 Tf 0 g"),
        "DR" => dictionary! { "Font" => dictionary! { "Helv" => Object::Reference(font) } },
    };
    if xfa {
        let packet = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), b"<xdp:xdp xmlns:xdp=\"http://ns.adobe.com/xdp/\"></xdp:xdp>".to_vec())));
        af.set("XFA", Object::Reference(packet));
    }
    finish(doc, pages_id, &[page], dictionary! { "AcroForm" => af })
}

/// A tiny opaque PNG (w x h, a dark stroke on transparent white) for signature tests.
pub fn signature_png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        let mut data = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let on = (y as i64 - (h as i64) / 2).abs() <= 1 || x == y;
                let i = ((y * w + x) * 4) as usize;
                data[i..i + 4].copy_from_slice(if on { &[20, 20, 60, 255] } else { &[255, 255, 255, 0] });
            }
        }
        wr.write_image_data(&data).unwrap();
    }
    out
}
