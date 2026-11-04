use serde::{Deserialize, Serialize};

// ── Types ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Translation {
    pub id: String,
    pub name: String,
    pub abbreviation: String,
    pub language: String,
    pub language_code: String,
}

#[derive(Debug, Clone)]
pub struct Verse {
    pub translation_id: String,
    pub book: String,
    pub chapter: u32,
    pub verse: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayMode {
    Parallel,
    Single,
    Compare,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayLine {
    pub translation_id: String,
    pub abbreviation: String,
    pub language: String,
    /// Book, chapter and verse in that version's own language — `Yohana 3:16`
    /// for Swahili, `John 3:16` for English.
    pub reference: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayPayload {
    pub reference: String,
    pub mode: DisplayMode,
    pub lines: Vec<DisplayLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub reference: String,
    pub translation_id: String,
    pub abbreviation: String,
    pub text: String,
    pub score: u32,
}

#[derive(Debug, Clone)]
pub struct ParsedReference {
    pub book: String,
    pub chapter: u32,
    pub verse_start: Option<u32>,
    pub verse_end: Option<u32>,
}

// ── Reference parser ─────────────────────────────────────────────────────

/// Canonical name + recognised abbreviations. Lowercased, punctuation
/// stripped during matching, so `"1 Cor."`, `"1cor"` and `"1 Corinthians"`
/// all resolve. Every book in [`CANON`] must appear here — `every_canon_book_
/// resolves` enforces it.
const BOOKS: &[(&str, &[&str])] = &[
    ("Genesis", &["gen", "ge", "gn"]),
    ("Exodus", &["ex", "exo", "exod"]),
    ("Leviticus", &["lev", "le", "lv"]),
    ("Numbers", &["num", "nu", "nm"]),
    ("Deuteronomy", &["deut", "deu", "de", "dt"]),
    ("Joshua", &["josh", "jos", "jsh"]),
    ("Judges", &["judg", "jdg", "jg"]),
    ("Ruth", &["ruth", "rut", "rth", "ru"]),
    ("1 Samuel", &["1 sam", "1sam", "1sa", "1sm"]),
    ("2 Samuel", &["2 sam", "2sam", "2sa", "2sm"]),
    ("1 Kings", &["1 kgs", "1kgs", "1ki", "1kg"]),
    ("2 Kings", &["2 kgs", "2kgs", "2ki", "2kg"]),
    (
        "1 Chronicles",
        &["1 chr", "1chr", "1ch", "1 chron", "1chron"],
    ),
    (
        "2 Chronicles",
        &["2 chr", "2chr", "2ch", "2 chron", "2chron"],
    ),
    ("Ezra", &["ezr", "ezra"]),
    ("Nehemiah", &["neh", "ne"]),
    ("Esther", &["est", "esth"]),
    ("Job", &["job", "jb"]),
    ("Psalms", &["ps", "psa", "psalm", "pslm", "psalms"]),
    ("Proverbs", &["prov", "pro", "pr"]),
    ("Ecclesiastes", &["eccl", "ecc", "ec", "qoheleth"]),
    (
        "Song of Solomon",
        &["song", "sng", "sos", "song of songs", "canticles"],
    ),
    ("Isaiah", &["isa", "is"]),
    ("Jeremiah", &["jer", "je", "jr"]),
    ("Lamentations", &["lam", "la"]),
    ("Ezekiel", &["ezek", "eze", "ezk"]),
    ("Daniel", &["dan", "da", "dn"]),
    ("Hosea", &["hos", "ho"]),
    ("Joel", &["joel", "joe", "jl"]),
    ("Amos", &["amos", "amo", "am"]),
    ("Obadiah", &["obad", "oba", "ob"]),
    ("Jonah", &["jonah", "jon", "jnh"]),
    ("Micah", &["mic", "mc"]),
    ("Nahum", &["nah", "na"]),
    ("Habakkuk", &["hab", "hb"]),
    ("Zephaniah", &["zeph", "zep", "zp"]),
    ("Haggai", &["hag", "hg"]),
    ("Zechariah", &["zech", "zec", "zc"]),
    ("Malachi", &["mal", "ml"]),
    ("Matthew", &["matt", "mat", "mt"]),
    ("Mark", &["mark", "mar", "mk", "mr"]),
    ("Luke", &["luke", "luk", "lk", "lu"]),
    ("John", &["john", "joh", "jn", "jhn"]),
    ("Acts", &["acts", "act", "ac"]),
    ("Romans", &["rom", "ro", "rm"]),
    ("1 Corinthians", &["1 cor", "1cor", "1co"]),
    ("2 Corinthians", &["2 cor", "2cor", "2co"]),
    ("Galatians", &["gal", "ga"]),
    ("Ephesians", &["eph", "ep"]),
    ("Philippians", &["phil", "phi", "php"]),
    ("Colossians", &["col"]),
    ("1 Thessalonians", &["1 thess", "1thess", "1thes", "1th"]),
    ("2 Thessalonians", &["2 thess", "2thess", "2thes", "2th"]),
    ("1 Timothy", &["1 tim", "1tim", "1ti"]),
    ("2 Timothy", &["2 tim", "2tim", "2ti"]),
    ("Titus", &["titus", "tit"]),
    ("Philemon", &["philem", "phm", "phlm"]),
    ("Hebrews", &["heb", "he"]),
    ("James", &["jas", "jam"]),
    ("1 Peter", &["1 pet", "1pet", "1pe"]),
    ("2 Peter", &["2 pet", "2pet", "2pe"]),
    ("1 John", &["1 john", "1john", "1jo", "1jn"]),
    ("2 John", &["2 john", "2john", "2jo", "2jn"]),
    ("3 John", &["3 john", "3john", "3jo", "3jn"]),
    ("Jude", &["jude", "jud", "jde"]),
    ("Revelation", &["rev", "re", "apocalypse"]),
];

fn normalize(s: &str) -> String {
    // Ignore spaces as well, so `1 yoh` and `1yoh` are the same reference.
    s.to_lowercase().replace('.', "").replace(' ', "")
}

/// Swahili short codes, as spoken and typed in the services. Three letters
/// from the book's distinctive name; four where two books would collide
/// (`math` / `mate`); a leading digit for numbered books (`1yoh`).
const SWAHILI_SHORT: &[(&str, &str)] = &[
    // Agano la Kale
    ("mwa", "Genesis"),
    ("kut", "Exodus"),
    ("wal", "Leviticus"),
    ("law", "Leviticus"),
    ("hes", "Numbers"),
    ("kum", "Deuteronomy"),
    ("yos", "Joshua"),
    ("amu", "Judges"),
    ("rut", "Ruth"),
    ("1sam", "1 Samuel"),
    ("2sam", "2 Samuel"),
    ("1fal", "1 Kings"),
    ("2fal", "2 Kings"),
    ("1nya", "1 Chronicles"),
    ("2nya", "2 Chronicles"),
    ("ezr", "Ezra"),
    ("neh", "Nehemiah"),
    ("est", "Esther"),
    ("ayu", "Job"),
    ("zab", "Psalms"),
    ("mit", "Proverbs"),
    ("mhu", "Ecclesiastes"),
    ("wim", "Song of Solomon"),
    ("isa", "Isaiah"),
    ("yer", "Jeremiah"),
    ("mao", "Lamentations"),
    ("eze", "Ezekiel"),
    ("dan", "Daniel"),
    ("hos", "Hosea"),
    ("yoe", "Joel"),
    ("amo", "Amos"),
    ("oba", "Obadiah"),
    ("yon", "Jonah"),
    ("mik", "Micah"),
    ("nah", "Nahum"),
    ("hab", "Habakkuk"),
    ("sef", "Zephaniah"),
    ("hag", "Haggai"),
    ("zek", "Zechariah"),
    ("mal", "Malachi"),
    // Agano Jipya
    ("math", "Matthew"),
    ("mar", "Mark"),
    ("luk", "Luke"),
    ("yoh", "John"),
    ("mate", "Acts"),
    ("rum", "Romans"),
    ("1kor", "1 Corinthians"),
    ("2kor", "2 Corinthians"),
    ("gal", "Galatians"),
    ("efe", "Ephesians"),
    ("fili", "Philippians"),
    ("kol", "Colossians"),
    ("1the", "1 Thessalonians"),
    ("2the", "2 Thessalonians"),
    ("1tim", "1 Timothy"),
    ("2tim", "2 Timothy"),
    ("tit", "Titus"),
    ("file", "Philemon"),
    ("ebr", "Hebrews"),
    ("yak", "James"),
    ("1pet", "1 Peter"),
    ("2pet", "2 Peter"),
    ("1yoh", "1 John"),
    ("2yoh", "2 John"),
    ("3yoh", "3 John"),
    ("yud", "Jude"),
    ("ufu", "Revelation"),
];

fn resolve_book(raw: &str) -> Option<&'static str> {
    let needle = normalize(raw);
    if let Some((canon, _)) = BOOKS.iter().find(|(canon, aliases)| {
        normalize(canon) == needle || aliases.iter().any(|a| normalize(a) == needle)
    }) {
        return Some(canon);
    }
    SWAHILI_SHORT
        .iter()
        .find(|(code, _)| normalize(code) == needle)
        .map(|(_, canon)| *canon)
}

/// Like [`parse_reference`], but only accepts the Swahili short codes above,
/// so the search box can tell a short reference from an arbitrary search.
pub fn parse_short_reference(input: &str) -> Option<ParsedReference> {
    let parsed = parse_reference(input)?;
    let (head, _) = split_ref(input.trim());
    let head = head.trim();
    let digit_start = head
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    let code = normalize(head[..digit_start].trim());
    SWAHILI_SHORT
        .iter()
        .any(|(short, canon)| normalize(short) == code && *canon == parsed.book)
        .then_some(parsed)
}

/// Splits `"John 3:16-18"` on the first `:` or `.` sitting between digits.
fn split_ref(input: &str) -> (String, Option<String>) {
    let bytes = input.as_bytes();
    let sep = (1..bytes.len().saturating_sub(1)).find(|&i| {
        matches!(bytes[i], b':' | b'.')
            && bytes[i - 1].is_ascii_digit()
            && bytes[i + 1].is_ascii_digit()
    });
    match sep {
        Some(i) => (input[..i].to_string(), Some(input[i + 1..].to_string())),
        None => (input.to_string(), None),
    }
}

fn parse_span(raw: &str) -> Option<(Option<u32>, Option<u32>)> {
    // Accept an en/em dash as a range separator, like a keyboard or ASR may emit.
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '–' || c == '—' { '-' } else { c })
        .collect();
    let mut parts = cleaned.split('-');
    let start = parts.next()?.parse::<u32>().ok()?;
    let end = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(start);
    // Keep the passage ordered even if it was spoken backwards.
    Some((Some(start.min(end)), Some(start.max(end))))
}

pub fn parse_reference(input: &str) -> Option<ParsedReference> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (head, verse_part) = split_ref(trimmed);
    let head = head.trim();
    let digit_start = head
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    let book_raw = head[..digit_start].trim();
    let chapter: u32 = head[digit_start..].trim().parse().ok()?;

