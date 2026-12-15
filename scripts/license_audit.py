#!/usr/bin/env python3
"""License audit for TekPDF.

Every npm package and every Rust crate is checked. The rules:
  * Shipped in the app: only MIT, Apache-2.0, BSD, ISC, Zlib or Unicode licences
    (when a package offers a choice, the most permissive choice is used),
    No MPL-2.0 code may ship: option-ext is replaced by patches/option-ext (MIT); Tauri's MPL HTML crates run only at compile time.
  * Anywhere (shipped, build or dev tools): no GPL, AGPL, LGPL, SSPL, no proprietary,
    no unknown licence.
"Shipped" npm packages are the ones Vite actually bundled into the app
(dist/bundled-packages.json, written by vite.config.ts), so run "npm run build" first.
Without that file every non-dev npm package counts as shipped (stricter).
TekPDF extras:
  * Refuses the GPL/AGPL PDF engines outright: if mupdf, pymupdf, ghostscript, poppler, xpdf
    or pdf_signer appear as any npm or Rust dependency name, the audit fails.
  * Audits the bundled PDFium library (pdfium.lock.json + the fetched vendor/pdfium licences):
    every component inside it must have its licence file and a permissive licence.
Writes docs/license-audit.txt and THIRD_PARTY_NOTICES.md (every shipped package, plus PDFium's
licence text). Run scripts/fetch_pdfium.py first. Exit 0 = clean, 1 = problem.
Usage: python3 scripts/license_audit.py
"""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OURS = {"tekpdf", "tekpdf-core"}
ROOT_PKG = "tekpdf"
FENCE = chr(96) * 3
# GPL/AGPL PDF engines and signers that must never be pulled in, by any name or wrapper.
FORBIDDEN = ("mupdf", "pymupdf", "fitz", "ghostscript", "poppler", "xpdf", "pdf_signer")
# What is compiled into the pinned PDFium build (bblanchon/pdfium-binaries, licenses/ folder),
# the licence TekPDF takes it under, and a phrase that must be in its licence file.
PDFIUM_PARTS = [
    ("pdfium.txt", "PDFium", "BSD-3-Clause AND Apache-2.0", "Redistribution and use in source and binary forms"),
    ("abseil.txt", "Abseil", "Apache-2.0", "Apache License"),
    ("agg23.txt", "Anti-Grain Geometry 2.3", "BSD-3-Clause", "Permission to copy"),
    ("dragonbox-Apache2-LLVM.txt", "Dragonbox", "Apache-2.0 WITH LLVM-exception", "Apache License"),
    ("dragonbox-Boost.txt", "Dragonbox (alternative)", "BSL-1.0", "Boost Software License"),
    ("fast_float.txt", "fast_float", "MIT", "Permission is hereby granted"),
    ("freetype.txt", "FreeType (used under the FreeType License, not the GPL option)", "FTL", "FreeType"),
    ("harfbuzz.txt", "HarfBuzz", "MIT", "Permission is hereby granted"),
    ("highway.txt", "Highway", "Apache-2.0", "Apache License"),
    ("icu.txt", "ICU", "Unicode-3.0", "UNICODE"),
    ("lcms.txt", "Little CMS", "MIT", "Permission is hereby granted"),
    ("libjpeg_turbo.md", "libjpeg-turbo", "IJG AND BSD-3-Clause AND Zlib", "libjpeg-turbo"),
    ("libjpeg_turbo.ijg", "libjpeg (IJG)", "IJG", "Independent JPEG Group"),
    ("libopenjpeg.txt", "OpenJPEG", "BSD-2-Clause", "Redistribution and use in source and binary forms"),
    ("libpng.txt", "libpng", "libpng-2.0", "PNG Reference Library"),
    ("llvm-libc.txt", "LLVM libc", "Apache-2.0 WITH LLVM-exception", "Apache License"),
    ("simdutf.txt", "simdutf", "Apache-2.0 OR MIT", "Permission is hereby granted"),
    ("zlib.txt", "zlib", "Zlib", "warranty"),
]
# Permissive licences found only inside the PDFium binary (native code, not npm/cargo).
PDFIUM_EXTRA_OK = {"FTL", "IJG", "libpng-2.0", "BSL-1.0"}
ALLOWED = {
    "MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "0BSD", "ISC", "Zlib",
    "Unicode-3.0", "Unicode-DFS-2016",
}
# Permissive but outside the shipped allow-list: fine for build/dev tools only.
OTHER_PERMISSIVE = {"Unlicense", "CC0-1.0", "BSL-1.0", "CC-BY-4.0", "BlueOak-1.0.0", "Python-2.0", "PSF-2.0", "CDLA-Permissive-2.0"}
# Packages whose metadata names a licence family instead of an SPDX id. Each was checked by
# reading the package's LICENSE file; the override is the exact licence that file contains.
OVERRIDES = {}
WEAK = {"MPL-2.0"}
COPYLEFT = re.compile(r"\b(A?GPL|LGPL|SSPL|EUPL|CDDL|OSL|BUSL|Commons-Clause)", re.I)
RANK = {"ok": 0, "permissive": 1, "mpl": 2, "unknown": 3, "copyleft": 4}


