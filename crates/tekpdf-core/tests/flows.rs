//! End-to-end flows on self-made PDFs. Every PDF TekPDF writes is also run through
//! "qpdf --check" (an independent, Apache-2.0 PDF checker). Set TEKPDF_REQUIRE_QPDF=1 (CI does)
//! to make a missing qpdf a failure instead of a skipped check.
use std::process::Command;

use tekpdf_core::annots::{NewAnnot, Shape};
use tekpdf_core::session::{self, Session};
use tekpdf_core::{diagnose, fixtures, forms, model, pages, security};

fn qpdf_check(name: &str, bytes: &[u8]) {
    let have = Command::new("qpdf").arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
    if !have {
        let required = std::env::var("TEKPDF_REQUIRE_QPDF").map(|v| !v.trim().is_empty()).unwrap_or(false);
        assert!(!required, "qpdf is required (TEKPDF_REQUIRE_QPDF is set) but was not found");
        eprintln!("qpdf not installed; skipping structural check for {name}");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join(format!("{name}.pdf"));
    std::fs::write(&p, bytes).unwrap();
    let out = Command::new("qpdf").arg("--check").arg(&p).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.code() == Some(0), "qpdf --check failed for {name} (exit {:?}):\n{text}", out.status.code());
    assert!(text.contains("No syntax or stream encoding errors"), "qpdf did not confirm {name}:\n{text}");
}

fn note(page: usize, shape: Shape) -> NewAnnot {
    NewAnnot { page, shape, color: "#ffd400".into(), opacity: 1.0, author: "Tester".into(), contents: "Note text".into() }
}

#[test]
fn fixtures_are_valid_pdfs() {
    qpdf_check("sample", &fixtures::sample(3, false));
    qpdf_check("hostile", &fixtures::sample(2, true));
    qpdf_check("rotated", &fixtures::rotated());
    qpdf_check("form", &fixtures::form(false));
    qpdf_check("xfa", &fixtures::form(true));
}

#[test]
fn renders_at_the_requested_size_with_rotation_and_modes() {
    diagnose::render_check().unwrap();
}

#[test]
fn search_selection_and_outline() {
    diagnose::search_check().unwrap();
    let mut s = Session::new();
    let d = s.open_bytes("s.pdf", None, fixtures::sample(3, false), None, false).unwrap();
    assert_eq!(s.search(d.id, "FOX", true, false).unwrap().len(), 0, "match case");
    assert_eq!(s.search(d.id, "fo", false, true).unwrap().len(), 0, "whole word");
    assert_eq!(s.search(d.id, "   ", false, false).unwrap().len(), 0);
    let hits = s.search(d.id, "quick brown", false, false).unwrap();
    assert_eq!(hits.len(), 3);
    assert!(hits[0].context.contains("quick brown fox"), "context: {}", hits[0].context);
}

