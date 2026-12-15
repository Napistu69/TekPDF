# Changelog

All notable changes to TekPDF. Versions follow [Semantic Versioning](https://semver.org).

## Unreleased (proposed 0.1.1)

- README shows a real screenshot of the app (Ember theme).
- No MPL-2.0 code ships: option-ext is replaced by an MIT version in patches/option-ext (as in TekWave 0.2); the licence audit now counts only what is compiled into the app. The release step skips quietly when the release already exists.
- Jungle theme accent changed to #55FF00 (was #005500); other Jungle colours unchanged.

## [0.1.0] - 2026-12-12

First release.

### Added
- Fast PDF reader built on PDFium (the engine inside Chrome), pinned to a script-free, XFA-free build checked by SHA-256.
- Tabs for several PDFs at once; continuous, single-page and two-page spread views; zoom, fit width and fit page; Ctrl + mouse wheel zoom.
- Reading modes: Normal, Dark and Sepia. Dark mode keeps colours recognisable (red stays red).
- Find (Ctrl+F) with match case, whole words, highlighted matches and next/previous.
- Sidebar with page thumbnails (drag to reorder, rotate, delete, Ctrl/Shift-click to pick several), bookmarks and a comments list.
- Markups saved as standard PDF annotations that look the same in Acrobat, Chrome, Firefox and Sumatra: highlight, underline, strikeout, sticky notes, freehand ink, rectangles, arrows and text callouts. Edit or delete them from the comments list.
- Text selection with copy, and one-click highlight/underline/strikeout of the selection.
- Fill-in PDF forms (text, check boxes, radio buttons, lists), and Save flattened copy to burn the answers in.
- Clear warnings for old XFA forms and for digitally signed PDFs.
- Visual signatures: draw, type or import a PNG; kept on this computer only; click to place on any page.
- Page tools: merge PDFs, extract pages, split by ranges or every N pages, reorder, rotate and delete pages. Undo and redo for every change.
- Safety: PDF scripts never run; launch, submit-form and other dangerous actions are blocked and reported; links show their full address and open only after you confirm (web and email links only).
- Atomic saves: a crash never leaves half a file.
- Quick command palette (Ctrl+K) for every action.
- Ember (default) and Jungle themes, custom colours, font and text size. 34px frosted title bar with no Windows accent border. Sharp at 4K and any Windows scaling.
- Settings and About screens with GitHub and overseer.ae links. Update reminder, off by default; TekPDF itself never goes online.
- `--diagnose` self-test (10 checks, exit code 0/1).
- Windows installer (in-place updates keep your shortcuts) and portable zip, with SHA-256 checksums.

### Not yet (planned)
- True redaction and password protection (0.2).
- Offline text recognition for scanned pages and certificate-based digital signatures (0.3).