def classify(expr):
    """Best way to take an SPDX expression: ok, permissive, mpl, unknown or copyleft."""
    if not expr:
        return "unknown"
    e = re.sub(r"\s+", " ", expr.replace("/", " OR ").replace("(", " ").replace(")", " ")).strip()
    best = "copyleft"
    for alt in re.split(r" OR ", e, flags=re.I):
        worst = "ok"
        for ident in re.split(r" AND ", alt, flags=re.I):
            ident = re.sub(r" WITH .*", "", ident, flags=re.I).strip().rstrip("+")
            if ident in ALLOWED:
                c = "ok"
            elif ident in OTHER_PERMISSIVE:
                c = "permissive"
            elif ident in WEAK:
                c = "mpl"
            elif COPYLEFT.search(ident):
                c = "copyleft"
            else:
                c = "unknown"
            if RANK[c] > RANK[worst]:
                worst = c
        if RANK[worst] < RANK[best]:
            best = worst
    return best


def bundled_npm():
    f = ROOT / "dist" / "bundled-packages.json"
    if not f.exists():
        return None
    return set(json.loads(f.read_text(encoding="utf8")))


def npm_packages():
    lock = json.loads((ROOT / "package-lock.json").read_text(encoding="utf8"))
    bundled = bundled_npm()
    out = []
    for path, info in lock["packages"].items():
        if not path:
            continue
        name = info.get("name") or path.split("node_modules/")[-1]
        lic = info.get("license")
        if not lic:
            try:
                pj = json.loads((ROOT / path / "package.json").read_text(encoding="utf8"))
                lic = pj.get("license") or " OR ".join(l.get("type", "") if isinstance(l, dict) else str(l) for l in pj.get("licenses", []))
            except OSError:
                pass
        if isinstance(lic, dict):
            lic = lic.get("type")
        out.append({"eco": "npm", "name": name, "version": info.get("version"), "license": lic or None,
                    "shipped": (name in bundled) if bundled is not None else (not info.get("dev") and not info.get("optional") and not info.get("devOptional"))})
    return out


TREE_LINE = re.compile(r"^(\S+) v(\S+)")


def shipped_closure(target, root_pkg):
    """Crates compiled into the app for one target, as name@version (TekWave 0.2's method).

    "cargo tree" resolves features the way the build does: build scripts, dev dependencies and proc-macros (with
    everything below them) are left out. "cargo metadata" merged those, which wrongly counted Tauri's compile-time
    HTML crates (cssparser, selectors, ...) and proc-macros as shipped."""
    r = subprocess.run(["cargo", "tree", "--locked", "-p", root_pkg, "--target", target, "-e", "normal,no-proc-macro",
                        "--prefix", "none", "--format", "{p}"], cwd=ROOT, check=True, capture_output=True, text=True)
    out = set()
    for line in r.stdout.splitlines():
        m = TREE_LINE.match(line.strip())
        if m:
            out.add(m.group(1) + "@" + m.group(2))
    return out


def cargo_packages():
    def run(extra):
        r = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", *extra], cwd=ROOT, check=True, capture_output=True)
        return json.loads(r.stdout)

    allm = run([])
    shipped = set()
    for target in ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]:
        shipped |= shipped_closure(target, ROOT_PKG)
    out = []
    for p in allm["packages"]:
        if p["name"] in OURS and not p.get("source"):
            continue
        lic = p.get("license") or ("file:" + p["license_file"] if p.get("license_file") else None)
        out.append({"eco": "cargo", "name": p["name"], "version": p["version"], "license": lic,
                    "shipped": (p["name"] + "@" + p["version"]) in shipped})
    return out


def vendor_dir():
    for d in ("win-x64", "linux-x64", "mac"):
        p = ROOT / "vendor" / "pdfium" / d
        if (p / "licenses" / "pdfium.txt").is_file():
            return p
    return None


