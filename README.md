# TekPDF

**A PDF reader and editor that works offline. Read, mark up, fill, sign and rearrange PDFs. Free, MIT licensed, yours.**

TekPDF is a PDF app for Windows (it also builds for macOS and Linux). It does what you'd use Adobe Acrobat, Foxit or PDF-XChange for, without the subscription, the watermark or the tracking. It never connects to the internet, and it never runs the scripts some PDFs carry.

![TekPDF in the Ember theme: the start screen with Open a PDF and Merge PDFs](docs/screenshots/tekpdf-ember.png)

## Install (Windows)

1. Go to the [Releases page](https://github.com/Napistu69/TekPDF/releases).
2. Download one of these:
   - **TekPDF_0.1.0_x64-setup.exe**: the installer. Later versions install over it and your shortcuts keep working. It also offers TekPDF for opening PDF files.
   - **TekPDF-0.1.0-windows-portable.zip**: no install. Unzip it anywhere and run `TekPDF.exe`. Keep `pdfium.dll` next to it; that's the PDF engine.
   - **TekPDF-0.1.0-SHA256SUMS.txt**: fingerprints, so you can check the download wasn't changed.
3. Windows may say "Windows protected your PC" because the app isn't signed with a paid certificate. Click **More info → Run anyway**.

TekPDF uses Microsoft Edge WebView2, which is already part of Windows 10 and 11. It looks sharp on 4K screens at any scaling (125%, 150%, 200%).

## Everyday use

Open a PDF with the **Open** button, **Ctrl+O**, by double-clicking a PDF, or by dropping PDFs onto the window. Each file gets its own tab.

| To… | Do this |
|---|---|
| Open, save, save as | **Ctrl+O**, **Ctrl+S**, **Ctrl+Shift+S** |
| Find words | **Ctrl+F**. Enter goes to the next match, Shift+Enter to the previous |
| Run any command by name | **Ctrl+K**, type a few letters, press Enter |
| Zoom | **Ctrl+=** / **Ctrl+-**, or Ctrl + mouse wheel. **Ctrl+0** fits the width, **Ctrl+9** the whole page |
| Undo, redo | **Ctrl+Z**, **Ctrl+Y** |
| Close a tab | **Ctrl+W** |
| Show or hide the sidebar | **F4** |
| Copy text | Drag over it with the Select tool, then **Ctrl+C** |

**Views.** The toolbar switches between one page at a time, two pages side by side, and continuous scrolling, and between three reading modes: **Normal**, **Dark** (easy on the eyes at night) and **Sepia** (warm paper).

**Sidebar.** **Pages** shows thumbnails: click to jump, drag to reorder, and use the buttons under each page to rotate or delete it (Ctrl-click or Shift-click picks several). **Bookmarks** shows the PDF's table of contents. **Comments** lists every markup; click one to jump to it, or edit or delete it there.

### Mark up

Pick a tool on the toolbar (or press its letter), then use it on the page:

| Tool | Key | How |
|---|---|---|
| Select text | V | Drag over text. A small bar offers Copy, Highlight, Underline and Strikeout |
| Highlight, Underline, Strikeout | H, U, S | Drag over the text |
| Sticky note | N | Click where the note goes and type |
| Freehand ink | P | Draw |
| Rectangle, Arrow | R, A | Drag |
| Text callout | T | Press where the line should point, drag to where the text box goes, type |

The colour dot next to the tools sets the colour. Markups are saved as standard PDF annotations, so they show up the same in Acrobat, Chrome, Firefox, Sumatra and other readers. Put your name on them in **Settings**.

### Forms and signatures

- **Forms:** click a field and type, or tick a box. **More → Save flattened copy** writes a copy where the answers are part of the page and can't be changed.
- **Old XFA forms** (made only for Adobe's engine) get a warning: TekPDF fills their regular fields, but parts made only for XFA may be missing.
- **Signatures:** click **Sign**. Draw your signature with the mouse or a pen, type it in a handwriting style, or import a PNG picture of it. Saved signatures stay on this computer. Click **Use**, then click the page where it goes. This is a visual signature (a picture), not a certificate-based digital signature.

### Page tools

- **Merge PDFs:** add files, put them in order, and the merged PDF opens in a new tab. Save it wherever you like.
- **Split or extract:** pull some pages out into a new PDF (`1-3, 5, 9-`), split by ranges (one file per range), or split every N pages. Your original file is not changed.
- **Rotate** and **Delete** work on the current page, or the pages picked in the sidebar.

Every change can be undone until you close the file. Saving writes to a temporary file first and swaps it in only when it's complete, so a crash can't leave half a file.

## Safety

- **PDF scripts never run.** The PDF engine is a build with JavaScript and XFA removed.
- **Dangerous actions are blocked:** starting programs, sending form data to the internet, opening other files. TekPDF tells you what it switched off in each file.
- **Links ask first.** Clicking a link shows its full address. Only web (`http`, `https`) and email (`mailto`) links can open, and only in your normal browser after you say yes.
- **Size limits** stop a broken or booby-trapped PDF from freezing your computer.

## Settings

Click the gear in the title bar.

- **Themes:** Ember (default) and Jungle, plus your own text, accent, background and button colours.
- **Font and text size** for the app.
- **Reading:** the zoom, page layout and reading mode new files open with, and whether the sidebar shows.
- **Your name** for comments, and whether to **remember recent files**.
- **Update reminder:** **off** unless you switch it on. When on, TekPDF offers to open the releases page in your browser when it starts. TekPDF itself never goes online.
- **Clear all local data:** removes your settings, recent files list and saved signatures. Your PDFs are not touched.

## Privacy

TekPDF has no telemetry, no analytics and no accounts. It makes no network connections at all: it doesn't load fonts or scripts from the internet, and the window is not allowed to reach the web. Links open in your normal browser only after you confirm.

## Check it yourself

Run `TekPDF.exe --diagnose` in a terminal. It runs 10 self-checks (the pinned PDF engine, drawing and reading modes, search and selection, annotations, forms and flattening, page tools, link and action safety, safe saving, settings, and the offline/no-telemetry rules), prints the results, saves them to `%TEMP%\tekpdf-diagnose.txt`, and exits with 0 when everything passes.

## Build it yourself

You need Node.js 22, Rust (stable), Python 3 and, on Linux, the WebKitGTK packages listed in `.github/workflows/ci.yml`. Installing `qpdf` lets the tests double-check every PDF TekPDF writes.

```
python3 scripts/fetch_pdfium.py   # downloads the pinned PDF engine and checks its SHA-256
npm ci
npm test                          # window and logic tests
npm run build
cargo test --workspace            # Rust tests
npm run license-audit             # licence check
npx tauri build                   # the app; on Windows also the installer
```

## Licence

MIT, see [LICENSE](LICENSE). TekPDF is built from open-source parts listed in [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The PDF engine is PDFium (BSD-3-Clause and Apache-2.0).

Made by Napištu / TekTribe · [overseer.ae](https://overseer.ae) · [GitHub](https://github.com/Napistu69/TekPDF)
