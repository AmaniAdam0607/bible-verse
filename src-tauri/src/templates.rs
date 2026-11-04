use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    pub id: String,
    pub name: String,
    pub builtin: bool,

    // colours kept for the idle screen; a code template brings its own styling
    pub background: String,
    pub foreground: String,
    pub reference_color: String,
    pub tag_color: String,

    pub font_family: String,
    pub font_size: f32, // vmin units on the display
    pub font_weight: u32,
    pub line_height: f32,
    pub letter_spacing: f32, // em

    pub show_reference: bool,
    pub uppercase_reference: bool,
    pub reference_scale: f32, // ratio of font_size

    pub show_tag: bool,
    pub tag_scale: f32,

    pub text_align: String, // "center" | "left"
    pub max_width: f32,     // vw
    pub padding: f32,       // vmin

    // The template itself: one self-contained document — markup, with a
    // <style> block and a <script> defining render(verse) inline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,

    // Legacy split fields, superseded by `code`. Only read to migrate old files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub js: Option<String>,
}

impl Template {
    /// Fold a legacy html/css/js template into a single `code` document.
    pub fn migrate_code(&mut self) {
        if self
            .code
            .as_deref()
            .map(|c| !c.trim().is_empty())
            .unwrap_or(false)
        {
            return;
        }

        let mut out = String::new();
        if let Some(css) = self.css.take().filter(|c| !c.trim().is_empty()) {
            out.push_str(&format!("<style>\n{css}\n</style>\n"));
        }
        if let Some(html) = self.html.take() {
            out.push_str(&html);
            out.push('\n');
        }
        if let Some(js) = self.js.take().filter(|j| !j.trim().is_empty()) {
            out.push_str(&format!("\n<script>\n{js}\n</script>\n"));
        }

        if !out.trim().is_empty() {
            self.code = Some(out);
        }
    }
}

/// Id of the one template the app ships with.
pub const DEFAULT_ID: &str = "default";

/// The documented starter every template (and every new one) begins with.
const DOC_CODE: &str = r#"<!--
  Verse template — write it as one document: markup, a <style> block and a
  <script>. No <html>, <head> or <body> needed; the app supplies those.

  The display hands you one object called `verse`:

  {
    "reference": "John 3:16",       // book title, chapter and verse
    "mode": "parallel",             // "parallel" | "single" | "compare"
    "lines": [
      {
        "translationId": "default", // stable id of the translation
        "abbreviation": "KJV",      // short name, handy for a small tag
        "language": "English",
        "reference": "John 3:16",   // this reference in the version's language
        "text": "For God so loved the world, ..."   // the verse itself
      }
    ]
  }

  How many lines you get depends on `mode`:
    single   → 1 line    one translation, centred
    compare  → 2 lines   two translations, side by side
    parallel → any        every active translation, stacked

  On screen these pieces are:

    ┌─────────────────────────────┐
    │        JOHN 3:16            │  reference  (book title + chapter + verse)
    │  KJV                        │  tag        (translation abbreviation)
    │  For God so loved the …     │  text       (the verse)
    └─────────────────────────────┘

  Fill the markup in `render(verse)` below. Size things in vmin so they scale
  to any screen.
-->

<style>
  html, body {
    background: #1e1e2e;
    color: #cdd6f4;
    font-family: Inter, system-ui, -apple-system, sans-serif;
  }
  .wrap {
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 2vmin;
    padding: 6vmin;
    text-align: center;
  }
  .ref {
    font-size: 2.2vmin;
    letter-spacing: 0.16em;
    text-transform: uppercase;
    color: #b4befe;
  }
  .line { font-size: 5.2vmin; line-height: 1.3; }
  .tag {
    font-size: 1.2vmin;
    letter-spacing: 0.16em;
    text-transform: uppercase;
    color: #f5c2e7;
  }
</style>

<div class="wrap">
  <div class="ref" id="ref"></div>
  <div class="lines" id="lines"></div>
</div>

<script>
  /**
   * Called once when the template loads, and again on every new verse.
   * `verse` is the object described in the comment above.
   */
  function render(verse) {
    if (!verse) return;

    document.getElementById("ref").textContent = verse.reference || "";

    document.getElementById("lines").innerHTML = (verse.lines || [])
      .map(function (line) {
        var tag =
          verse.mode !== "single"
            ? '<div class="tag">' + escapeHtml(line.abbreviation) + "</div>"
            : "";
        return (
          '<div class="line">' + tag + "<div>" + escapeHtml(line.text) + "</div></div>"
        );
      })
      .join("");
  }

  function escapeHtml(value) {
    return String(value).replace(/[&<>"]/g, function (character) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[character];
    });
  }
</script>
"#;

