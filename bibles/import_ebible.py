#!/usr/bin/env python3
"""Import real Bible translations from eBible.org into a local SQLite database.

Only translations that eBible marks as redistributable are considered, and only
English (`eng`) and Swahili (`swh`) are imported.

Every version's display name must carry its year, e.g. `American Standard
Version (1901)`. eBible titles usually include one; when they don't, pin the
name in `names.json` next to this script, keyed by translation id:

    { "eng-kjv": { "name": "King James Version (1769)", "abbr": "KJV" } }

Any name that still has no `(YYYY)` is reported so it can be fixed.

Usage:
    python3 bibles/import_ebible.py                 # default output path
    python3 bibles/import_ebible.py --out /tmp/b.sqlite --force
    python3 bibles/import_ebible.py --only eng-kjv eng-web

The script is resumable: a translation already present in the database is
skipped unless --force is passed.
"""

import argparse
import csv
import io
import json
import os
import re
import sqlite3
import sys
import urllib.request
import zipfile

INDEX_URL = "https://ebible.org/Scriptures/translations.csv"
ZIP_URL = "https://ebible.org/Scriptures/{id}_vpl.zip"
LANGS = {"eng": "English", "swh": "Kiswahili"}

DEFAULT_OUT = os.path.expanduser(
    "~/Library/Application Support/com.amaniadam.anotes/bibles.sqlite"
)
DEFAULT_CACHE = os.path.expanduser("~/.cache/anotes-bibles")

# USFM/eBible book code -> canonical name used by the app's CANON table.
# eBible's verse-per-line files use their own variants (JOH, JAM, PHI, EZE,
# JOE, SOL, ...), so both spellings are accepted.
USFM = {
    "GEN": "Genesis", "EXO": "Exodus", "LEV": "Leviticus", "NUM": "Numbers",
    "DEU": "Deuteronomy", "JOS": "Joshua", "JDG": "Judges", "RUT": "Ruth",
    "1SA": "1 Samuel", "2SA": "2 Samuel", "1KI": "1 Kings", "2KI": "2 Kings",
    "1CH": "1 Chronicles", "2CH": "2 Chronicles", "EZR": "Ezra", "NEH": "Nehemiah",
    "EST": "Esther", "JOB": "Job", "PSA": "Psalms", "PRO": "Proverbs",
    "ECC": "Ecclesiastes", "SNG": "Song of Solomon", "SOL": "Song of Solomon",
    "ISA": "Isaiah", "JER": "Jeremiah", "LAM": "Lamentations",
    "EZK": "Ezekiel", "EZE": "Ezekiel", "DAN": "Daniel",
    "HOS": "Hosea", "JOL": "Joel", "JOE": "Joel", "AMO": "Amos",
    "OBA": "Obadiah", "JON": "Jonah", "MIC": "Micah", "NAM": "Nahum",
    "NAH": "Nahum",
    "HAB": "Habakkuk", "ZEP": "Zephaniah", "HAG": "Haggai",
    "ZEC": "Zechariah", "MAL": "Malachi",
    "MAT": "Matthew", "MRK": "Mark", "MAR": "Mark", "LUK": "Luke",
    "JHN": "John", "JOH": "John", "ACT": "Acts", "ROM": "Romans",
    "1CO": "1 Corinthians", "2CO": "2 Corinthians", "GAL": "Galatians",
    "EPH": "Ephesians", "PHP": "Philippians", "PHI": "Philippians",
    "COL": "Colossians", "1TH": "1 Thessalonians", "2TH": "2 Thessalonians",
    "1TI": "1 Timothy", "2TI": "2 Timothy", "TIT": "Titus", "PHM": "Philemon",
    "HEB": "Hebrews", "JAS": "James", "JAM": "James", "1PE": "1 Peter",
    "2PE": "2 Peter", "1JN": "1 John", "1JO": "1 John", "2JN": "2 John",
    "2JO": "2 John", "3JN": "3 John", "3JO": "3 John", "JUD": "Jude",
    "REV": "Revelation",
}

LINE = re.compile(r"^(\S+)\s+(\d+):(\d+)\s+(.*)$")
YEAR = re.compile(r"\((1[0-9]{3}|20[0-9]{2})\)")
NAMES_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "names.json")

