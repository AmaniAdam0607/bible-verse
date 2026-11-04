#!/usr/bin/env python3
"""Import Digital Bible Library (DBL) bundles in USX 3.0 into the local DB.

A bundle is a zip — or an already-extracted folder — shaped like:

    <id>/metadata.xml              identity: id, name, abbreviation, language
    <id>/license.xml
    <id>/release/USX_1/*.usx       one USX file per book
    <id>/release/versification.vrs
    <id>/release/*.ldml

USX is the scripture XML Paratext produces and DBL distributes; apps such as
"Bible Library" export it. Inside a book file:

    <book code="GEN" style="id">- Genesis</book>
    <chapter number="1" style="c" sid="GEN 1" />
    <para style="p">
      <verse number="1" style="v" sid="GEN 1:1" />In the beginning ...<verse eid="GEN 1:1" />

Verse text runs from a `<verse number=...>` marker to its matching
`<verse eid=...>` and may span paragraphs (poetry q1/q2, lists li1/li2, tables).
Footnotes (`<note>`), figures and sidebars are stripped; `<char>` markup and
tables are flattened to plain text. Book codes are standard USFM.

Every version's display name must carry its year; the metadata name usually has
one, and it is parenthesised if it isn't. Pin a name/abbr when needed in
names.json next to this script, keyed by the bundle id or abbreviation:

    { "611f8eb23aec8f13": { "name": "Neno (2015)", "abbr": "NENO" } }

Usage:
    python3 bibles/import_dbl.py --dir tr                    # import every bundle found
    python3 bibles/import_dbl.py --dir tr --show             # ...and reveal them in the app
    python3 bibles/import_dbl.py --dir tr --force            # re-import existing ids
    python3 bibles/import_dbl.py --dir tr --only neno        # just one bundle

The zip's filename doesn't matter — every *.zip in the folder is considered, as
are already-extracted folders that contain metadata.xml.
"""

import argparse
import glob
import io
import json
import os
import re
import sqlite3
import sys
import zipfile
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from import_ebible import DEFAULT_OUT, USFM, finalize  # noqa: E402

YEAR = re.compile(r"\((1[0-9]{3}|20[0-9]{2})\)")
LONE_YEAR = re.compile(r"\b(1[0-9]{3}|20[0-9]{2})\b")
SKIP_TAGS = {"note", "figure", "sidebar"}
LANGS = {"eng": "English", "swh": "Kiswahili"}
NAMES_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "names.json")
SETTINGS_PATH = os.path.join(os.path.dirname(DEFAULT_OUT), "settings.json")


def as_int(value):
    try:
        return int(value)
    except (TypeError, ValueError):
        return None


def clean_name(name):
    """Drop trademark marks and guarantee a parenthesised year."""
    name = " ".join(re.sub(r"[®™©]", "", name).split())
    if not YEAR.search(name):
        match = LONE_YEAR.search(name)
        if match:
            name = f"{name[:match.start()]}({match.group(1)}) {name[match.end():]}"
            name = " ".join(name.split())
    return name


def rows_usx(root):
    """Yield (book, chapter, verse, text) from a parsed USX document."""
    state = {"book": None, "chapter": None, "verse": None, "buf": []}
    rows = []

    def collect(text):
        if text and state["verse"] is not None:
            state["buf"].append(text)

    def visit(el):
        tag = el.tag.rsplit("}", 1)[-1]   # tolerate a namespaced document
        if tag in SKIP_TAGS:
            collect(el.tail)          # a note's tail belongs to the verse
            return
        if tag == "book":
            state["book"] = USFM.get((el.get("code") or "").upper(), state["book"])
        elif tag == "chapter" and el.get("number"):
            number = as_int(el.get("number"))
            if number:
                state["chapter"] = number
        elif tag == "verse" and el.get("number"):
            state["verse"] = as_int(el.get("number"))
            state["buf"] = []
        collect(el.text)
        for child in el:
            visit(child)
        if tag == "verse" and el.get("eid"):
            text = " ".join("".join(state["buf"]).split())
            if state["book"] and state["chapter"] and state["verse"] and text:
                rows.append((state["book"], state["chapter"], state["verse"], text))
            state["verse"] = None
            state["buf"] = []
        collect(el.tail)

    visit(root)
    return rows


class Bundle:
    """Reads either a zipped DBL bundle or an extracted one."""

    def __init__(self, path):
        self.path = path
        self._zip = None if os.path.isdir(path) else zipfile.ZipFile(path)

    def _entries(self):
        if self._zip:
            return self._zip.namelist()
        found = []
        for base, _, files in os.walk(self.path):
            for name in files:
                found.append(os.path.relpath(os.path.join(base, name), self.path))
        return found

    def find(self, basename):
        for entry in self._entries():
            if entry == basename or entry.endswith("/" + basename):
                return entry
        return None

    def read(self, entry):
        if self._zip:
            return self._zip.read(entry)
        with open(os.path.join(self.path, entry), "rb") as handle:
            return handle.read()

    def open(self, entry):
        return io.BytesIO(self.read(entry))

    def usx_entries(self):
        entries = [e for e in self._entries() if e.endswith(".usx")]
        by_dir = {}
        for entry in entries:
            by_dir.setdefault(os.path.dirname(entry), []).append(entry)
        if len(by_dir) <= 1:
            return sorted(entries)
        # A bundle can ship several USX_* editions; use just one so every verse
        # isn't inserted more than once.
        numbered = [(int(m.group(1)), d)
                    for d in by_dir if (m := re.search(r"USX_(\d+)$", d))]
        chosen = max(numbered)[1] if numbered else max(by_dir, key=lambda d: len(by_dir[d]))
        print(f"  i multiple USX folders; using {chosen}")
        return sorted(by_dir[chosen])


