#!/usr/bin/env python3
"""Import XML Bibles from a folder into the same SQLite database as the rest.

Two shapes are handled:

1. Zefania `XMLBIBLE` (most files):
     <XMLBIBLE biblename="ENGLISHESV">
       <BIBLEBOOK bnumber="1" bname="Genesis"><CHAPTER cnumber="1">
         <VERS vnumber="1">In the beginning…</VERS>

2. `<bible>` with numbered books (e.g. SwahiliSUVBible.xml):
     <bible translation="…" status="…"><testament name="Old">
       <book number="1"><chapter number="1">
         <verse number="1">Hapo mwanzo…</verse>

The version's display name is its file name, so keep the year in it. For files
that can't carry a year (or need a tidy abbreviation), add an entry to
`names.json` next to the XML files:

    { "SwahiliSUVBible.xml": { "abbr": "SUV", "name": "Swahili Union Version (1997)" } }

Usage:
    python3 bibles/import_zefania.py --dir tr
    python3 bibles/import_zefania.py --dir tr --force
"""

import argparse
import glob
import json
import os
import re
import sqlite3
import sys
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from import_ebible import DEFAULT_OUT, finalize  # noqa: E402

CANON = [
    "Genesis", "Exodus", "Leviticus", "Numbers", "Deuteronomy", "Joshua",
    "Judges", "Ruth", "1 Samuel", "2 Samuel", "1 Kings", "2 Kings",
    "1 Chronicles", "2 Chronicles", "Ezra", "Nehemiah", "Esther", "Job",
    "Psalms", "Proverbs", "Ecclesiastes", "Song of Solomon", "Isaiah",
    "Jeremiah", "Lamentations", "Ezekiel", "Daniel", "Hosea", "Joel", "Amos",
    "Obadiah", "Jonah", "Micah", "Nahum", "Habakkuk", "Zephaniah", "Haggai",
    "Zechariah", "Malachi", "Matthew", "Mark", "Luke", "John", "Acts",
    "Romans", "1 Corinthians", "2 Corinthians", "Galatians", "Ephesians",
    "Philippians", "Colossians", "1 Thessalonians", "2 Thessalonians",
    "1 Timothy", "2 Timothy", "Titus", "Philemon", "Hebrews", "James",
    "1 Peter", "2 Peter", "1 John", "2 John", "3 John", "Jude", "Revelation",
]
BY_LOWER = {b.lower(): b for b in CANON}
ALIASES = {
    "psalm": "Psalms",              # Zefania uses the singular
    "song of songs": "Song of Solomon",
    "canticles": "Song of Solomon",
    "revelation of john": "Revelation",
}

YEAR = re.compile(r"\((1[0-9]{3}|20[0-9]{2})\)")


def canon_book(name):
    if not name:
        return None
    key = name.strip().lower()
    return BY_LOWER.get(key) or ALIASES.get(key)


def as_int(value):
    try:
        return int(value)
    except (TypeError, ValueError):
        return None


def root_tag(path):
    """Tag of the document element, without parsing the whole file."""
    with open(path, encoding="utf-8", errors="replace") as handle:
        head = handle.read(800)
    body = head.split("?>", 1)[-1]
    match = re.search(r"<([A-Za-z_][\w.-]*)", body)
    return match.group(1).lower() if match else ""


def rows_zefania(path):
    book = None
    chapter = None
    for event, el in ET.iterparse(path, events=("start", "end")):
        if event == "start" and el.tag == "BIBLEBOOK":
            book = canon_book(el.get("bname"))
        elif event == "start" and el.tag == "CHAPTER":
            chapter = as_int(el.get("cnumber"))
        elif event == "end" and el.tag == "VERS":
            verse = as_int(el.get("vnumber"))
            text = "".join(el.itertext()).strip()
            if book and chapter and verse and text:
                yield book, chapter, verse, text
        if event == "end":
            el.clear()