SCHEMA = """
CREATE TABLE IF NOT EXISTS translations (
  id            TEXT PRIMARY KEY,
  name          TEXT NOT NULL,
  abbreviation  TEXT NOT NULL,
  language      TEXT NOT NULL,
  language_code TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS verses (
  translation_id TEXT NOT NULL,
  book           TEXT NOT NULL,
  chapter        INTEGER NOT NULL,
  verse          INTEGER NOT NULL,
  text           TEXT NOT NULL
);
"""

# Built after bulk insert (cheaper), and refreshed on demand with --reindex.
INDEXES = """
CREATE INDEX IF NOT EXISTS idx_verses_lookup
  ON verses (translation_id, book, chapter, verse);
CREATE INDEX IF NOT EXISTS idx_verses_ref
  ON verses (book, chapter, verse);
CREATE TABLE IF NOT EXISTS coverage (
  translation_id TEXT NOT NULL,
  book           TEXT NOT NULL,
  PRIMARY KEY (translation_id, book)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
"""


def finalize(conn):
    """Indexes + materialised lookups so the app never scans the whole table."""
    conn.executescript(INDEXES)
    conn.execute("DELETE FROM coverage")
    conn.execute(
        "INSERT INTO coverage (translation_id, book)"
        " SELECT DISTINCT translation_id, book FROM verses"
    )
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value)"
        " VALUES ('verses', CAST((SELECT COUNT(*) FROM verses) AS TEXT))"
    )
    conn.commit()
    conn.execute("ANALYZE")
    conn.commit()


def prune(conn, keep):
    """Delete every translation except `keep`, then reclaim the space."""
    keep = list(dict.fromkeys(keep))
    present = [r[0] for r in conn.execute("SELECT id FROM translations")]
    unknown = [k for k in keep if k not in present]
    if unknown:
        raise SystemExit(f"not in the database: {', '.join(unknown)}")
    if not keep:
        raise SystemExit("refusing to prune everything — pass at least one id")

    doomed = [t for t in present if t not in keep]
    holder = ",".join("?" for _ in keep)
    conn.execute(f"DELETE FROM verses WHERE translation_id NOT IN ({holder})", keep)
    conn.execute(f"DELETE FROM translations WHERE id NOT IN ({holder})", keep)
    conn.commit()
    finalize(conn)
    conn.execute("VACUUM")
    conn.commit()

    print(f"kept   : {', '.join(keep)}")
    print(f"removed: {len(doomed)} translation(s)")
    print(
        "now holds",
        conn.execute("SELECT COUNT(*) FROM translations").fetchone()[0],
        "translations,",
        conn.execute("SELECT COUNT(*) FROM verses").fetchone()[0],
        "verses",
    )


def fetch(url, path):
    """Download url to path (cached)."""
    if os.path.exists(path) and os.path.getsize(path) > 0:
        return path
    os.makedirs(os.path.dirname(path), exist_ok=True)
    req = urllib.request.Request(url, headers={"User-Agent": "anotes-importer"})
    with urllib.request.urlopen(req, timeout=120) as resp, open(path, "wb") as out:
        while True:
            chunk = resp.read(65536)
            if not chunk:
                break
            out.write(chunk)
    return path


def catalogue(cache):
    path = fetch(INDEX_URL, os.path.join(cache, "translations.csv"))
    with open(path, encoding="utf-8-sig", newline="") as handle:
        rows = list(csv.DictReader(handle))
    return [
        r for r in rows
        if r.get("Redistributable") == "True" and r.get("languageCode") in LANGS
    ]


def abbreviation(row):
    """A short tag for the display, e.g. eng-kjv -> KJV, engwebp -> WEBP."""
    tid = row["translationId"]
    for prefix in ("eng-", "eng", "swh-", "swh"):
        if tid.startswith(prefix) and len(tid) > len(prefix):
            core = tid[len(prefix):].strip("-")
            if core and not core[0].isdigit():
                return core.upper()[:10]
    return tid.upper()[:10]


def parse_vpl(raw):
    """Yield (book, chapter, verse, text) for every recognisable verse."""
    for line in raw.splitlines():
        line = line.strip()
        if not line:
            continue
        match = LINE.match(line)
        if not match:
            continue
        code, chapter, verse, text = match.groups()
        book = USFM.get(code.upper())
        if not book or verse == "0":
            continue
        yield book, int(chapter), int(verse), text