    let (verse_start, verse_end) = match verse_part {
        Some(raw) => parse_span(&raw)?,
        None => (None, None),
    };

    Some(ParsedReference {
        book: resolve_book(book_raw)?.to_string(),
        chapter,
        verse_start,
        verse_end,
    })
}

pub fn format_reference(p: &ParsedReference) -> String {
    match (p.verse_start, p.verse_end) {
        (Some(s), Some(e)) if s != e => format!("{} {}:{}-{}", p.book, p.chapter, s, e),
        (Some(s), _) => format!("{} {}:{}", p.book, p.chapter, s),
        (None, _) => format!("{} {}", p.book, p.chapter),
    }
}

// ── Store trait (SQLite swaps in behind this) ────────────────────────────

pub trait ScriptureStore: Send + Sync {
    fn translations(&self) -> Vec<Translation>;
    fn lookup(&self, parsed: &ParsedReference, translation_ids: &[String]) -> Vec<Verse>;
    fn search(&self, query: &str, translation_ids: &[String], limit: usize) -> Vec<SearchHit>;
    /// Which books each translation actually has text for (id, books).
    fn books_by_translation(&self) -> Vec<(String, Vec<String>)>;
    /// Which translations have text for one exact reference.
    fn translations_for_reference(&self, parsed: &ParsedReference) -> Vec<String>;
    /// "sqlite" for the imported database, "seed" for the built-in sample.
    fn provider(&self) -> &'static str;
    /// Total verses held by this store.
    fn verse_count(&self) -> usize;
}

// ── In-memory implementation ─────────────────────────────────────────────

pub struct InMemoryStore {
    translations: Vec<Translation>,
    verses: Vec<Verse>,
}

impl InMemoryStore {
    pub fn new() -> Self {
        Self {
            translations: seed_translations(),
            verses: seed_verses(),
        }
    }
}

impl ScriptureStore for InMemoryStore {
    fn translations(&self) -> Vec<Translation> {
        self.translations.clone()
    }