def rows_numbered(path):
    """`<bible>` shape: books are numbered 1..66 across both testaments."""
    book = None
    chapter = None
    for event, el in ET.iterparse(path, events=("start", "end")):
        if event == "start" and el.tag == "book":
            number = as_int(el.get("number"))
            if number and 1 <= number <= len(CANON):
                book = CANON[number - 1]
            else:
                book = canon_book(el.get("name"))
        elif event == "start" and el.tag == "chapter":
            chapter = as_int(el.get("number")) or as_int(el.get("cnumber"))
        elif event == "end" and el.tag in ("verse", "VERS"):
            verse = as_int(el.get("number")) or as_int(el.get("vnumber"))
            text = "".join(el.itertext()).strip()
            if book and chapter and verse and text:
                yield book, chapter, verse, text
        if event == "end":
            el.clear()


def read_biblename(path):
    with open(path, encoding="utf-8", errors="replace") as handle:
        match = re.search(r'biblename="([^"]*)"', handle.read(800))
    return match.group(1).strip() if match else ""


def initials(stem):
    words = [w for w in re.findall(r"[A-Za-z]+", YEAR.sub("", stem))]
    words = [w for w in words if len(w) > 1 and w.lower() != "the"]
    return "".join(w[0] for w in words).upper()[:6]


def abbreviations(files):
    """`biblename` is `<LANGUAGE><ABBR>`; the language is the shared prefix."""
    names = [read_biblename(p) for p in files]
    shared = os.path.commonprefix(names) if all(names) else ""
    out = {}
    for path, raw in zip(files, names):
        stem = os.path.splitext(os.path.basename(path))[0]
        abbr = raw[len(shared):].upper() if len(shared) >= 3 else raw.upper()
        if not abbr or len(abbr) > 8:
            abbr = initials(stem)
        out[path] = abbr or "XML"
    return out


def import_file(conn, path, abbr, name, force):
    tid = abbr.lower()
    if not YEAR.search(name):
        print(f"  ! no year in the name: {name}")

    existing = conn.execute(
        "SELECT COUNT(*) FROM verses WHERE translation_id = ?", (tid,)
    ).fetchone()[0]
    if existing and not force:
        print(f"  {abbr:6} already imported ({existing} verses) — skipping")
        return 0
    if existing:
        conn.execute("DELETE FROM verses WHERE translation_id = ?", (tid,))
        conn.execute("DELETE FROM translations WHERE id = ?", (tid,))

    generator = rows_zefania if root_tag(path) == "xmlbible" else rows_numbered

    batch = []
    n = 0
    for row in generator(path):
        batch.append((tid, *row))
        n += 1
        if len(batch) >= 20000:
            conn.executemany(
                "INSERT INTO verses (translation_id, book, chapter, verse, text)"
                " VALUES (?, ?, ?, ?, ?)",
                batch,
            )
            batch.clear()
    if batch:
        conn.executemany(
            "INSERT INTO verses (translation_id, book, chapter, verse, text)"
            " VALUES (?, ?, ?, ?, ?)",
            batch,
        )

    conn.execute(
        "INSERT OR REPLACE INTO translations"
        " (id, name, abbreviation, language, language_code) VALUES (?, ?, ?, ?, ?)",
        (tid, name, abbr, "English" if "Swahili" not in name else "Kiswahili",
         "eng" if "Swahili" not in name else "swh"),
    )
    conn.commit()
    print(f"  {abbr:6} {n:6} verses  {name}")
    return n


def load_overrides(folder):
    path = os.path.join(folder, "names.json")
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", default="tr", help="folder holding the XML Bibles")
    ap.add_argument("--out", default=DEFAULT_OUT)
    ap.add_argument("--force", action="store_true", help="re-import existing ones")
    args = ap.parse_args()

    files = sorted(glob.glob(os.path.join(args.dir, "*.xml")))
    if not files:
        raise SystemExit(f"no XML files in {args.dir}")

    overrides = load_overrides(args.dir)
    derived = abbreviations(files)

    conn = sqlite3.connect(args.out)
    print(f"{len(files)} XML Bible(s) -> {args.out}")
    total = 0
    for path in files:
        base = os.path.basename(path)
        override = overrides.get(base, {})
        stem = os.path.splitext(base)[0]
        abbr = override.get("abbr") or derived[path]
        name = override.get("name") or stem
        total += import_file(conn, path, abbr, name, args.force)

    finalize(conn)
    conn.close()
    print(f"done — {total} verses added; restart the app to see the new versions")


if __name__ == "__main__":
    main()
