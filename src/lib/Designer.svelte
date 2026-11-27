<script>
  import CodeTemplate from "./CodeTemplate.svelte";
  import { api } from "./api.js";
  import { SAMPLE_VERSE, buildTemplatePrompt, assetUrl } from "./codeTemplate.js";

  let {
    templates = [],
    active = null,
    assets = null,
    onSelect,          // (id) => Promise<void>
    onLivePreview,     // (draft) => void   — instant
    onSave,            // (draft) => Promise<void>
    onNew,             // () => Promise<void>
    onDuplicate,       // (id) => Promise<void>
    onDelete,          // (id) => Promise<void>
  } = $props();

  // Local editable copy. Reset whenever the incoming active template changes.
  let draft = $state(null);
  let lastLoadedId = $state(null);

  let previewing = $state(false);
  let previewFull = $state(false);
  let showResources = $state(false);
  let showPrompt = $state(false);
  let copied = $state(false);
  let uploading = $state(false);

  let codeEl = $state(null);
  let fileInput = $state(null);

  $effect(() => {
    if (!active) return;
    if (active.id === lastLoadedId) return;
    draft = { ...active };
    lastLoadedId = active.id;
  });

  const promptText = $derived(buildTemplatePrompt(assets));

  let saveTimer;
  function touch(patch) {
    if (!draft) return;
    draft = { ...draft, ...patch };
    onLivePreview?.(draft);          // update the rail preview instantly
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => onSave?.(draft), 300);
  }

  async function duplicateCurrent() {
    if (!active) return;
    await onDuplicate?.(active.id);
  }

  async function deleteCurrent() {
    if (!active || active.builtin) return;
    if (!confirm(`Delete template "${active.name}"?`)) return;
    await onDelete?.(active.id);
  }

  async function newTemplate() {
    await onNew?.();
  }

  // ── resources ──
  function readAsDataUrl(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(file);
    });
  }

  async function onFiles(event) {
    const files = Array.from(event.currentTarget.files ?? []);
    if (!files.length) return;
    uploading = true;
    try {
      for (const file of files) {
        const dataUrl = await readAsDataUrl(file);
        await api.saveAsset(file.name, dataUrl);
      }

      // A read-only built-in cannot reference the upload, so its work moves to
      // a draft the designer owns.
      if (draft?.builtin && active) {
        const forked = await api.draftTemplate(active.id);
        await onSelect?.(forked.id);
      }
    } catch (e) {
      console.error(e);
      alert(`Upload failed: ${e}`);
    } finally {
      uploading = false;
      if (fileInput) fileInput.value = "";
    }
  }

  async function removeAsset(item) {
    if (!confirm(`Delete resource "${item.name}"?`)) return;
    try {
      await api.deleteAsset(item.name);
    } catch (e) {
      console.error(e);
    }
  }

  // Drop `{{asset:name}}` in at the caret.
  function insertAsset(item) {
    const token = `{{asset:${item.name}}}`;
    const value = draft?.code ?? "";
    if (!codeEl) {
      touch({ code: value + token });
      return;
    }
    const start = codeEl.selectionStart ?? value.length;
    const end = codeEl.selectionEnd ?? start;
    touch({ code: value.slice(0, start) + token + value.slice(end) });
    requestAnimationFrame(() => {
      codeEl.focus();
      const pos = start + token.length;
      codeEl.setSelectionRange(pos, pos);
    });
  }

  function formatSize(bytes) {
    if (!bytes) return "";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(promptText);
      copied = true;
    } catch {
      const node = document.getElementById("template-prompt-text");
      if (node) {
        const range = document.createRange();
        range.selectNodeContents(node);
        const selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        copied = true;
      }
    }
    setTimeout(() => (copied = false), 1500);
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && previewFull) previewFull = false;
  }}
/>