    fn provider(&self) -> &'static str {
        "seed"
    }

    fn verse_count(&self) -> usize {
        self.verses.len()
    }

    fn translations_for_reference(&self, p: &ParsedReference) -> Vec<String> {
        let (start, end) = span(p);
        let mut ids: Vec<String> = self
            .verses
            .iter()
            .filter(|v| v.book == p.book && v.chapter == p.chapter)
            .filter(|v| v.verse >= start && v.verse <= end)
            .map(|v| v.translation_id.clone())
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    fn books_by_translation(&self) -> Vec<(String, Vec<String>)> {
        let mut map: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
            Default::default();
        for v in &self.verses {
            map.entry(v.translation_id.clone())
                .or_default()
                .insert(v.book.clone());
        }
        map.into_iter()
            .map(|(id, books)| (id, books.into_iter().collect()))
            .collect()
    }

    fn lookup(&self, p: &ParsedReference, ids: &[String]) -> Vec<Verse> {
        let active = active_ids(ids, &self.translations);
        self.verses
            .iter()
            .filter(|v| active.iter().any(|id| id == &v.translation_id))
            .filter(|v| v.book == p.book && v.chapter == p.chapter)
            .filter(|v| match p.verse_start {
                Some(s) => {
                    let e = p.verse_end.unwrap_or(s);
                    v.verse >= s && v.verse <= e
                }
                None => true,
            })
            .cloned()
            .collect()
    }

    fn search(&self, query: &str, ids: &[String], limit: usize) -> Vec<SearchHit> {
        // Reference lookup short-circuits text search.
        if let Some(parsed) = parse_reference(query) {
            let reference = format_reference(&parsed);
            let hits: Vec<SearchHit> = self
                .lookup(&parsed, ids)
                .into_iter()
                .map(|v| SearchHit {
                    reference: reference.clone(),
                    translation_id: v.translation_id.clone(),
                    abbreviation: abbrev(&v.translation_id, &self.translations),
                    text: v.text,
                    score: 1000,
                })
                .collect();
            if !hits.is_empty() {
                return hits.into_iter().take(limit).collect();
            }
        }

        // Full-text search.
        let needle = query.to_lowercase();
        let tokens: Vec<&str> = needle.split_whitespace().collect();
        if tokens.is_empty() {
            return Vec::new();
        }

        let active = active_ids(ids, &self.translations);
        let mut hits: Vec<SearchHit> = self
            .verses
            .iter()
            .filter(|v| active.iter().any(|id| id == &v.translation_id))
            .filter_map(|v| {
                let hay = v.text.to_lowercase();
                if !tokens.iter().all(|t| hay.contains(t)) {
                    return None;
                }
                let phrase = if hay.contains(&needle) { 10 } else { 0 };
                let occurrences = hay.matches(tokens[0]).count() as u32;
                Some(SearchHit {
                    reference: format!("{} {}:{}", v.book, v.chapter, v.verse),
                    translation_id: v.translation_id.clone(),
                    abbreviation: abbrev(&v.translation_id, &self.translations),
                    text: v.text.clone(),
                    score: phrase + occurrences,
                })
            })
            .collect();

        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.reference.cmp(&b.reference))
        });
        hits.truncate(limit);
        hits
    }
}

// ── SQLite implementation ────────────────────────────────────────────────
//
// The importer (`bibles/import_ebible.py`) writes one row per verse into
// `<config>/bibles.sqlite`. When that file exists it becomes the live store.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, params_from_iter, types::Value, Connection};

/// Inclusive verse span for a parsed reference (whole chapter when unbounded).
fn span(p: &ParsedReference) -> (u32, u32) {
    match p.verse_start {
        Some(s) => (s, p.verse_end.unwrap_or(s)),
        None => (0, u32::MAX),
    }
}

pub struct SqliteStore {
    conn: Mutex<Connection>,
    translations: Vec<Translation>,
    verses: usize,
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;

        // Tuning: this is a read-mostly, multi-megabyte database.
        //   WAL      — readers never block, better concurrency
        //   mmap     — let SQLite map the file instead of read() calls
        //   cache    — 64 MB page cache keeps hot pages resident
        let _ = conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-65536; PRAGMA mmap_size=268435456;",
        );

        let translations = load_translations(&conn)?;
        if translations.is_empty() {
            return Err("bible database has no translations".into());
        }

        // Prefer the count the importer stashed; only count if it's missing.
        let verses: i64 = conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM meta WHERE key = 'verses'",
                [],
                |r| r.get(0),
            )
            .or_else(|_| conn.query_row("SELECT COUNT(*) FROM verses", [], |r| r.get(0)))
            .unwrap_or(0);

        Ok(Self {
            conn: Mutex::new(conn),
            translations,
            verses: verses.max(0) as usize,
        })
    }
}

fn load_translations(conn: &Connection) -> Result<Vec<Translation>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, abbreviation, language, language_code \
             FROM translations ORDER BY language_code, name",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Translation {
                id: r.get(0)?,
                name: r.get(1)?,
                abbreviation: r.get(2)?,
                language: r.get(3)?,
                language_code: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

/// `?, ?, ?` for an IN clause.
fn placeholders(n: usize) -> String {
    std::iter::repeat("?").take(n).collect::<Vec<_>>().join(",")
}

impl ScriptureStore for SqliteStore {
    fn translations(&self) -> Vec<Translation> {
        self.translations.clone()
    }