#[test]
fn every_annotation_kind_is_valid_and_listed() {
    diagnose::annots_check().unwrap();
    let mut s = Session::new();
    let d = s.open_bytes("a.pdf", None, fixtures::sample(2, false), None, false).unwrap();
    let sel = s.select_text(d.id, 1, [72.0, 725.0], [400.0, 725.0]).unwrap();
    assert!(sel.text.contains("TekPDF test page 2"), "{}", sel.text);
    let mut info = s.add_annotation(d.id, &note(1, Shape::Highlight { rects: sel.rects.clone() })).unwrap();
    info = s.add_annotation(info.id, &note(1, Shape::Note { at: [500.0, 500.0] })).unwrap();
    info = s.add_annotation(info.id, &note(1, Shape::Callout { rect: [300.0, 300.0, 500.0, 380.0], point: Some([150.0, 450.0]), font_size: 12.0 })).unwrap();
    info = s.add_annotation(info.id, &note(0, Shape::Signature { rect: [100.0, 100.0, 250.0, 160.0], png_b64: diagnose::b64(&fixtures::signature_png(90, 30)) })).unwrap();
    assert_eq!(info.annotations.len(), 4);
    let hl = info.annotations.iter().find(|a| a.subtype == "Highlight").unwrap();
    assert_eq!((hl.page, hl.author.as_str(), hl.contents.as_str(), hl.color.as_deref()), (1, "Tester", "Note text", Some("#ffd400")));
    info = s.set_annotation_text(info.id, hl.page, hl.index, "Edited ✓").unwrap();
    assert!(info.annotations.iter().any(|a| a.contents == "Edited ✓"));
    let bytes = s.bytes(info.id).unwrap().to_vec();
    qpdf_check("annotated", &bytes);
    // Highlight quads: TL, TR, BL, BR of each line box.
    let doc = model::load(&bytes).unwrap();
    let q = doc.objects.values().filter_map(|o| o.as_dict().ok()).find(|d| d.get(b"Subtype").ok().and_then(|x| x.as_name().ok()) == Some(b"Highlight".as_slice())).unwrap().get(b"QuadPoints").unwrap().as_array().unwrap().len();
    assert_eq!(q, sel.rects.len() * 8);
    // Bad input is refused, not written.
    assert!(s.add_annotation(info.id, &note(0, Shape::Highlight { rects: vec![] })).is_err());
    assert!(s.add_annotation(info.id, &note(9, Shape::Note { at: [1.0, 1.0] })).is_err());
    assert!(s.add_annotation(info.id, &note(0, Shape::Note { at: [f64::NAN, 1.0] })).is_err());
    assert!(s.add_annotation(info.id, &note(0, Shape::Signature { rect: [0.0, 0.0, 50.0, 50.0], png_b64: "bm90IGEgcG5n".into() })).is_err());
}

#[test]
fn forms_fill_flatten_and_xfa() {
    diagnose::forms_check().unwrap();
    let mut s = Session::new();
    let d = s.open_bytes("f.pdf", None, fixtures::form(false), None, false).unwrap();
    let kinds: Vec<(&str, &str)> = d.form.fields.iter().map(|f| (f.name.as_str(), f.kind.as_str())).collect();
    for want in [("name", "text"), ("agree", "checkbox"), ("color", "radio"), ("size", "combo"), ("notes", "text"), ("fixed", "text"), ("person.first", "text")] {
        assert!(kinds.contains(&want), "{want:?} missing from {kinds:?}");
    }
    let color = d.form.fields.iter().find(|f| f.name == "color").unwrap();
    assert_eq!(color.widgets.len(), 2);
    assert_eq!(color.widgets[1].on_state.as_deref(), Some("Green"));
    let size = d.form.fields.iter().find(|f| f.name == "size").unwrap();
    assert_eq!(size.options[1].label, "Medium");
    assert!(d.form.fields.iter().find(|f| f.name == "notes").unwrap().multiline);
    let mut info = s.fill_field(d.id, "notes", "A long note that has to wrap across more than one line inside the box, ( with parens ) and é.").unwrap();
    info = s.fill_field(info.id, "agree", "Yes").unwrap();
    info = s.fill_field(info.id, "agree", "Off").unwrap();
    info = s.fill_field(info.id, "color", "Red").unwrap();
    assert_eq!(info.form.fields.iter().find(|f| f.name == "color").unwrap().value, "Red");
    assert!(s.fill_field(info.id, "color", "Blue").is_err());
    assert!(s.fill_field(info.id, "nope", "x").is_err());
    let filled = s.bytes(info.id).unwrap().to_vec();
    qpdf_check("filled", &filled);
    // Radio widgets: only the chosen one is on.
    let doc = model::load(&filled).unwrap();
    let states: Vec<String> = doc.objects.values().filter_map(|o| o.as_dict().ok()).filter_map(|d| d.get(b"AS").ok().and_then(|a| a.as_name().ok()).map(|a| String::from_utf8_lossy(a).into_owned())).collect();
    assert_eq!(states.iter().filter(|s| *s == "Red").count(), 1);
    let (flat, n) = s.flattened_copy(info.id).unwrap();
    qpdf_check("flattened", &flat);
    assert!(n >= 5, "flattened {n}");
    let fd = model::load(&flat).unwrap();
    assert!(forms::read(&fd).fields.is_empty());
    assert!(fd.catalog().unwrap().get(b"AcroForm").is_err());
    // The flattened copy still shows the value.
    let mut s2 = Session::new();
    let f2 = s2.open_bytes("flat.pdf", None, flat, None, false).unwrap();
    assert!(s2.page_text(f2.id, 0).unwrap().contains("TekPDF form test"));
    let x = s.open_bytes("x.pdf", None, fixtures::form(true), None, false).unwrap();
    assert!(x.form.xfa);
}