def load_overrides():
    if not os.path.exists(NAMES_PATH):
        return {}
    with open(NAMES_PATH, encoding="utf-8") as handle:
        return json.load(handle)


def read_identity(path, overrides):
    """Metadata for a bundle: which id/abbr/name/language it should import as."""
    bundle = Bundle(path)
    meta_entry = bundle.find("metadata.xml")
    if not meta_entry:
        print(f"  ! no metadata.xml in {path}")
        return None, None, None

    meta = ET.fromstring(bundle.read(meta_entry))
    bundle_id = meta.get("id") or ""
    abbreviation = (meta.findtext("identification/abbreviation") or "").strip()
    raw_name = meta.findtext("identification/name") or os.path.basename(path)
    iso = (meta.findtext("language/iso") or "").strip().lower()
    lang_name = meta.findtext("language/name") or ""

    override = (
        overrides.get(bundle_id)
        or overrides.get(abbreviation)
        or overrides.get(os.path.basename(path))
        or {}
    )
    tid = override.get("id") or (abbreviation or bundle_id or "dbl")
    tid = re.sub(r"[^a-z0-9]+", "-", tid.lower()).strip("-") or "dbl"
    identity = {
        "tid": tid,
        "abbr": override.get("abbr") or abbreviation or tid.upper(),
        "name": override.get("name") or clean_name(raw_name),
        "language": LANGS.get(iso) or lang_name or "Unknown",
        "iso": iso or "und",
    }
    return bundle, meta, identity


def import_bundle(conn, bundle, identity, force):
    tid = identity["tid"]
    if not YEAR.search(identity["name"]):
        print(f"  ! no year in the name: {identity['name']} (pin one in names.json)")

    existing = conn.execute(
        "SELECT COUNT(*) FROM verses WHERE translation_id = ?", (tid,)
    ).fetchone()[0]
    if existing and not force:
        print(f"  {identity['abbr']:6} already imported ({existing} verses) — skipping")
        return 0
    if existing:
        conn.execute("DELETE FROM verses WHERE translation_id = ?", (tid,))
        conn.execute("DELETE FROM translations WHERE id = ?", (tid,))

    batch = []
    total = 0
    seen_refs = set()
    for entry in bundle.usx_entries():
        for row in rows_usx(ET.parse(bundle.open(entry)).getroot()):
            ref = row[:3]
            if ref in seen_refs:
                continue
            seen_refs.add(ref)
            batch.append((tid, *row))
            total += 1
            if len(batch) >= 20000:
                conn.executemany(
                    "INSERT INTO verses (translation_id, book, chapter, verse, text)"
                    " VALUES (?, ?, ?, ?, ?)", batch,
                )
                batch.clear()
    if batch:
        conn.executemany(
            "INSERT INTO verses (translation_id, book, chapter, verse, text)"
            " VALUES (?, ?, ?, ?, ?)", batch,
        )

    conn.execute(
        "INSERT OR REPLACE INTO translations"
        " (id, name, abbreviation, language, language_code) VALUES (?, ?, ?, ?, ?)",
        (tid, identity["name"], identity["abbr"], identity["language"], identity["iso"]),
    )
    conn.commit()
    print(f"  {identity['abbr']:6} {total:6} verses  {identity['name']}")
    return total


def discover(folder):
    """Zipped bundles (*.zip) plus extracted ones (folders holding metadata.xml)."""
    found = sorted(glob.glob(os.path.join(folder, "*.zip")))
    for base, dirs, files in os.walk(folder):
        if "metadata.xml" in files:
            found.append(base)
            dirs[:] = []
    return found


def show_translations(tids):
    """Add freshly imported versions to the app's visible list (if curated)."""
    if not os.path.exists(SETTINGS_PATH):
        return
    with open(SETTINGS_PATH, encoding="utf-8") as handle:
        settings = json.load(handle)
    visible = settings.get("visibleTranslationIds")
    if visible is None:                 # already "show everything"
        return
    merged = list(dict.fromkeys(visible + [t for t in tids if t not in visible]))
    if merged != visible:
        settings["visibleTranslationIds"] = merged
        with open(SETTINGS_PATH, "w", encoding="utf-8") as handle:
            json.dump(settings, handle, indent=2)
            handle.write("\n")
        print(f"  shown in selector: {', '.join(sorted(set(tids)))}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", default="tr", help="folder holding DBL bundles")
    ap.add_argument("--out", default=DEFAULT_OUT)
    ap.add_argument("--only", nargs="*", help="restrict to these translation ids")
    ap.add_argument("--force", action="store_true", help="re-import existing ones")
    ap.add_argument("--show", action="store_true",
                    help="also add the imported versions to the app's visible list")
    args = ap.parse_args()

    bundles = discover(args.dir)
    if not bundles:
        raise SystemExit(f"no DBL bundles (.zip or extracted) in {args.dir}")

    only = set(args.only or [])
    overrides = load_overrides()
    conn = sqlite3.connect(args.out)
    print(f"{len(bundles)} bundle(s) -> {args.out}")

    seen = set()
    imported = []
    total = 0
    for path in bundles:
        bundle, _, identity = read_identity(path, overrides)
        if identity is None or identity["tid"] in seen:
            continue
        seen.add(identity["tid"])
        if only and identity["tid"] not in only:
            print(f"  {identity['abbr']:6} not in --only; ignoring")
            continue
        count = import_bundle(conn, bundle, identity, args.force)
        if count:
            imported.append(identity["tid"])
            total += count

    finalize(conn)
    conn.close()
    if args.show and imported:
        show_translations(imported)
    print(f"done — {total} verses added; restart the app to see the new versions")


if __name__ == "__main__":
    main()