    fn provider(&self) -> &'static str {
        "sqlite"
    }

    fn verse_count(&self) -> usize {
        self.verses
    }

    fn translations_for_reference(&self, p: &ParsedReference) -> Vec<String> {
        let (start, end) = span(p);
        let conn = match self.conn.lock() {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };

        // Pin the book/chapter-first index: without the hint SQLite picks a
        // skip-scan over the translation_id index (~55 ms instead of ~0.2 ms).
        // The unhinted statement is the fallback for older databases.
        let statements = [
            "SELECT DISTINCT translation_id FROM verses INDEXED BY idx_verses_ref \
             WHERE book = ? AND chapter = ? AND verse >= ? AND verse <= ?",
            "SELECT DISTINCT translation_id FROM verses \
             WHERE book = ? AND chapter = ? AND verse >= ? AND verse <= ?",
        ];

        for sql in statements {
            let Ok(mut stmt) = conn.prepare(sql) else {
                continue;
            };
            let rows = stmt.query_map(
                params![p.book, p.chapter as i64, start as i64, end as i64],
                |r| r.get::<_, String>(0),
            );
            match rows {
                Ok(iter) => return iter.filter_map(|r| r.ok()).collect(),
                Err(_) => continue,
            }
        }
        Vec::new()
    }

    fn books_by_translation(&self) -> Vec<(String, Vec<String>)> {
        let conn = match self.conn.lock() {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };

        // The importer materialises this into a ~3k-row table; scanning the
        // 1.3M-row verses table instead costs ~900 ms.
        if let Ok(mut stmt) =
            conn.prepare("SELECT translation_id, book FROM coverage ORDER BY translation_id, book")
        {
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
            if let Ok(iter) = rows {
                let mut map: std::collections::BTreeMap<String, Vec<String>> = Default::default();
                for (id, book) in iter.flatten() {
                    map.entry(id).or_default().push(book);
                }
                if !map.is_empty() {
                    return map.into_iter().collect();
                }
            }
        }

        // Fallback for databases imported before `coverage` existed.
        let mut stmt = match conn.prepare(
            "SELECT DISTINCT translation_id, book FROM verses ORDER BY translation_id, book",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        let mut map: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        if let Ok(iter) = rows {
            for (id, book) in iter.flatten() {
                map.entry(id).or_default().push(book);
            }
        }
        map.into_iter().collect()
    }

    fn lookup(&self, p: &ParsedReference, ids: &[String]) -> Vec<Verse> {
        let active = active_ids(ids, &self.translations);
        if active.is_empty() {
            return Vec::new();
        }
        let (start, end) = match p.verse_start {
            Some(s) => (s, p.verse_end.unwrap_or(s)),
            None => (0, u32::MAX),
        };
        let sql = format!(
            "SELECT translation_id, book, chapter, verse, text FROM verses \
             WHERE translation_id IN ({}) AND book = ? AND chapter = ? \
             AND verse >= ? AND verse <= ? ORDER BY verse",
            placeholders(active.len())
        );

        let mut args: Vec<Value> = active.iter().map(|id| Value::Text(id.clone())).collect();
        args.push(Value::Text(p.book.clone()));
        args.push(Value::Integer(p.chapter as i64));
        args.push(Value::Integer(start as i64));
        args.push(Value::Integer(end as i64));

        let conn = match self.conn.lock() {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };
        let mut stmt = match conn.prepare(&sql) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params_from_iter(args), |r| {
            Ok(Verse {
                translation_id: r.get(0)?,
                book: r.get(1)?,
                chapter: r.get(2)?,
                verse: r.get(3)?,
                text: r.get(4)?,
            })
        });
        match rows {
            Ok(it) => it.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    fn search(&self, query: &str, ids: &[String], limit: usize) -> Vec<SearchHit> {
        // A reference like "John 3:16" short-circuits the text search.
        if let Some(parsed) = parse_reference(query) {
            let reference = format_reference(&parsed);
            let hits: Vec<SearchHit> = self
                .lookup(&parsed, ids)
                .into_iter()
                .map(|v| SearchHit {
                    reference: reference.clone(),
                    translation_id: v.translation_id.clone(),
                    abbreviation: abbrev(&v.translation_id, &self.translations),
                    text: v.text,
                    score: 1000,
                })
                .collect();
            if !hits.is_empty() {
                return hits.into_iter().take(limit).collect();
            }
        }

        let needle = query.trim().to_lowercase();
        let tokens: Vec<String> = needle.split_whitespace().map(str::to_string).collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let active = active_ids(ids, &self.translations);
        if active.is_empty() {
            return Vec::new();
        }

        let mut sql = format!(
            "SELECT translation_id, book, chapter, verse, text FROM verses \
             WHERE translation_id IN ({}) AND (",
            placeholders(active.len())
        );
        for i in 0..tokens.len() {
            if i > 0 {
                sql.push_str(" AND ");
            }
            sql.push_str("LOWER(text) LIKE ?");
        }
        sql.push_str(") LIMIT ?");

        let mut args: Vec<Value> = active.iter().map(|id| Value::Text(id.clone())).collect();
        for token in &tokens {
            args.push(Value::Text(format!("%{}%", token)));
        }
        // Pull a generous candidate set, score it here, then trim to `limit`.
        args.push(Value::Integer((limit.saturating_mul(20).max(200)) as i64));

        let conn = match self.conn.lock() {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };
        let mut stmt = match conn.prepare(&sql) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params_from_iter(args), |r| {
            Ok(Verse {
                translation_id: r.get(0)?,
                book: r.get(1)?,
                chapter: r.get(2)?,
                verse: r.get(3)?,
                text: r.get(4)?,
            })
        });
        let found: Vec<Verse> = match rows {
            Ok(it) => it.filter_map(|r| r.ok()).collect(),
            Err(_) => return Vec::new(),
        };

        let mut hits: Vec<SearchHit> = found
            .into_iter()
            .map(|v| {
                let hay = v.text.to_lowercase();
                let phrase = if hay.contains(&needle) { 10 } else { 0 };
                let occurrences = hay.matches(&tokens[0]).count() as u32;
                SearchHit {
                    reference: format!("{} {}:{}", v.book, v.chapter, v.verse),
                    translation_id: v.translation_id.clone(),
                    abbreviation: abbrev(&v.translation_id, &self.translations),
                    text: v.text,
                    score: phrase + occurrences,
                }
            })
            .collect();

        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.reference.cmp(&b.reference))
        });
        hits.truncate(limit);
        hits
    }
}

fn active_ids(requested: &[String], all: &[Translation]) -> Vec<String> {
    if requested.is_empty() {
        all.iter().map(|t| t.id.clone()).collect()
    } else {
        requested
            .iter()
            .filter(|id| all.iter().any(|t| &t.id == *id))
            .cloned()
            .collect()
    }
}

fn abbrev(id: &str, all: &[Translation]) -> String {
    all.iter()
        .find(|t| t.id == id)
        .map(|t| t.abbreviation.clone())
        .unwrap_or_else(|| id.to_uppercase())
}

/// Swahili book names, in canon order, aligned with `CANON`.
const SWAHILI_NAMES: &[&str] = &[
    "Mwanzo",
    "Kutoka",
    "Mambo ya Walawi",
    "Hesabu",
    "Kumbukumbu la Torati",
    "Yoshua",
    "Waamuzi",
    "Ruthu",
    "1 Samweli",
    "2 Samweli",
    "1 Wafalme",
    "2 Wafalme",
    "1 Mambo ya Nyakati",
    "2 Mambo ya Nyakati",
    "Ezra",
    "Nehemia",
    "Esta",
    "Ayubu",
    "Zaburi",
    "Mithali",
    "Mhubiri",
    "Wimbo Ulio Bora",
    "Isaya",
    "Yeremia",
    "Maombolezo",
    "Ezekieli",
    "Danieli",
    "Hosea",
    "Yoeli",
    "Amosi",
    "Obadia",
    "Yona",
    "Mika",
    "Nahumu",
    "Habakuki",
    "Sefania",
    "Hagai",
    "Zekaria",
    "Malaki",
    "Mathayo",
    "Marko",
    "Luka",
    "Yohana",
    "Matendo ya Mitume",
    "Warumi",
    "1 Wakorintho",
    "2 Wakorintho",
    "Wagalatia",
    "Waefeso",
    "Wafilipi",
    "Wakolosai",
    "1 Wathesalonike",
    "2 Wathesalonike",
    "1 Timotheo",
    "2 Timotheo",
    "Tito",
    "Filemoni",
    "Waebrania",
    "Yakobo",
    "1 Petro",
    "2 Petro",
    "1 Yohana",
    "2 Yohana",
    "3 Yohana",
    "Yuda",
    "Ufunuo",
];

/// The book name in the version's language (only Swahili is localised today).
fn localized_book(book: &str, meta: Option<&Translation>) -> String {
    let swahili = meta
        .map(|t| {
            t.language_code.eq_ignore_ascii_case("swh")
                || t.language.to_lowercase().contains("kiswahili")
                || t.language.to_lowercase().contains("swahili")
        })
        .unwrap_or(false);
    if !swahili {
        return book.to_string();
    }
    CANON
        .iter()
        .position(|(name, _, _, _)| *name == book)
        .and_then(|index| SWAHILI_NAMES.get(index))
        .map(|name| (*name).to_string())
        .unwrap_or_else(|| book.to_string())
}