#[test]
fn page_tools_write_valid_pdfs() {
    diagnose::pages_check().unwrap();
    let b = fixtures::sample(6, false);
    let out = [
        ("rotated90", pages::rotate(&b, &[0], 90).unwrap()),
        ("rotated-ccw", pages::rotate(&b, &[1, 2], -90).unwrap()),
        ("rotated180", pages::rotate(&b, &[3], 180).unwrap()),
        ("deleted", pages::delete(&b, &[1, 4]).unwrap()),
        ("reordered", pages::reorder(&b, &[5, 0, 1, 2, 3, 4]).unwrap()),
        ("extracted", pages::extract(&b, &[2, 0]).unwrap()),
        ("merged", pages::merge(&[("one.pdf".into(), b.clone()), ("two.pdf".into(), fixtures::sample(2, true)), ("form.pdf".into(), fixtures::form(false))]).unwrap()),
    ];
    for (name, bytes) in &out {
        qpdf_check(name, bytes);
    }
    let g = model::page_geoms(&model::load(&out[1].1).unwrap());
    assert_eq!((g[1].rotate, g[2].rotate), (270, 270));
    // Deleting page 2 also drops the outline's link to it and the GoTo link target.
    let del = model::load(&out[3].1).unwrap();
    assert_eq!(del.get_pages().len(), 4);
    // Extract keeps the given order.
    let mut s = Session::new();
    let e = s.open_bytes("e.pdf", None, out[5].1.clone(), None, false).unwrap();
    assert!(s.page_text(e.id, 0).unwrap().contains("page 3"));
    assert!(s.page_text(e.id, 1).unwrap().contains("page 1"));
    // Merge adds one bookmark per file and keeps the form.
    let m = s.open_bytes("m.pdf", None, out[6].1.clone(), None, false).unwrap();
    assert_eq!(m.pages.len(), 9);
    assert_eq!(m.outline.iter().map(|o| o.title.as_str()).collect::<Vec<_>>(), vec!["one.pdf", "two.pdf", "form.pdf"]);
    assert_eq!(m.outline[2].page, Some(8));
    assert_eq!(m.form.fields.len(), 7);
    // Merging a form with itself keeps both sets of fields apart.
    let twice = pages::merge(&[("a.pdf".into(), fixtures::form(false)), ("b.pdf".into(), fixtures::form(false))]).unwrap();
    qpdf_check("merged-twice", &twice);
    let names: Vec<String> = forms::read(&model::load(&twice).unwrap()).fields.into_iter().map(|f| f.name).collect();
    assert!(names.contains(&"name".to_string()) && names.contains(&"name_2".to_string()), "{names:?}");
    // Split writes numbered parts beside the original without overwriting.
    let d = tempfile::tempdir().unwrap();
    let parts = pages::split(&b, &pages::every_n(6, 4).unwrap()).unwrap();
    let written = session::write_parts(&d.path().join("Book.pdf"), &parts).unwrap();
    let again = session::write_parts(&d.path().join("Book.pdf"), &parts).unwrap();
    assert_eq!(written[0].file_name().unwrap(), "Book-part1.pdf");
    assert_eq!(again[0].file_name().unwrap(), "Book-part1 (2).pdf");
    for p in written {
        qpdf_check("part", &std::fs::read(p).unwrap());
    }
    // Errors are clear.
    assert!(pages::reorder(&b, &[0, 1]).is_err());
    assert!(pages::extract(&b, &[9]).is_err());
    assert!(pages::rotate(&b, &[0], 45).is_err());
    assert!(pages::merge(&[("one.pdf".into(), b.clone())]).is_err());
    assert!(pages::merge(&[("one.pdf".into(), b.clone()), ("bad.pdf".into(), b"not a pdf".to_vec())]).is_err());
}