def load_name_overrides():
    """Optional per-translation name/abbr pins, keyed by translation id."""
    if not os.path.exists(NAMES_PATH):
        return {}
    with open(NAMES_PATH, encoding="utf-8") as handle:
        return json.load(handle)


def import_one(conn, row, cache, overrides=None):
    tid = row["translationId"]
    override = (overrides or {}).get(tid, {})
    zip_path = fetch(ZIP_URL.format(id=tid), os.path.join(cache, f"{tid}_vpl.zip"))

    with zipfile.ZipFile(zip_path) as archive:
        entry = next(n for n in archive.namelist() if n.endswith("_vpl.txt"))
        raw = archive.read(entry).decode("utf-8", errors="replace")

    verses = list(parse_vpl(raw))
    conn.executemany(
        "INSERT INTO verses (translation_id, book, chapter, verse, text)"
        " VALUES (?, ?, ?, ?, ?)",
        [(tid, b, c, v, t) for b, c, v, t in verses],
    )
    display_name = override.get("name") or row["title"]
    if not YEAR.search(display_name):
        print(f"  ! no year in the name: {display_name} (pin one in names.json)",
              file=sys.stderr)

    conn.execute(
        "INSERT OR REPLACE INTO translations"
        " (id, name, abbreviation, language, language_code) VALUES (?, ?, ?, ?, ?)",
        (tid, display_name, override.get("abbr") or abbreviation(row),
         LANGS[row["languageCode"]], row["languageCode"]),
    )
    return len(verses)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=DEFAULT_OUT)
    ap.add_argument("--cache", default=DEFAULT_CACHE)
    ap.add_argument("--only", nargs="*", help="restrict to these translation ids")
    ap.add_argument("--force", action="store_true", help="re-import existing ones")
    ap.add_argument(
        "--reindex",
        action="store_true",
        help="only rebuild indexes + coverage for an existing database",
    )
    ap.add_argument(
        "--keep",
        nargs="*",
        default=None,
        help="prune the database to only these translation ids",
    )
    args = ap.parse_args()

    os.makedirs(os.path.dirname(args.out), exist_ok=True)
    conn = sqlite3.connect(args.out)

    if args.keep is not None:
        print(f"pruning {args.out}")
        conn.executescript(SCHEMA)
        prune(conn, args.keep)
        conn.close()
        return

    if args.reindex:
        print(f"reindexing {args.out}")
        conn.executescript(SCHEMA)
        finalize(conn)
        print(
            "done — coverage rows:",
            conn.execute("SELECT COUNT(*) FROM coverage").fetchone()[0],
        )
        conn.close()
        return

    rows = catalogue(args.cache)
    if args.only:
        rows = [r for r in rows if r["translationId"] in set(args.only)]
    rows.sort(key=lambda r: (r["languageCode"], r["translationId"]))

    print(f"{len(rows)} translation(s) to consider -> {args.out}")
    overrides = load_name_overrides()
    done = 0
    for i, row in enumerate(rows, 1):
        tid = row["translationId"]
        existing = conn.execute(
            "SELECT COUNT(*) FROM verses WHERE translation_id = ?", (tid,)
        ).fetchone()[0]
        if existing and not args.force:
            print(f"[{i}/{len(rows)}] {tid:16} already imported ({existing} verses)")
            continue
        if existing:
            conn.execute("DELETE FROM verses WHERE translation_id = ?", (tid,))
            conn.execute("DELETE FROM translations WHERE id = ?", (tid,))
        try:
            n = import_one(conn, row, args.cache, overrides)
            conn.commit()
            done += 1
            print(f"[{i}/{len(rows)}] {tid:16} {n:6} verses  {row['title'][:44]}")
        except Exception as exc:  # keep going — one bad file shouldn't stop all
            conn.rollback()
            print(f"[{i}/{len(rows)}] {tid:16} FAILED: {exc}", file=sys.stderr)

    total = conn.execute("SELECT COUNT(*) FROM translations").fetchone()[0]
    verses = conn.execute("SELECT COUNT(*) FROM verses").fetchone()[0]
    finalize(conn)
    conn.close()
    print(f"imported {done}; database now has {total} translations, {verses} verses")


if __name__ == "__main__":
    main()