/// Groups verses into one `DisplayLine` per translation, preserving request order.
pub fn group_lines(found: &[Verse], order: &[String], all: &[Translation]) -> Vec<DisplayLine> {
    let mut lines = Vec::new();
    for tid in order {
        let verses: Vec<&Verse> = found.iter().filter(|v| &v.translation_id == tid).collect();
        if verses.is_empty() {
            continue;
        }

        let mut text = String::new();
        for (index, verse) in verses.iter().enumerate() {
            if index > 0 {
                text.push(' ');
            }
            text.push_str(&verse.text);
        }

        let first = verses[0];
        let start = verses.iter().map(|v| v.verse).min().unwrap_or(first.verse);
        let end = verses.iter().map(|v| v.verse).max().unwrap_or(first.verse);
        let meta = all.iter().find(|t| &t.id == tid);
        let book = localized_book(&first.book, meta);
        let reference = if start == end {
            format!("{book} {}:{start}", first.chapter)
        } else {
            format!("{book} {}:{start}-{end}", first.chapter)
        };

        lines.push(DisplayLine {
            translation_id: tid.clone(),
            abbreviation: meta.map(|t| t.abbreviation.clone()).unwrap_or_default(),
            language: meta.map(|t| t.language.clone()).unwrap_or_default(),
            reference,
            text,
        });
    }
    lines
}

/// Canon-order cheat-sheet for the search box: (English book, Swahili name,
/// short code, testament). The short code is what `math 3:12` uses.
pub fn short_reference_guide() -> Vec<(String, String, String, String)> {
    CANON
        .iter()
        .enumerate()
        .filter_map(|(index, (book, _, testament, _))| {
            let short = SWAHILI_SHORT
                .iter()
                .find(|(_, canon)| *canon == *book)
                .map(|(code, _)| *code)?;
            let name = SWAHILI_NAMES.get(index).copied().unwrap_or(*book);
            Some((
                (*book).to_string(),
                name.to_string(),
                short.to_string(),
                (*testament).to_string(),
            ))
        })
        .collect()
}

// ── Seed data (SQLite replaces this) ─────────────────────────────────────

fn seed_translations() -> Vec<Translation> {
    let t = |id: &str, name: &str, abbr: &str, lang: &str, code: &str| Translation {
        id: id.into(),
        name: name.into(),
        abbreviation: abbr.into(),
        language: lang.into(),
        language_code: code.into(),
    };
    vec![
        t("kjv", "King James Version", "KJV", "English", "en"),
        t("asv", "American Standard Version", "ASV", "English", "en"),
        t("web", "World English Bible", "WEB", "English", "en"),
        t("rv1909", "Reina-Valera 1909", "RV1909", "Español", "es"),
        t("neno", "Neno la Mungu", "NENO", "Kiswahili", "sw"),
    ]
}

fn seed_verses() -> Vec<Verse> {
    let v = |tid: &str, b: &str, c: u32, n: u32, text: &str| Verse {
        translation_id: tid.into(),
        book: b.into(),
        chapter: c,
        verse: n,
        text: text.into(),
    };
    vec![
        // John 3:16
        v("kjv", "John", 3, 16, "For God so loved the world, that he gave his only begotten Son, that whosoever believeth in him should not perish, but have everlasting life."),
        v("asv", "John", 3, 16, "For God so loved the world, that he gave his only begotten Son, that whosoever believeth on him should not perish, but have eternal life."),
        v("web", "John", 3, 16, "For God so loved the world, that he gave his one and only Son, that whoever believes in him should not perish, but have eternal life."),
        v("rv1909", "John", 3, 16, "Porque de tal manera amó Dios al mundo, que ha dado á su Hijo unigénito, para que todo aquel que en él cree, no se pierda, mas tenga vida eterna."),
        v("neno", "John", 3, 16, "Kwa maana jinsi hii Mungu aliupenda ulimwengu, hata akamtoa Mwanawe pekee, ili kila mtu amwaminiye asipotee, bali awe na uzima wa milele."),

        // Psalm 23:1
        v("kjv", "Psalms", 23, 1, "The LORD is my shepherd; I shall not want."),
        v("asv", "Psalms", 23, 1, "Jehovah is my shepherd; I shall not want."),
        v("web", "Psalms", 23, 1, "Yahweh is my shepherd; I shall lack nothing."),

        // Jeremiah 29:11
        v("kjv", "Jeremiah", 29, 11, "For I know the thoughts that I think toward you, saith the LORD, thoughts of peace, and not of evil, to give you an expected end."),
        v("asv", "Jeremiah", 29, 11, "For I know the thoughts that I think toward you, saith Jehovah, thoughts of peace, and not of evil, to give you hope in your latter end."),
        v("web", "Jeremiah", 29, 11, "For I know the thoughts that I think toward you, says Yahweh, thoughts of peace, and not of evil, to give you hope and a future."),

        // Genesis 1:1
        v("kjv", "Genesis", 1, 1, "In the beginning God created the heaven and the earth."),
        v("asv", "Genesis", 1, 1, "In the beginning God created the heavens and the earth."),
        v("web", "Genesis", 1, 1, "In the beginning, God created the heavens and the earth."),

        // Romans 8:28
        v("kjv", "Romans", 8, 28, "And we know that all things work together for good to them that love God, to them who are the called according to his purpose."),
        v("asv", "Romans", 8, 28, "And we know that to them that love God all things work together for good, even to them that are called according to his purpose."),
        v("web", "Romans", 8, 28, "We know that all things work together for good for those who love God, for those who are called according to his purpose."),

        // Philippians 4:13
        v("kjv", "Philippians", 4, 13, "I can do all things through Christ which strengtheneth me."),
        v("asv", "Philippians", 4, 13, "I can do all things in him that strengtheneth me."),
        v("web", "Philippians", 4, 13, "I can do all things through Christ, who strengthens me."),
    ]
}

// ── Canonical Bible structure ────────────────────────────────────────────
//
// Protestant canon, 66 books. Each entry is:
//     (name, abbreviation, testament, verses_per_chapter)
// `testament` is "ot" or "nt".
//
// This is static metadata — the actual verse text comes from the store.
// It exists so the UI can render real chapter and verse counts before
// SWORD/SQLite are wired up in v0.1.0.