#[test]
fn edits_undo_redo_and_save_atomically() {
    let d = tempfile::tempdir().unwrap();
    diagnose::atomic_check(d.path()).unwrap();
    let p = d.path().join("doc.pdf");
    std::fs::write(&p, fixtures::sample(3, false)).unwrap();
    let mut s = Session::new();
    let a = s.open_path(&p, None).unwrap();
    assert!(!a.dirty && !a.can_undo);
    let b = s.delete_pages(a.id, &[0]).unwrap();
    assert_eq!(b.pages.len(), 2);
    let c = s.undo(b.id).unwrap();
    assert_eq!(c.pages.len(), 3);
    assert!(c.can_redo);
    let e = s.redo(c.id).unwrap();
    assert_eq!(e.pages.len(), 2);
    let out = d.path().join("copy.pdf");
    let saved = s.save(e.id, Some(&out)).unwrap();
    assert_eq!(saved.name, "copy.pdf");
    assert!(!saved.dirty);
    qpdf_check("saved", &std::fs::read(&out).unwrap());
    assert_eq!(std::fs::read(&p).unwrap(), fixtures::sample(3, false), "the original was changed");
    assert_eq!(s.find_path(&out), Some(e.id));
    s.close(e.id);
    assert!(s.info(e.id).is_err());
    // Not a PDF / missing file.
    std::fs::write(d.path().join("fake.pdf"), b"hello").unwrap();
    assert!(s.open_path(&d.path().join("fake.pdf"), None).is_err());
    assert!(s.open_path(&d.path().join("missing.pdf"), None).is_err());
}

#[test]
fn hostile_pdf_actions_are_blocked() {
    diagnose::security_check().unwrap();
    let mut s = Session::new();
    let d = s.open_bytes("h.pdf", None, fixtures::sample(2, true), None, false).unwrap();
    assert!(d.security.javascript);
    assert!(d.security.blocked.iter().any(|b| b.place == "when the file opens"));
    let links = s.links(d.id, 0).unwrap();
    let blocked: Vec<&str> = links.iter().filter(|l| l.kind == "blocked").map(|l| l.target.as_str()).collect();
    for k in ["Launch", "GoToR", "SubmitForm", "JavaScript"] {
        assert!(blocked.contains(&k), "{k} not blocked: {blocked:?}");
    }
    assert!(blocked.iter().any(|b| b.starts_with("URI")), "javascript: link should be blocked");
    // Saving keeps working on a hostile file, and the result is still valid.
    let r = s.rotate(d.id, &[1], 90).unwrap();
    qpdf_check("hostile-edited", s.bytes(r.id).unwrap());
    assert!(security::check_url("https://github.com/Napistu69/TekPDF").is_ok());
}

#[test]
fn diagnose_core_checks_pass() {
    let conf = r#"{"productName":"TekPDF","version":"0.1.0","app":{"windows":[{"decorations":false,"shadow":false}],"security":{"csp":"default-src 'self'; connect-src ipc: http://ipc.localhost; img-src 'self' data: blob:"}}}"#;
    let r = diagnose::run("tauri\nlopdf\npdfium-render\n", conf, r#"{"permissions":["core:default"]}"#);
    println!("{}", r.to_text());
    assert!(r.ok);
    let bad = diagnose::run("reqwest\n", r#"{"productName":"TekPDF","version":"0.1.0","app":{"windows":[{}],"security":{"csp":"default-src 'self'; connect-src https://tracker.example"}}}"#, "{}");
    assert!(!bad.ok);
    assert!(bad.checks.iter().any(|c| c.name.starts_with("Offline") && !c.ok));
}