<div class="designer">
  <!-- left: template list -->
  <aside class="list">
    <header>
      <h3>Templates</h3>
      <button class="new" onclick={newTemplate} title="Start a new template">+ New</button>
    </header>
    <div class="items">
      {#each templates as t (t.id)}
        <button
          class:on={active?.id === t.id}
          onclick={() => onSelect?.(t.id)}
        >
          <span class="name">{t.name}</span>
          {#if t.builtin}<span class="badge">built-in</span>{/if}
        </button>
      {/each}
    </div>
  </aside>

  <!-- right: code editor -->
  <section class="editor">
    {#if draft}
      <header>
        <div class="who">
          <h2>{draft.name}</h2>
          <span class="subtitle">
            {draft.builtin ? "Built-in — duplicate to customize" : "Custom template"}
          </span>
        </div>
        <div class="actions">
          <button
            class="ghost"
            class:on={previewing}
            onclick={() => {
              previewing = !previewing;
              if (!previewing) previewFull = false;
              showPrompt = false;
            }}
          >{previewing ? "Hide preview" : "Preview"}</button>
          <button
            class="ghost"
            class:on={showResources}
            onclick={() => { showResources = !showResources; showPrompt = false; }}
          >Resources</button>
          <button
            class="ghost"
            class:on={showPrompt}
            onclick={() => { showPrompt = !showPrompt; }}
          >Template prompt</button>
          {#if draft.builtin}
            <button class="primary" onclick={duplicateCurrent}>Duplicate to edit</button>
          {:else}
            <button class="danger" onclick={deleteCurrent}>Delete</button>
          {/if}
        </div>
      </header>

      {#if showPrompt}
        <div class="prompt-pane">
          <div class="prompt-head">
            <p>
              Paste this into an AI model, then drop the code it returns into the
              editor. Your uploaded resources are included, so it can ask you to share
              an image and study it.
            </p>
            <button class="copy" onclick={copyPrompt}>{copied ? "Copied" : "Copy prompt"}</button>
          </div>
          <pre class="prompt-text" id="template-prompt-text">{promptText}</pre>
        </div>
      {:else}
        <div class="code-editor">
          {#if showResources}
            <div class="resources-block">
              <div class="resources-head">
                <span class="block-label">Resources</span>
                <button class="upload" onclick={() => fileInput?.click()} disabled={uploading}>
                  {uploading ? "Uploading…" : "Upload image / video"}
                </button>
                <input
                  type="file"
                  accept="image/*,video/*"
                  multiple
                  hidden
                  bind:this={fileInput}
                  onchange={onFiles}
                />
              </div>

              {#if assets?.items?.length}
                <div class="asset-grid">
                  {#each assets.items as item (item.name)}
                    <div class="asset">
                      <div class="asset-thumb">
                        {#if item.kind === "image"}
                          <img src={assetUrl(item)} alt={item.name} />
                        {:else if item.kind === "video"}
                          <video src={assetUrl(item)} muted preload="metadata"></video>
                        {:else}
                          <span class="asset-file">file</span>
                        {/if}
                      </div>
                      <div class="asset-meta">
                        <span class="asset-name" title={item.name}>{item.name}</span>
                        <span class="asset-size">{formatSize(item.size)}</span>
                      </div>
                      <div class="asset-actions">
                        <button onclick={() => insertAsset(item)} title="Insert at cursor">Insert</button>
                        <button class="del" onclick={() => removeAsset(item)} title="Delete">Delete</button>
                      </div>
                    </div>
                  {/each}
                </div>
                <p class="resources-hint">
                  Reference a file from your template with <code>{'{{asset:name}}'}</code> —
                  use <strong>Insert</strong> to drop it in at the cursor.
                </p>
              {:else}
                <p class="resources-hint">
                  No resources yet. Upload an image or video, then reference it with
                  <code>{'{{asset:name}}'}</code>.
                </p>
              {/if}
            </div>
          {/if}

          {#if previewing && !previewFull}
            <div class="preview-block">
              <div class="preview-head">
                <span class="preview-label">Preview · sample data · {SAMPLE_VERSE.reference}</span>
                <button class="mini" onclick={() => (previewFull = true)}>Full size</button>
              </div>
              <div class="preview-frame">
                <CodeTemplate template={draft} payload={SAMPLE_VERSE} {assets} />
              </div>
            </div>
          {/if}

          <label class="code-field">
            <span>Template · HTML + CSS + JS</span>
            <textarea
              class="code"
              spellcheck="false"
              readonly={draft.builtin}
              bind:this={codeEl}
              placeholder={"\x3Cstyle>…\x3C/style>\n<div class=\"wrap\">…</div>\n\x3Cscript>function render(verse) { … }\x3C/script>"}
              value={draft.code ?? ""}
              oninput={(e) => touch({ code: e.currentTarget.value })}
            ></textarea>
          </label>
        </div>
      {/if}
    {:else}
      <p class="empty">Pick a template, or start a new one.</p>
    {/if}
  </section>

  {#if previewing && previewFull && draft}
    <div class="preview-full">
      <div class="preview-full-bar">
        <span class="preview-label">
          Full-size preview · sample data · {SAMPLE_VERSE.reference}
        </span>
        <div class="preview-full-actions">
          <button class="mini" onclick={() => (previewFull = false)}>Shrink (Esc)</button>
          <button
            class="mini"
            onclick={() => { previewFull = false; previewing = false; }}
          >Close</button>
        </div>
      </div>
      <div class="preview-full-body">
        <CodeTemplate template={draft} payload={SAMPLE_VERSE} {assets} />
      </div>
    </div>
  {/if}
</div>

<style>
  .designer {
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 1px;
    background: #e5e7eb;
    height: 100%;
    min-height: 0;
  }

  /* ── list column ── */
  .list {
    background: #fff;
    display: grid;
    grid-template-rows: auto 1fr;
    min-height: 0;
  }
  .list header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px 10px 16px;
    border-bottom: 1px solid #f3f4f6;
  }
  .list h3 {
    margin: 0;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: #6b7280;
    font-weight: 600;
  }
  .list .new {
    padding: 5px 12px;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    color: #3730a3;
    background: #eef2ff;
    border: 1px solid #c7d2fe;
    border-radius: 999px;
    cursor: pointer;
    transition: background 0.12s;
  }
  .list .new:hover { background: #e0e7ff; }

  .items {
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .items button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 10px 12px;
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    cursor: pointer;
    font: inherit;
    font-size: 13px;
  }
  .items button:hover { background: #f9fafb; }
  .items button.on {
    background: #eef2ff;
    border-color: #c7d2fe;
    color: #3730a3;
    font-weight: 600;
  }
  .items .name { flex: 1; min-width: 0; }
  .items .badge {
    flex-shrink: 0;
    font-size: 9px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    padding: 2px 7px;
    border-radius: 999px;
    background: #e5e7eb;
    color: #6b7280;
  }
  .items button.on .badge { background: #c7d2fe; color: #3730a3; }

  /* ── editor column ── */
  .editor {
    background: #fff;
    display: grid;
    grid-template-rows: auto 1fr;
    min-height: 0;
  }
  .editor > header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 20px;
    border-bottom: 1px solid #f3f4f6;
  }
  .who { min-width: 0; }
  .editor h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .editor .subtitle {
    display: block;
    margin-top: 2px;
    font-size: 11px;
    color: #9ca3af;
  }
  .editor .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .editor .actions button {
    padding: 6px 14px;
    border-radius: 999px;
    border: 1px solid #d1d5db;
    background: #fff;
    color: #374151;
    cursor: pointer;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    transition: background 0.12s, border-color 0.12s, color 0.12s;
  }
  .editor .actions button:hover { background: #f3f4f6; border-color: #9ca3af; }
  .editor .actions .ghost.on {
    background: #5b8cff;
    border-color: #5b8cff;
    color: #fff;
  }
  .editor .actions .primary {
    background: #5b8cff;
    border-color: #5b8cff;
    color: #fff;
  }
  .editor .actions .primary:hover { background: #4a7bf0; }
  .editor .actions .danger {
    color: #b91c1c;
    border-color: #fecaca;
    background: #fef2f2;
  }
  .editor .actions .danger:hover { background: #fee2e2; }

  /* ── code editors ── */
  .code-editor {
    overflow-y: auto;
    min-height: 0;
    padding: 14px 20px 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .code-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .code-field > span {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: #6b7280;
  }
  .code-field textarea {
    width: 100%;
    box-sizing: border-box;
    min-height: 150px;
    resize: vertical;
    padding: 12px 14px;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 12.5px;
    line-height: 1.5;
    color: #0d1117;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
    outline: none;
    tab-size: 2;
  }
  .code-field textarea.code {
    min-height: min(58vh, 620px);
    white-space: pre;
    overflow-wrap: normal;
    overflow-x: auto;
  }
  .code-field textarea:focus {
    border-color: #5b8cff;
    background: #fff;
    box-shadow: 0 0 0 3px rgba(91, 140, 255, 0.15);
  }
  .code-field textarea[readonly] {
    background: #f3f4f6;
    color: #6b7280;
    cursor: not-allowed;
  }

  /* ── resources ── */
  .resources-block {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
  }
  .resources-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .block-label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: #6b7280;
  }
  .upload {
    padding: 6px 14px;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    color: #fff;
    background: #5b8cff;
    border: 1px solid #5b8cff;
    border-radius: 999px;
    cursor: pointer;
  }
  .upload:hover:not(:disabled) { background: #4a7bf0; }
  .upload:disabled { opacity: 0.6; cursor: default; }

  .asset-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }
  .asset {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    background: #fff;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
  }
  .asset-thumb {
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: 6px;
    background: #05070d;
    display: grid;
    place-items: center;
  }
  .asset-thumb img,
  .asset-thumb video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .asset-file {
    color: #6b7280;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }
  .asset-meta {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  .asset-name {
    font-size: 12px;
    font-weight: 600;
    color: #111827;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .asset-size {
    flex-shrink: 0;
    font-size: 10px;
    color: #9ca3af;
  }
  .asset-actions { display: flex; gap: 6px; }
  .asset-actions button {
    flex: 1;
    padding: 5px 8px;
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    color: #3730a3;
    background: #eef2ff;
    border: 1px solid #c7d2fe;
    border-radius: 6px;
    cursor: pointer;
  }
  .asset-actions button:hover { background: #e0e7ff; }
  .asset-actions .del {
    color: #b91c1c;
    background: #fef2f2;
    border-color: #fecaca;
  }
  .asset-actions .del:hover { background: #fee2e2; }

  .resources-hint {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.5;
    color: #6b7280;
  }
  .resources-hint code {
    background: #eef2ff;
    color: #3730a3;
    padding: 1px 5px;
    border-radius: 4px;
    font-family: ui-monospace, monospace;
    font-size: 11px;
  }

  /* ── preview with sample data ── */
  .preview-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .mini {
    flex-shrink: 0;
    padding: 5px 12px;
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    color: #3730a3;
    background: #eef2ff;
    border: 1px solid #c7d2fe;
    border-radius: 999px;
    cursor: pointer;
    transition: background 0.12s;
  }
  .mini:hover { background: #e0e7ff; }

  /* full-size overlay */
  .preview-full {
    position: fixed;
    inset: 0;
    z-index: 50;
    background: #05070d;
    display: flex;
    flex-direction: column;
  }
  .preview-full-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 16px;
    background: #fff;
    border-bottom: 1px solid #e5e7eb;
  }
  .preview-full-actions { display: flex; gap: 8px; }
  .preview-full-body {
    flex: 1;
    min-height: 0;
  }
  .preview-label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: #6b7280;
  }
  .preview-frame {
    width: 100%;
    aspect-ratio: 16 / 9;
    max-height: 46vh;
    overflow: hidden;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    background: #05070d;
  }

  /* ── template prompt ── */
  .prompt-pane {
    overflow-y: auto;
    min-height: 0;
    padding: 14px 20px 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .prompt-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
  }
  .prompt-head p {
    margin: 0;
    font-size: 12.5px;
    color: #6b7280;
  }
  .copy {
    flex-shrink: 0;
    padding: 6px 14px;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    color: #fff;
    background: #5b8cff;
    border: 1px solid #5b8cff;
    border-radius: 999px;
    cursor: pointer;
  }
  .copy:hover { background: #4a7bf0; }
  .prompt-text {
    margin: 0;
    padding: 16px 18px;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 12px;
    line-height: 1.6;
    color: #0d1117;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .empty {
    color: #9ca3af;
    font-size: 13px;
    padding: 40px;
    text-align: center;
    margin: 0;
  }
</style>