const CANON: &[(&str, &str, &str, &[u8])] = &[
    // ── Old Testament ────────────────────────────────────────────────────
    (
        "Genesis",
        "Gen",
        "ot",
        &[
            31, 25, 24, 26, 32, 22, 24, 22, 29, 32, 32, 20, 18, 24, 21, 16, 27, 33, 38, 18, 34, 24,
            20, 67, 34, 35, 46, 22, 35, 43, 55, 32, 20, 31, 29, 43, 36, 30, 23, 23, 57, 38, 34, 34,
            28, 34, 31, 22, 33, 31,
        ],
    ),
    (
        "Exodus",
        "Exo",
        "ot",
        &[
            22, 25, 22, 31, 23, 30, 25, 32, 35, 29, 10, 51, 22, 31, 27, 36, 16, 27, 25, 26, 36, 31,
            33, 18, 40, 37, 21, 43, 46, 38, 18, 35, 23, 35, 35, 38, 29, 31, 43, 38,
        ],
    ),
    (
        "Leviticus",
        "Lev",
        "ot",
        &[
            17, 16, 17, 35, 26, 23, 38, 36, 24, 20, 47, 8, 59, 57, 33, 34, 16, 30, 37, 27, 24, 33,
            44, 23, 55, 46, 34,
        ],
    ),
    (
        "Numbers",
        "Num",
        "ot",
        &[
            54, 34, 51, 49, 31, 27, 89, 26, 23, 36, 35, 16, 33, 45, 41, 50, 13, 32, 22, 29, 35, 41,
            30, 25, 18, 65, 23, 31, 40, 16, 54, 42, 56, 29, 34, 13,
        ],
    ),
    (
        "Deuteronomy",
        "Deu",
        "ot",
        &[
            46, 37, 29, 49, 33, 25, 26, 20, 29, 22, 32, 32, 18, 29, 23, 22, 20, 22, 21, 20, 23, 30,
            25, 22, 19, 19, 26, 68, 29, 20, 30, 52, 29, 12,
        ],
    ),
    (
        "Joshua",
        "Jos",
        "ot",
        &[
            18, 24, 17, 24, 15, 27, 26, 35, 27, 43, 23, 24, 33, 15, 63, 10, 18, 28, 51, 9, 45, 34,
            16, 33,
        ],
    ),
    (
        "Judges",
        "Jdg",
        "ot",
        &[
            36, 23, 31, 24, 31, 40, 25, 35, 57, 18, 40, 15, 25, 20, 20, 31, 13, 31, 30, 48, 25,
        ],
    ),
    ("Ruth", "Rut", "ot", &[22, 23, 18, 22]),
    (
        "1 Samuel",
        "1Sa",
        "ot",
        &[
            28, 36, 21, 22, 12, 21, 17, 22, 27, 27, 15, 25, 23, 52, 35, 23, 58, 30, 24, 42, 15, 23,
            29, 22, 44, 25, 12, 25, 11, 31, 13,
        ],
    ),
    (
        "2 Samuel",
        "2Sa",
        "ot",
        &[
            27, 32, 39, 12, 25, 23, 29, 18, 13, 19, 27, 31, 39, 33, 37, 23, 29, 33, 43, 26, 22, 51,
            39, 25,
        ],
    ),
    (
        "1 Kings",
        "1Ki",
        "ot",
        &[
            53, 46, 28, 34, 18, 38, 51, 66, 28, 29, 43, 33, 34, 31, 34, 34, 24, 46, 21, 43, 29, 53,
        ],
    ),
    (
        "2 Kings",
        "2Ki",
        "ot",
        &[
            18, 25, 27, 44, 27, 33, 20, 29, 37, 36, 21, 21, 25, 29, 38, 20, 41, 37, 37, 21, 26, 20,
            37, 20, 30,
        ],
    ),
    (
        "1 Chronicles",
        "1Ch",
        "ot",
        &[
            54, 55, 24, 43, 26, 81, 40, 40, 44, 14, 47, 40, 14, 17, 29, 43, 27, 17, 19, 8, 30, 19,
            32, 31, 31, 32, 34, 21, 30,
        ],
    ),
    (
        "2 Chronicles",
        "2Ch",
        "ot",
        &[
            17, 18, 17, 22, 14, 42, 22, 18, 31, 19, 23, 16, 22, 15, 19, 14, 19, 34, 11, 37, 20, 12,
            21, 27, 28, 23, 9, 27, 36, 27, 21, 33, 25, 33, 27, 23,
        ],
    ),
    (
        "Ezra",
        "Ezr",
        "ot",
        &[11, 70, 13, 24, 17, 22, 28, 36, 15, 44],
    ),
    (
        "Nehemiah",
        "Neh",
        "ot",
        &[11, 20, 32, 23, 19, 19, 73, 18, 38, 39, 36, 47, 31],
    ),
    (
        "Esther",
        "Est",
        "ot",
        &[22, 23, 15, 24, 17, 14, 14, 10, 17, 32],
    ),
    (
        "Job",
        "Job",
        "ot",
        &[
            22, 13, 26, 21, 27, 30, 21, 22, 35, 22, 20, 25, 28, 22, 35, 22, 16, 21, 29, 29, 34, 30,
            17, 25, 6, 14, 23, 28, 25, 31, 40, 22, 33, 37, 16, 33, 24, 41, 30, 24, 34, 17,
        ],
    ),
    (
        "Psalms",
        "Psa",
        "ot",
        &[
            6, 12, 8, 8, 12, 10, 17, 9, 20, 18, 7, 8, 6, 7, 5, 11, 15, 50, 14, 9, 13, 31, 6, 10,
            22, 12, 14, 9, 11, 12, 24, 11, 22, 22, 28, 12, 40, 22, 13, 17, 13, 11, 5, 26, 17, 11,
            9, 14, 20, 23, 19, 9, 6, 7, 23, 13, 11, 11, 17, 12, 8, 12, 11, 10, 13, 20, 7, 35, 36,
            5, 24, 20, 28, 23, 10, 12, 20, 72, 13, 19, 16, 8, 18, 12, 13, 17, 7, 18, 52, 17, 16,
            15, 5, 23, 11, 13, 12, 9, 9, 5, 8, 28, 22, 35, 45, 48, 43, 13, 31, 7, 10, 10, 9, 8, 18,
            19, 2, 29, 176, 7, 8, 9, 4, 8, 5, 6, 5, 6, 8, 8, 3, 18, 3, 3, 21, 26, 9, 8, 24, 13, 10,
            7, 12, 15, 21, 10, 20, 14, 9, 6,
        ],
    ),
    (
        "Proverbs",
        "Pro",
        "ot",
        &[
            33, 22, 35, 27, 23, 35, 27, 36, 18, 32, 31, 28, 25, 35, 33, 33, 28, 24, 29, 30, 31, 29,
            35, 34, 28, 28, 27, 28, 27, 33, 31,
        ],
    ),
    (
        "Ecclesiastes",
        "Ecc",
        "ot",
        &[18, 26, 22, 16, 20, 12, 29, 17, 18, 20, 10, 14],
    ),
    (
        "Song of Solomon",
        "Sng",
        "ot",
        &[17, 17, 11, 16, 16, 13, 13, 14],
    ),
    (
        "Isaiah",
        "Isa",
        "ot",
        &[
            31, 22, 26, 6, 30, 13, 25, 22, 21, 34, 16, 6, 22, 32, 9, 14, 14, 7, 25, 6, 17, 25, 18,
            23, 12, 21, 13, 29, 24, 33, 9, 20, 24, 17, 10, 22, 38, 22, 8, 31, 29, 25, 28, 28, 25,
            13, 15, 22, 26, 11, 23, 15, 12, 17, 13, 12, 21, 14, 21, 22, 11, 12, 19, 12, 25, 24,
        ],
    ),
    (
        "Jeremiah",
        "Jer",
        "ot",
        &[
            19, 37, 25, 31, 31, 30, 34, 22, 26, 25, 23, 17, 27, 22, 21, 21, 27, 23, 15, 18, 14, 30,
            40, 10, 38, 24, 22, 17, 32, 24, 40, 44, 26, 22, 19, 32, 21, 28, 18, 16, 18, 22, 13, 30,
            5, 28, 7, 47, 39, 46, 64, 34,
        ],
    ),
    ("Lamentations", "Lam", "ot", &[22, 22, 66, 22, 22]),
    (
        "Ezekiel",
        "Eze",
        "ot",
        &[
            28, 10, 27, 17, 17, 14, 27, 18, 11, 22, 25, 28, 23, 23, 8, 63, 24, 32, 14, 49, 32, 31,
            49, 27, 17, 21, 36, 26, 21, 26, 18, 32, 33, 31, 15, 38, 28, 23, 29, 49, 26, 20, 27, 31,
            25, 24, 23, 35,
        ],
    ),
    (
        "Daniel",
        "Dan",
        "ot",
        &[21, 49, 30, 37, 31, 28, 28, 27, 27, 21, 45, 13],
    ),
    (
        "Hosea",
        "Hos",
        "ot",
        &[11, 23, 5, 19, 15, 11, 16, 14, 17, 15, 12, 14, 16, 9],
    ),
    ("Joel", "Joe", "ot", &[20, 32, 21]),
    ("Amos", "Amo", "ot", &[15, 16, 15, 13, 27, 14, 17, 14, 15]),
    ("Obadiah", "Oba", "ot", &[21]),
    ("Jonah", "Jon", "ot", &[17, 10, 10, 11]),
    ("Micah", "Mic", "ot", &[16, 13, 12, 13, 15, 16, 20]),
    ("Nahum", "Nah", "ot", &[15, 13, 19]),
    ("Habakkuk", "Hab", "ot", &[17, 20, 19]),
    ("Zephaniah", "Zep", "ot", &[18, 15, 20]),
    ("Haggai", "Hag", "ot", &[15, 23]),
    (
        "Zechariah",
        "Zec",
        "ot",
        &[21, 13, 10, 14, 11, 15, 14, 23, 17, 12, 17, 14, 9, 21],
    ),
    ("Malachi", "Mal", "ot", &[14, 17, 18, 6]),
    // ── New Testament ────────────────────────────────────────────────────
    (
        "Matthew",
        "Mat",
        "nt",
        &[
            25, 23, 17, 25, 48, 34, 29, 34, 38, 42, 30, 50, 58, 36, 39, 28, 27, 35, 30, 34, 46, 46,
            39, 51, 46, 75, 66, 20,
        ],
    ),
    (
        "Mark",
        "Mar",
        "nt",
        &[
            45, 28, 35, 41, 43, 56, 37, 38, 50, 52, 33, 44, 37, 72, 47, 20,
        ],
    ),
    (
        "Luke",
        "Luk",
        "nt",
        &[
            80, 52, 38, 44, 39, 49, 56, 62, 42, 54, 59, 35, 35, 32, 31, 37, 43, 48, 47, 38, 71, 56,
            53, 51,
        ],
    ),
    (
        "John",
        "Joh",
        "nt",
        &[
            51, 25, 36, 54, 47, 71, 53, 59, 41, 42, 57, 50, 38, 31, 27, 33, 26, 40, 42, 31, 25,
        ],
    ),
    (
        "Acts",
        "Act",
        "nt",
        &[
            26, 47, 26, 37, 42, 15, 60, 40, 43, 48, 30, 25, 52, 28, 41, 40, 34, 28, 41, 38, 40, 30,
            35, 27, 27, 32, 44, 31,
        ],
    ),
    (
        "Romans",
        "Rom",
        "nt",
        &[
            32, 29, 31, 25, 21, 23, 25, 39, 33, 21, 36, 21, 14, 23, 33, 27,
        ],
    ),
    (
        "1 Corinthians",
        "1Co",
        "nt",
        &[
            31, 16, 23, 21, 13, 20, 40, 13, 27, 33, 34, 31, 13, 40, 58, 24,
        ],
    ),
    (
        "2 Corinthians",
        "2Co",
        "nt",
        &[24, 17, 18, 18, 21, 18, 16, 24, 15, 18, 33, 21, 14],
    ),
    ("Galatians", "Gal", "nt", &[24, 21, 29, 31, 26, 18]),
    ("Ephesians", "Eph", "nt", &[23, 22, 21, 32, 33, 24]),
    ("Philippians", "Phi", "nt", &[30, 30, 21, 23]),
    ("Colossians", "Col", "nt", &[29, 23, 25, 18]),
    ("1 Thessalonians", "1Th", "nt", &[10, 20, 13, 18, 28]),
    ("2 Thessalonians", "2Th", "nt", &[12, 17, 18]),
    ("1 Timothy", "1Ti", "nt", &[20, 15, 16, 16, 25, 21]),
    ("2 Timothy", "2Ti", "nt", &[18, 26, 17, 22]),
    ("Titus", "Tit", "nt", &[16, 15, 15]),
    ("Philemon", "Phm", "nt", &[25]),
    (
        "Hebrews",
        "Heb",
        "nt",
        &[14, 18, 19, 16, 14, 20, 28, 13, 28, 39, 40, 29, 25],
    ),
    ("James", "Jas", "nt", &[27, 26, 18, 17, 20]),
    ("1 Peter", "1Pe", "nt", &[25, 25, 22, 19, 14]),
    ("2 Peter", "2Pe", "nt", &[21, 22, 18]),
    ("1 John", "1Jo", "nt", &[10, 29, 24, 21, 21]),
    ("2 John", "2Jo", "nt", &[13]),
    ("3 John", "3Jo", "nt", &[14]),
    ("Jude", "Jud", "nt", &[25]),
    (
        "Revelation",
        "Rev",
        "nt",
        &[
            20, 29, 22, 11, 14, 17, 17, 13, 21, 11, 19, 17, 18, 20, 8, 21, 18, 24, 21, 15, 27, 21,
        ],
    ),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookInfo {
    pub name: String,
    pub abbreviation: String,
    pub testament: String,
    pub chapter_count: u32,
}

/// Returns all 66 books with chapter counts and testament grouping.
pub fn list_books() -> Vec<BookInfo> {
    CANON
        .iter()
        .map(|(name, abbrev, testament, chapters)| BookInfo {
            name: (*name).into(),
            abbreviation: (*abbrev).into(),
            testament: (*testament).into(),
            chapter_count: chapters.len() as u32,
        })
        .collect()
}

/// Returns verses-per-chapter for a book. Length = chapter count.
/// Index 0 = chapter 1.
pub fn chapter_verse_counts(book: &str) -> Option<Vec<u32>> {
    CANON
        .iter()
        .find(|(name, _, _, _)| name.eq_ignore_ascii_case(book))
        .map(|(_, _, _, chapters)| chapters.iter().map(|&n| n as u32).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exercises every SQL statement in `SqliteStore` against a database with
    /// the same schema the importer writes. Guards against malformed SQL —
    /// e.g. Rust's `\` string continuation gluing `language_code` to `FROM`.
    #[test]
    fn sqlite_store_reads_verses() {
        let path = std::env::temp_dir().join("anotes-sqlite-store-test.sqlite");
        let _ = std::fs::remove_file(&path);

        {
            let conn = Connection::open(&path).expect("open temp db");
            conn.execute_batch(
                "CREATE TABLE translations (id TEXT PRIMARY KEY, name TEXT NOT NULL,
                   abbreviation TEXT NOT NULL, language TEXT NOT NULL, language_code TEXT NOT NULL);
                 CREATE TABLE verses (translation_id TEXT NOT NULL, book TEXT NOT NULL,
                   chapter INTEGER NOT NULL, verse INTEGER NOT NULL, text TEXT NOT NULL);
                 CREATE INDEX idx_verses_lookup ON verses (translation_id, book, chapter, verse);
                 CREATE INDEX idx_verses_ref ON verses (book, chapter, verse);
                 INSERT INTO translations VALUES ('t1','Test Version','TST','English','eng');
                 INSERT INTO verses VALUES ('t1','John',3,16,'For God so loved the world');",
            )
            .expect("seed temp db");
        }

        let store = SqliteStore::open(&path).expect("open store");
        assert_eq!(store.provider(), "sqlite");
        assert_eq!(store.verse_count(), 1);
        assert_eq!(store.translations().len(), 1);

        let parsed = parse_reference("John 3:16").expect("parse reference");
        assert_eq!(store.lookup(&parsed, &["t1".to_string()]).len(), 1);
        assert_eq!(
            store.translations_for_reference(&parsed),
            vec!["t1".to_string()]
        );
        assert_eq!(
            store.books_by_translation(),
            vec![("t1".to_string(), vec!["John".to_string()])]
        );
        assert_eq!(store.search("loved", &["t1".to_string()], 5).len(), 1);

        let _ = std::fs::remove_file(&path);
    }

    /// Every book the UI can offer must be parseable, by canonical name and by
    /// the abbreviation the grid shows. This is the guard that was missing when
    /// 24 books (Ecclesiastes, Job, Daniel, ...) were unparseable.
    #[test]
    fn every_canon_book_resolves() {
        for (name, abbrev, _, _) in CANON {
            assert_eq!(resolve_book(name), Some(*name), "canonical name: {name}");
            assert_eq!(resolve_book(abbrev), Some(*name), "abbreviation: {abbrev}");
            assert!(
                parse_reference(&format!("{name} 1:1")).is_some(),
                "full reference does not parse: {name} 1:1"
            );
        }
        assert_eq!(
            CANON.len(),
            BOOKS.len(),
            "BOOKS must cover every canon book"
        );
    }

    /// Short Swahili references from the services: `math 3:12-14`, `1yoh 1:2`.
    #[test]
    fn swahili_short_references_resolve() {
        let cases = [
            ("math 3:12", "Matthew", 3, Some(12), Some(12)),
            ("math3:12", "Matthew", 3, Some(12), Some(12)),
            ("math3:12-14", "Matthew", 3, Some(12), Some(14)),
            ("math 3:12–14", "Matthew", 3, Some(12), Some(14)),
            ("math 3:14-12", "Matthew", 3, Some(12), Some(14)),
            ("yoh 3:16", "John", 3, Some(16), Some(16)),
            ("1yoh 1:2", "1 John", 1, Some(2), Some(2)),
            ("1yoh1:2", "1 John", 1, Some(2), Some(2)),
            ("1 yoh 1:2", "1 John", 1, Some(2), Some(2)),
            ("zab23:1", "Psalms", 23, Some(1), Some(1)),
            ("mate 2:1", "Acts", 2, Some(1), Some(1)),
            ("zab 23:1", "Psalms", 23, Some(1), Some(1)),
        ];
        for (input, book, chapter, start, end) in cases {
            let parsed =
                parse_short_reference(input).unwrap_or_else(|| panic!("{input} did not parse"));
            assert_eq!(parsed.book, book, "{input}");
            assert_eq!(parsed.chapter, chapter, "{input}");
            assert_eq!(parsed.verse_start, start, "{input}");
            assert_eq!(parsed.verse_end, end, "{input}");
        }

        // Full names and the ambiguous three-letter `mat` are not short codes.
        assert!(parse_short_reference("John 3:16").is_none());
        assert!(parse_short_reference("mat 3:12").is_none());
    }

    /// Every short code is unique and points at a canon book, and every book
    /// has at least one short code.
    #[test]
    fn swahili_short_codes_are_complete() {
        use std::collections::HashSet;

        let mut codes = HashSet::new();
        let mut books = HashSet::new();
        for &(code, book) in SWAHILI_SHORT {
            assert!(codes.insert(normalize(code)), "duplicate short code {code}");
            assert!(
                CANON.iter().any(|(name, _, _, _)| *name == book),
                "unknown book {book}"
            );
            books.insert(book.to_string());
        }
        for (name, _, _, _) in CANON {
            assert!(books.contains(*name), "no short code for {name}");
        }
    }

    /// Each line carries a reference localised to its version's language.
    #[test]
    fn display_lines_carry_localized_references() {
        let all = vec![
            Translation {
                id: "eng".into(),
                name: "English".into(),
                abbreviation: "AMP".into(),
                language: "English".into(),
                language_code: "eng".into(),
            },
            Translation {
                id: "swh".into(),
                name: "Swahili".into(),
                abbreviation: "SUV".into(),
                language: "Kiswahili".into(),
                language_code: "swh".into(),
            },
        ];
        let verse = |tid: &str, number: u32| Verse {
            translation_id: tid.into(),
            book: "John".into(),
            chapter: 3,
            verse: number,
            text: "…".into(),
        };
        let found = vec![
            verse("eng", 16),
            verse("eng", 17),
            verse("swh", 16),
            verse("swh", 17),
        ];
        let order = vec!["eng".to_string(), "swh".to_string()];
        let lines = group_lines(&found, &order, &all);

        assert_eq!(lines[0].reference, "John 3:16-17");
        assert_eq!(lines[1].reference, "Yohana 3:16-17");
        assert_eq!(lines[1].abbreviation, "SUV");
        assert_eq!(SWAHILI_NAMES.len(), CANON.len());
    }

    /// The Ctrl+P cheat-sheet covers every book, in canon order.
    #[test]
    fn short_reference_guide_is_complete() {
        let guide = short_reference_guide();
        assert_eq!(guide.len(), CANON.len());
        assert_eq!(guide[0].0, "Genesis");
        assert_eq!(guide[0].1, "Mwanzo");
        assert_eq!(guide[0].2, "mwa");
        assert_eq!(guide[0].3, "ot");

        let john = guide.iter().find(|entry| entry.0 == "John").unwrap();
        assert_eq!(john.1, "Yohana");
        assert_eq!(john.2, "yoh");
        assert_eq!(john.3, "nt");
    }
}
