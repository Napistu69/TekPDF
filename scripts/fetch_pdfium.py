#!/usr/bin/env python3
"""Fetch the pinned PDFium build and check it before use.

TekPDF draws pages with PDFium (BSD-3-Clause / Apache-2.0), the engine inside Chrome.
We use the prebuilt, script-free build from bblanchon/pdfium-binaries named in
pdfium.lock.json. This script:
  1. downloads the archive for a platform (or reuses a local copy),
  2. refuses it unless its SHA-256 matches the pin,
  3. refuses it unless args.gn says JavaScript (V8) and XFA are switched off,
  4. unpacks only the library, its LICENSE and the licenses/ folder into vendor/pdfium/<dir>/,
  5. checks the unpacked library's own SHA-256 too.
Usage:
  python3 scripts/fetch_pdfium.py                 # this computer's platform
  python3 scripts/fetch_pdfium.py win-x64 linux-x64
  python3 scripts/fetch_pdfium.py --all
  python3 scripts/fetch_pdfium.py --cache DIR ... # look for already-downloaded archives in DIR first
Exit 0 = verified and unpacked, 1 = anything wrong.
"""
import hashlib
import io
import json
import pathlib
import platform
import shutil
import sys
import tarfile
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOCK = json.loads((ROOT / "pdfium.lock.json").read_text(encoding="utf8"))
VENDOR = ROOT / "vendor" / "pdfium"


def host_platform():
    s, m = platform.system(), platform.machine().lower()
    if s == "Windows":
        return "win-x64"
    if s == "Darwin":
        return "mac-arm64" if m in ("arm64", "aarch64") else "mac-x64"
    return "linux-x64"


def sha256(b):
    return hashlib.sha256(b).hexdigest()


def get_archive(p, cache):
    if cache:
        f = pathlib.Path(cache) / p["asset"]
        if f.is_file():
            return f.read_bytes()
    url = f"{LOCK['source']}/releases/download/{LOCK['release'].replace('/', '%2F')}/{p['asset']}"
    print(f"  downloading {url}")
    with urllib.request.urlopen(url, timeout=180) as r:
        return r.read()


def fetch(name, cache=None):
    p = LOCK["platforms"][name]
    print(f"{name}: {p['asset']} from {LOCK['release']}")
    data = get_archive(p, cache)
    got = sha256(data)
    if got != p["sha256"]:
        raise SystemExit(f"  FAIL archive SHA-256 {got} != pinned {p['sha256']}")
    print(f"  archive SHA-256 ok ({got})")
    out = VENDOR / p["dir"]
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as t:
        members = {m.name.lstrip("./"): m for m in t.getmembers()}
        args = t.extractfile(members["args.gn"]).read().decode("utf8")
        for need in LOCK["requiredArgs"]:
            if need not in args:
                raise SystemExit(f"  FAIL args.gn lacks '{need}' (this build could run PDF JavaScript or XFA)")
        print("  args.gn ok: " + ", ".join(LOCK["requiredArgs"]))
        lib = t.extractfile(members[p["lib"]]).read()
        if sha256(lib) != p["libSha256"]:
            raise SystemExit(f"  FAIL {p['lib']} SHA-256 {sha256(lib)} != pinned {p['libSha256']}")
        if out.exists():
            shutil.rmtree(out)
        (out / "licenses").mkdir(parents=True)
        (out / p["libName"]).write_bytes(lib)
        (out / "LICENSE-pdfium-binaries.txt").write_bytes(t.extractfile(members["LICENSE"]).read())
        (out / "args.gn").write_text(args, encoding="utf8")
        for n, m in members.items():
            if n.startswith("licenses/") and m.isfile():
                (out / "licenses" / pathlib.Path(n).name).write_bytes(t.extractfile(m).read())
    (out / "VERSION.txt").write_text(f"{LOCK['release']} (PDFium {LOCK['version']})\n{p['libName']} sha256 {p['libSha256']}\n", encoding="utf8")
    print(f"  library SHA-256 ok -> {out / p['libName']}")


def main(argv):
    cache = None
    if "--cache" in argv:
        i = argv.index("--cache")
        cache = argv[i + 1]
        argv = argv[:i] + argv[i + 2:]
    names = list(LOCK["platforms"]) if "--all" in argv else [a for a in argv if not a.startswith("-")] or [host_platform()]
    for n in names:
        if n not in LOCK["platforms"]:
            raise SystemExit(f"unknown platform {n}; choose from {', '.join(LOCK['platforms'])}")
        fetch(n, cache)
    print("PDFium verified.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