def pdfium_audit():
    """(lines, problems, vendor folder) for the bundled PDFium library."""
    lock = json.loads((ROOT / "pdfium.lock.json").read_text(encoding="utf8"))
    lines, problems = [], []
    lines.append(f"PDFium {lock['version']} ({lock['release']}) from {lock['source']}")
    for a in ("pdf_enable_v8 = false", "pdf_enable_xfa = false"):
        if a not in lock.get("requiredArgs", []):
            problems.append(f"pdfium.lock.json does not require '{a}'")
    v = vendor_dir()
    if v is None:
        problems.append("vendor/pdfium is empty: run python3 scripts/fetch_pdfium.py first")
        return lines, problems, None
    args = (v / "args.gn").read_text(encoding="utf8") if (v / "args.gn").is_file() else ""
    for a in ("pdf_enable_v8 = false", "pdf_enable_xfa = false"):
        if a not in args:
            problems.append(f"{v.name}/args.gn does not say '{a}' (scripts and XFA must be off)")
    lines.append(f"  build flags ({v.name}/args.gn): JavaScript (V8) off, XFA off")
    lic = v / "LICENSE-pdfium-binaries.txt"
    if not lic.is_file() or "Permission is hereby granted" not in lic.read_text(encoding="utf8"):
        problems.append("LICENSE-pdfium-binaries.txt (MIT) missing")
    else:
        lines.append("  pdfium-binaries packaging: MIT")
    listed = set()
    for fname, name, spdx, phrase in PDFIUM_PARTS:
        listed.add(fname)
        f = v / "licenses" / fname
        if not f.is_file():
            problems.append(f"PDFium component licence missing: licenses/{fname} ({name})")
            continue
        if phrase.lower() not in f.read_text(encoding="utf8", errors="replace").lower():
            problems.append(f"licenses/{fname} does not look like the {spdx} licence for {name}")
        ids = [i.strip() for i in re.split(r" AND | OR ", re.sub(r" WITH [^ ]+", "", spdx))]
        if not all(i in ALLOWED or i in PDFIUM_EXTRA_OK for i in ids) or COPYLEFT.search(spdx):
            problems.append(f"PDFium component {name} is under {spdx}, which is not on the allow-list")
        lines.append(f"  {name}: {spdx}")
    for f in sorted((v / "licenses").iterdir()):
        if f.name not in listed:
            problems.append(f"PDFium ships an unreviewed component licence: licenses/{f.name} (add it to PDFIUM_PARTS after reading it)")
    return lines, problems, v


def forbidden(pkgs):
    hits = []
    for p in pkgs:
        n = p["name"].lower().replace("-", "_")
        for f in FORBIDDEN:
            bad = (n == "fitz" or n.startswith("fitz_")) if f == "fitz" else f in n
            if bad:
                hits.append(f"  {p['eco']} {p['name']}@{p['version']} (matches '{f}')")
    return hits