/// The production default: one block per version — `Mathayo 3:12-14 (SUV)`
/// followed by its text — auto-fitted so a single verse is huge and a long
/// passage still fits on screen without scrolling.
const DEFAULT_CODE: &str = r#"<style>
  html, body {
    margin: 0;
    height: 100%;
    overflow: hidden;
    background: #1e1e2e;
    color: #cdd6f4;
    font-family: Inter, system-ui, -apple-system, sans-serif;
  }
  .frame {
    position: fixed;
    inset: 0;
    box-sizing: border-box;
    padding: 4vmin 5vmin;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .content {
    width: 100%;
    text-align: center;
    overflow-wrap: break-word;
    font-size: 32px;
  }
  .block + .block { padding-top: 0.9em; }
  .head {
    font-size: 0.66em;
    font-weight: 700;
    line-height: 1.15;
    color: #b4befe;
    white-space: nowrap;
    padding-bottom: 0.3em;
  }
  .head .abbr { color: #f5c2e7; }
  .body {
    font-size: 1em;
    font-weight: 500;
    line-height: 1.28;
  }
</style>

<div class="frame">
  <div class="content" id="content"></div>
</div>

<script>
  var frame = document.querySelector(".frame");
  var content = document.getElementById("content");
  var MIN_SIZE = 3;

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>\"]/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c];
    });
  }

  function render(verse) {
    if (!verse) return;
    content.innerHTML = (verse.lines || []).map(function (line) {
      var reference = line.reference || verse.reference || "";
      return (
        '<div class="block">' +
          '<div class="head">' + escapeHtml(reference) +
            ' <span class="abbr">(' + escapeHtml(line.abbreviation) + ')</span></div>' +
          '<div class="body">' + escapeHtml(line.text) + '</div>' +
        '</div>'
      );
    }).join("");
    fitSoon();
  }

  function available() {
    var css = getComputedStyle(frame);
    return {
      height: frame.clientHeight - parseFloat(css.paddingTop) - parseFloat(css.paddingBottom),
      width: frame.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight)
    };
  }

  function fits(size) {
    content.style.fontSize = size + "px";
    var box = available();
    if (content.getBoundingClientRect().height > box.height + 0.5) return false;
    var heads = content.querySelectorAll(".head");
    for (var i = 0; i < heads.length; i += 1) {
      if (heads[i].scrollWidth > heads[i].clientWidth + 0.5) return false;
    }
    return true;
  }

  function fit() {
    var box = available();
    if (!box.height || !content.children.length) return;
    var lo = MIN_SIZE;
    var hi = Math.max(box.height, box.width);
    for (var i = 0; i < 24; i += 1) {
      var mid = (lo + hi) / 2;
      if (fits(mid)) lo = mid; else hi = mid;
    }
    content.style.fontSize = lo + "px";
  }

  var pending = false;
  function fitSoon() {
    if (pending) return;
    pending = true;
    requestAnimationFrame(function () {
      requestAnimationFrame(function () {
        pending = false;
        fit();
      });
    });
  }

  window.addEventListener("resize", fitSoon);
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(fitSoon);
  if (window.ResizeObserver) new ResizeObserver(fitSoon).observe(frame);
</script>
"#;

fn style_defaults() -> Template {
    Template {
        id: DEFAULT_ID.into(),
        name: "Default".into(),
        builtin: true,

        background: "#1e1e2e".into(),
        foreground: "#cdd6f4".into(),
        reference_color: "#b4befe".into(),
        tag_color: "#f5c2e7".into(),

        font_family: "Inter, system-ui, -apple-system, sans-serif".into(),
        font_size: 5.2,
        font_weight: 500,
        line_height: 1.3,
        letter_spacing: 0.0,

        show_reference: true,
        uppercase_reference: true,
        reference_scale: 0.42,

        show_tag: true,
        tag_scale: 0.22,

        text_align: "center".into(),
        max_width: 90.0,
        padding: 6.0,

        code: None,
        html: None,
        css: None,
        js: None,
    }
}

/// The single template the app ships with.
pub fn builtin_templates() -> Vec<Template> {
    let mut t = style_defaults();
    t.id = DEFAULT_ID.into();
    t.name = "Default".into();
    t.builtin = true;
    t.code = Some(DEFAULT_CODE.into());
    vec![t]
}

/// A brand-new user template, pre-filled with the documented starter.
pub fn blank_user_template(id: &str, name: &str) -> Template {
    let mut t = style_defaults();
    t.id = id.into();
    t.name = name.into();
    t.builtin = false;
    t.code = Some(DOC_CODE.into());
    t
}

// ── Persistence ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TemplatesFile {
    #[serde(default)]
    pub user_templates: Vec<Template>,
    #[serde(default)]
    pub active_id: Option<String>,
}
