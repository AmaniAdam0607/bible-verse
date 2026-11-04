// Renders a code template inside a sandboxed iframe.
//
// A template is ONE self-contained document: markup, with a <style> block and a
// <script> defining `render(verse)` inline. The app wraps it with a fixed shell
// that supplies <html>/<head>/<body> and the current verse.
//
// Uploaded resources are referenced by name — `{{asset:logo.png}}` — and are
// resolved here to an `asset://` URL the webview may load.
//
// The verse is exposed as `window.verse`:
//   { reference, mode, lines: [{ translationId, abbreviation, language, text }] }
//
// Because the document lives in a `sandbox="allow-scripts"` iframe it can never
// reach the controller — it is a closed little world for the designer to play in.

import { convertFileSrc } from "@tauri-apps/api/core";

function safeJson(value) {
  // Prevent `</script>` and line separators from breaking out of the tag.
  return JSON.stringify(value ?? null)
    .replace(/</g, "\\u003c")
    .replace(/\u2028/g, "\\u2028")
    .replace(/\u2029/g, "\\u2029");
}

/** URL the webview is allowed to load an uploaded file from. */
export function assetUrl(item) {
  if (!item?.path) return "";
  try {
    return convertFileSrc(item.path);
  } catch {
    return "";
  }
}

/** Swap every `{{asset:name}}` for that file's URL. */
function resolveAssets(code, assets) {
  if (!code || !code.includes("{{asset:")) return code;
  const items = assets?.items ?? [];
  if (!items.length) return code;

  return code.replace(/\{\{\s*asset:\s*([^}]+?)\s*\}\}/g, (token, name) => {
    const found = items.find((item) => item.name === name);
    return found ? assetUrl(found) : token;
  });
}

export function buildTemplateSrcdoc(template, payload, assets) {
  const code = resolveAssets(template?.code ?? "", assets);
  const bg = template?.background || "transparent";
  const data = safeJson(payload);

  return `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  html, body { margin: 0; padding: 0; height: 100%; overflow: hidden; background: ${bg}; }
</style>
</head>
<body>
<script>window.verse = ${data};</script>
${code}
<script>
  try {
    if (typeof window.render === "function") window.render(window.verse);
    window.dispatchEvent(new CustomEvent("versechange", { detail: window.verse }));
  } catch (err) {
    var box = document.createElement("pre");
    box.style.cssText = "position:fixed;left:8px;bottom:8px;max-width:90%;margin:0;padding:6px 8px;background:rgba(0,0,0,.7);color:#ff7b72;font:12px ui-monospace,monospace;white-space:pre-wrap;border-radius:6px;";
    box.textContent = "Template error: " + (err && err.message ? err.message : err);
    document.body.appendChild(box);
  }
</script>
</body>
</html>`;
}

// Sample data used by the Designer's Preview button — no live verse required.
export const SAMPLE_VERSE = {
  reference: "John 3:16",
  mode: "parallel",
  lines: [
    {
      translationId: "sample-kjv",
      abbreviation: "KJV",
      language: "English",
      reference: "John 3:16",
      text: "For God so loved the world, that he gave his only begotten Son, that whosoever believeth in him should not perish, but have everlasting life.",
    },
    {
      translationId: "sample-web",
      abbreviation: "WEB",
      language: "English",
      reference: "John 3:16",
      text: "For God so loved the world, that he gave his one and only Son, that whoever believes in him should not perish, but have eternal life.",
    },
  ],
};

// Hand this to an AI model to generate a template. The uploaded resources are
// woven in so the model knows what it may reference — and can ask for the files
// themselves when it wants to study them (e.g. an image's palette).
export function buildTemplatePrompt(assets) {
  const items = assets?.items ?? [];

  const resourceSection = items.length
    ? `AVAILABLE RESOURCES
The designer has uploaded these files. Reference any of them by name with the token {{asset:filename}} (the app resolves it to a loadable URL):

${items
        .map((item) => `- ${item.name} (${item.kind})`)
        .join("\n")}

- Only reference files from that list — never invent a file name.
- If one of these images should drive your colour palette, ask me to share or attach it so you can study its colours, then build the palette around it.
- If your design needs an image or video that is not listed, ask me for it.`
    : `AVAILABLE RESOURCES
None have been uploaded yet. If your design calls for an image or video, ask me for one — I can upload it, and you can then reference it as {{asset:filename}}.`;

  return `You are designing a scripture display template for a live projection app.

Return ONE code block: a single self-contained document fragment containing the markup, a <style> block and a <script> block, in that order. Do not wrap it in <html>, <head> or <body> — the app supplies those.

The app injects a single global object named \`verse\`:

{
  "reference": "John 3:16",
  "mode": "parallel",
  "lines": [
    { "translationId": "default", "abbreviation": "KJV", "language": "English", "reference": "John 3:16", "text": "For God so loved the world..." }
  ]
}

"reference" at the top is the canonical English reference. Each entry in "lines" carries its own "reference" — the same passage in that version's language (e.g. "Yohana 3:16" for Swahili) — plus its "abbreviation" and "text".

${resourceSection}

Rules:
- Define function render(verse) inside the <script>. It is called once on load and again on every new verse; use it to fill in the markup.
- "mode" is "single" (one line), "compare" (two lines) or "parallel" (many lines). Show each translation's abbreviation as a small tag, except in single mode.
- Size everything in vmin so it scales to any screen; assume a 16:9 projector.
- Do not load external resources beyond the {{asset:filename}} tokens above (no web fonts, no network URLs).
- Escape any verse text you insert into HTML — it is untrusted content.
- html and body already fill the screen with no margin; set your background colour there.
- Keep it high-contrast and legible from a distance.

Return only the code block.`;
}