def main():
    pkgs = npm_packages() + cargo_packages()
    overridden = []
    for p in pkgs:
        o = OVERRIDES.get((p["eco"], p["name"], p["version"]))
        if o:
            overridden.append(f"  {p['eco']} {p['name']}@{p['version']}  {p['license']} -> {o[0]}  ({o[1]})")
            p["license"] = o[0]
        p["class"] = classify(p["license"])
    bad = [p for p in pkgs if p["class"] in ("copyleft", "unknown") or (p["shipped"] and p["class"] == "permissive") or (p["shipped"] and p["class"] == "mpl")]
    forbid = forbidden(pkgs)
    pdf_lines, pdf_problems, vdir = pdfium_audit()
    mpl = [p for p in pkgs if p["class"] == "mpl" and not p["shipped"]]   # build tools only; shipped MPL is a problem above
    tools_only = [p for p in pkgs if p["class"] == "permissive" and not p["shipped"]]
    counts = {}
    for p in pkgs:
        k = p["license"] or "(none)"
        counts[k] = counts.get(k, 0) + 1

    tag = lambda p: "  [shipped]" if p["shipped"] else "  [build/dev only]"
    lines = ["TekPDF license audit", ""]
    for eco in ("npm", "cargo"):
        e = [p for p in pkgs if p["eco"] == eco]
        lines.append(f"{eco}: {len(e)} packages ({sum(p['shipped'] for p in e)} shipped in the app)")
    if bundled_npm() is None:
        lines += ["", "NOTE: dist/bundled-packages.json not found; every non-dev npm package counted as shipped."]
    lines += ["", f"Licence metadata corrected after reading the LICENSE file: {len(overridden)}"] + overridden
    lines += ["", f"Problems (GPL/AGPL/LGPL/SSPL, unknown, or a shipped licence outside the allow-list): {len(bad)}"]
    lines += [f"  {p['eco']} {p['name']}@{p['version']}  {p['license'] or '(no license field)'}{tag(p)}" for p in bad]
    lines += ["", f"Forbidden PDF engines (MuPDF, PyMuPDF, Ghostscript, Poppler, Xpdf, pdf_signer) found: {len(forbid)}"] + forbid
    lines += ["", "Bundled native library:"] + pdf_lines
    lines += ["", f"PDFium problems: {len(pdf_problems)}"] + ["  " + x for x in pdf_problems]
    lines += ["", f"MPL-2.0 in build tools only (not in the app; shipped MPL counts as a problem): {len(mpl)}"]
    lines += [f"  {p['eco']} {p['name']}@{p['version']}  {p['license']}{tag(p)}" for p in mpl]
    lines += ["", f"Other permissive licences, build/dev tools only (not in the app): {len(tools_only)}"]
    lines += [f"  {p['eco']} {p['name']}@{p['version']}  {p['license']}" for p in tools_only]
    lines += ["", "License expressions seen:"]
    lines += [f"  {n:4d}  {l}" for l, n in sorted(counts.items(), key=lambda x: -x[1])]
    failed = bool(bad or forbid or pdf_problems)
    lines += ["", "RESULT: FAIL" if failed else "RESULT: PASS - zero GPL/AGPL/LGPL/SSPL, zero unknown, no forbidden PDF engine, PDFium and its parts all permissive, shipped parts all on the allow-list"]
    text = "\n".join(lines)
    print(text)
    (ROOT / "docs").mkdir(exist_ok=True)
    (ROOT / "docs" / "license-audit.txt").write_text(text + "\n", encoding="utf8")
    write_third_party(pkgs, vdir)
    return 1 if failed else 0


def write_third_party(pkgs, vdir):
    shipped = sorted((p for p in pkgs if p["shipped"]), key=lambda p: (p["eco"], p["name"].lower(), p["version"]))
    out = [
        "# Third-party notices",
        "",
        "TekPDF is MIT licensed (see LICENSE). It is built from the open-source packages below,",
        "each under its own licence. This list holds only what ships inside the app; build and",
        "test tools are in docs/license-audit.txt. It is generated by scripts/license_audit.py,",
        "so do not edit it by hand.",
        "",
        "Where a package offers a choice of licences, TekPDF uses it under the permissive one.",
        "No MPL-2.0 code ships in the app (see NOTICE).",
        "",
    ]
    for eco, title in (("npm", "JavaScript (bundled into the app window)"), ("cargo", "Rust (compiled into the app on Windows, macOS or Linux)")):
        rows = [p for p in shipped if p["eco"] == eco]
        out += [f"## {title}: {len(rows)} packages", "", "| Package | Version | Licence |", "|---|---|---|"]
        out += [f"| {p['name']} | {p['version']} | {p['license']} |" for p in rows]
        out.append("")
    out += ["## PDFium (the PDF engine, shipped beside the app as pdfium.dll / libpdfium.so / libpdfium.dylib)", "",
            "TekPDF draws, searches and fills PDFs with PDFium, the open-source engine inside Google Chrome,",
            "as prebuilt by bblanchon/pdfium-binaries with JavaScript (V8) and XFA switched off. The exact build",
            "and its SHA-256 hashes are pinned in pdfium.lock.json. The installer and the portable zip carry the",
            "full licence texts of PDFium and every part compiled into it in the pdfium-licenses folder.", "",
            "| Component | Licence |", "|---|---|", "| pdfium-binaries (packaging) | MIT |"]
    out += [f"| {name} | {spdx} |" for _, name, spdx, _ in PDFIUM_PARTS]
    out.append("")
    if vdir is not None:
        out += ["### PDFium licence (BSD-3-Clause and Apache-2.0)", "", FENCE + "text", (vdir / "licenses" / "pdfium.txt").read_text(encoding="utf8").rstrip(), FENCE, ""]
        out += ["### pdfium-binaries licence (MIT)", "", FENCE + "text", (vdir / "LICENSE-pdfium-binaries.txt").read_text(encoding="utf8").rstrip(), FENCE, ""]
    (ROOT / "THIRD_PARTY_NOTICES.md").write_text("\n".join(out), encoding="utf8")


if __name__ == "__main__":
    sys.exit(main())
