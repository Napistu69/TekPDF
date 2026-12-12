//! Write sample outputs (annotated, filled, flattened, merged) to a folder, for checking them
//! by eye in other PDF viewers: cargo run -p tekpdf-core --example dump_samples -- out-dir
use tekpdf_core::annots::{NewAnnot, Shape};
use tekpdf_core::session::Session;
use tekpdf_core::{diagnose, fixtures, pages};

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "samples".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session::new();
    let d = s.open_bytes("sample.pdf", None, fixtures::sample(2, false), None, false).unwrap();
    let sel = s.select_text(d.id, 0, [72.0, 695.0], [300.0, 695.0]).unwrap();
    let title = s.select_text(d.id, 0, [72.0, 725.0], [330.0, 725.0]).unwrap();
    let mk = |shape, color: &str, contents: &str| NewAnnot { page: 0, shape, color: color.into(), opacity: 1.0, author: "Napištu".into(), contents: contents.into() };
    let list = vec![
        mk(Shape::Highlight { rects: title.rects.clone() }, "#ffd400", "Highlighted title"),
        mk(Shape::Underline { rects: sel.rects.clone() }, "#1f6feb", "Underlined"),
        mk(Shape::StrikeOut { rects: vec![[72.0, 686.0, 140.0, 700.0]] }, "#e5573b", "Struck"),
        mk(Shape::Note { at: [560.0, 760.0] }, "#ffd400", "A sticky note"),
        mk(Shape::Ink { strokes: vec![vec![[100.0, 300.0], [130.0, 340.0], [160.0, 300.0], [190.0, 340.0], [220.0, 300.0]]], width: 2.5 }, "#00aa00", ""),
        mk(Shape::Rectangle { rect: [300.0, 200.0, 420.0, 270.0], width: 2.0 }, "#e5573b", "Box"),
        mk(Shape::Line { from: [100.0, 150.0], to: [260.0, 200.0], width: 2.0, arrow: true }, "#d9a441", "Arrow"),
        mk(Shape::Callout { rect: [330.0, 380.0, 540.0, 450.0], point: Some([250.0, 520.0]), font_size: 11.0 }, "#e5573b", "This callout box wraps its text across lines and points at something."),
        mk(Shape::Signature { rect: [380.0, 60.0, 560.0, 120.0], png_b64: diagnose::b64(&fixtures::signature_png(180, 60)) }, "#000000", ""),
    ];
    let mut info = d;
    for a in &list {
        info = s.add_annotation(info.id, a).unwrap();
    }
    std::fs::write(dir.join("annotated.pdf"), s.bytes(info.id).unwrap()).unwrap();
    let f = s.open_bytes("form.pdf", None, fixtures::form(false), None, false).unwrap();
    let mut fi = s.fill_field(f.id, "name", "Napištu (Weaver)").unwrap();
    fi = s.fill_field(fi.id, "agree", "Yes").unwrap();
    fi = s.fill_field(fi.id, "color", "Green").unwrap();
    fi = s.fill_field(fi.id, "size", "L").unwrap();
    fi = s.fill_field(fi.id, "notes", "A longer note that wraps over a few lines inside the multi-line field so we can see it.").unwrap();
    std::fs::write(dir.join("filled.pdf"), s.bytes(fi.id).unwrap()).unwrap();
    std::fs::write(dir.join("flattened.pdf"), s.flattened_copy(fi.id).unwrap().0).unwrap();
    std::fs::write(dir.join("merged.pdf"), pages::merge(&[("sample.pdf".into(), fixtures::sample(2, false)), ("form.pdf".into(), fixtures::form(false))]).unwrap()).unwrap();
    std::fs::write(dir.join("hostile.pdf"), fixtures::sample(2, true)).unwrap();
    std::fs::write(dir.join("form-xfa.pdf"), fixtures::form(true)).unwrap();
    std::fs::write(dir.join("rotated.pdf"), fixtures::rotated()).unwrap();
    for (name, file) in [("pdfium-annotated.png", "annotated.pdf"), ("pdfium-filled.png", "filled.pdf"), ("pdfium-rotated.png", "rotated.pdf")] {
        let d = s.open_path(&dir.join(file), None).unwrap();
        let (w, h) = d.pages[0].shown();
        let (w, h) = ((w * 0.8) as u32, (h * 0.8) as u32);
        let px = s.render(d.id, 0, w, h, "normal").unwrap();
        let f = std::fs::File::create(dir.join(name)).unwrap();
        let mut enc = png::Encoder::new(f, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&px[8..]).unwrap();
    }
    println!("wrote samples to {}", dir.display());
}
