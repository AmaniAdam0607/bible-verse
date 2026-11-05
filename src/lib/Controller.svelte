<script>
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "./api.js";
  import Browser from "./Browser.svelte";
  import CodeTemplate from "./CodeTemplate.svelte";

  let monitors = $state([]);
  let displays = $state([]);
  let assets = $state(null);
  let translations = $state([]);
  let coverage = $state([]);
  let activeIds = $state([]);
  let preview = $state(null);
  let current = $state(null);
  // Sequence guard: only the newest preview request may write `preview`.
  let previewSeq = 0;
  let previewLoading = $state(false);
  let selectedMode = $state("parallel");
  let blanked = $state(false);
  let frozen = $state(false);
  let error = $state("");

  let templates = $state([]);
  let activeTemplate = $state(null);
  let settings = $state(null);
  let history = $state([]);

  const handleKeydown = (e) => {
    if (e.key !== "Enter") return;
    const tag = e.target?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (!preview || previewLoading) return;
    e.preventDefault();
    goLive();
  };

  $effect(() => {
    if (!settings?.keyboardShortcuts) return;
    window.addEventListener("keydown", handleKeydown);
    return () => window.removeEventListener("keydown", handleKeydown);
  });

  onMount(() => {
    const unlisteners = [];

    (async () => {
      try {
        unlisteners.push(
          await listen("controller:displays-changed", (e) => {
            displays = e.payload;
            // Keep the per-screen switches in step with reality (a window may
            // have been closed from the OS).
            api.listMonitors().then((list) => (monitors = list)).catch(() => {});
          })
        );
        unlisteners.push(
          await listen("controller:templates-changed", (e) => {
            templates = e.payload.templates;
            activeTemplate = e.payload.active;
          })
        );
        unlisteners.push(
          await listen("controller:settings-changed", (e) => {
            settings = e.payload;
          })
        );
        unlisteners.push(
          await listen("assets-changed", (e) => {
            assets = e.payload;
          })
        );
        unlisteners.push(
          await listen("controller:history-changed", (e) => {
            history = e.payload;
          })
        );

        const [mon, tr, tbundle, s, ast, cov, hist] = await Promise.all([
          api.listMonitors(),
          api.listTranslations(),
          api.listTemplates(),
          api.getSettings(),
          api.listAssets().catch(() => null),
          api.translationCoverage().catch(() => []),
          api.listHistory().catch(() => []),
        ]);
        monitors = mon;
        translations = tr;
        templates = tbundle.templates;
        activeTemplate = tbundle.active;
        history = hist;
        settings = s;
        assets = ast;
        coverage = cov;

        current = await api.getCurrentVerse().catch(() => null);
        const list = await api.listDisplays().catch(() => []);
        if (list[0]?.mode) selectedMode = list[0].mode;
      } catch (e) {
        error = String(e);
      }
    })();

    return () => {
      unlisteners.forEach((fn) => fn());
    };
  });

  function coverageSets(cov) {
    return new Map(cov.map((c) => [c.id, new Set(c.books ?? [])]));
  }

  /** Best-covered translation containing a representative book of a testament. */
  function pickCovered(testament, list, sets) {
    const key = testament === "ot" ? "Genesis" : "Matthew";
    let best = null;
    for (const t of list) {
      const books = sets.get(t.id);
      if (!books?.has(key)) continue;
      if (!best || books.size > best.size) best = { id: t.id, size: books.size };
    }
    return best?.id ?? null;
  }

  let currentTestament = $state(null);
  // True once the operator has chosen versions themselves; from then on the
  // configured defaults stop taking over the selection.
  let customSelection = $state(false);

  /** The default active set: one version for the OT, one for the NT. */
  function defaultForTestament(testament) {
    if (!testament) return null;
    const configured =
      testament === "ot"
        ? settings?.defaultOtTranslationId
        : settings?.defaultNtTranslationId;
    if (configured && translations.some((t) => t.id === configured)) {
      return configured;
    }
    return pickCovered(testament, translations, coverageSets(coverage));
  }

  /**
   * Until the operator picks versions themselves, the selection follows the
   * testament of the passage: an OT reference shows the OT default, an NT
   * reference the NT default — never both.
   */
  function applyTestament(testament) {
    if (!testament || testament === currentTestament) return;
    currentTestament = testament;
    if (!customSelection) {
      activeIds = [defaultForTestament(testament)].filter(Boolean);
    }
  }

  /** Applying a default from Config takes over the selection immediately. */
  function applyDefaultVersions() {
    customSelection = false;
    if (!currentTestament) return;
    activeIds = [defaultForTestament(currentTestament)].filter(Boolean);
    if (preview) loadPreview(preview.reference);
  }

  async function loadPreview(reference) {
    const seq = ++previewSeq;
    previewLoading = true;
    try {
      const next = await api.previewVerse(reference, activeIds, selectedMode);
      if (seq !== previewSeq) return; // a newer selection won the race
      preview = next;
      error = "";
    } catch (e) {
      if (seq !== previewSeq) return;
      error = String(e);
      preview = null;
    } finally {
      if (seq === previewSeq) previewLoading = false;
    }
  }

  async function goLive() {
    // Never send a stale verse: wait until the newest preview has landed.
    if (previewLoading || !preview) return;
    try {
      current = await api.showVerse(preview.reference, activeIds, preview.mode);
      blanked = false;
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  async function clearPreview() {
    preview = null;
  }

  async function handleVerseSelected(reference, testament) {
    applyTestament(testament);
    await loadPreview(reference);
  }

  function handleReferenceSelected(reference, testament) {
    applyTestament(testament);
    loadPreview(reference);
  }

  /** A history entry puts the same passage (and versions) back in preview. */
  function handlePickHistory(entry, testament) {
    if (!entry) return;
    applyTestament(testament);
    const ids = (entry.translationIds ?? []).filter((id) =>
      translations.some((t) => t.id === id)
    );
    if (ids.length) {
      customSelection = true;
      activeIds = ids;
    }
    if (entry.mode) selectedMode = entry.mode;
    loadPreview(entry.reference);
  }

  async function toggleTranslation(id) {
    // The first pick replaces the automatic default; after that it's a plain
    // multi-select. Deselecting everything restores the default.
    if (!customSelection) {
      customSelection = true;
      activeIds = [id];
    } else if (activeIds.includes(id)) {
      activeIds = activeIds.filter((x) => x !== id);
    } else {
      activeIds = [...activeIds, id];
    }

    if (!activeIds.length) {
      customSelection = false;
      activeIds = [defaultForTestament(currentTestament)].filter(Boolean);
    }

    if (!preview) return;

    // Re-fetch for the *current* reference, but don't clobber a newer pick.
    const reference = preview.reference;
    const seq = ++previewSeq;
    previewLoading = true;
    try {
      const next = await api.previewVerse(reference, activeIds, selectedMode);
      if (seq === previewSeq) preview = next;
    } catch {
      if (seq === previewSeq) preview = null;
    } finally {
      if (seq === previewSeq) previewLoading = false;
    }
  }

  function setMode(mode) {
    selectedMode = mode;
    if (preview) preview = { ...preview, mode };
  }

  async function toggleBlank() {
    blanked = await api.blank(!blanked);
  }
  async function toggleFreeze() {
    frozen = await api.freeze(!frozen);
  }
  async function doClear() {
    await api.clear();
    current = null;
  }

  async function handleSelectTemplate(id) {
    try {
      activeTemplate = await api.setActiveTemplate(id);
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  function handleLiveTemplatePreview(draft) {
    activeTemplate = draft;
  }

  async function handleSaveTemplate(draft) {
    try {
      activeTemplate = await api.saveTemplate(draft);
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  async function handleCreateTemplate() {
    try {
      const created = await api.createTemplate("Untitled template");
      activeTemplate = await api.setActiveTemplate(created.id);
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  async function handleDuplicateTemplate(id) {
    try {
      const copy = await api.duplicateTemplate(id);
      activeTemplate = await api.setActiveTemplate(copy.id);
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  async function handleDeleteTemplate(id) {
    try {
      const bundle = await api.deleteTemplate(id);
      templates = bundle.templates;
      activeTemplate = bundle.active;
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  function handleLiveSettingsChange(draft) {
    settings = draft;
  }

  async function handleSaveSettings(draft) {
    try {
      settings = await api.saveSettings(draft);
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  async function handleResetSettings() {
    try {
      settings = await api.resetSettings();
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  // Every screen starts switched off; the operator picks where verses show.
  async function handleToggleMonitor(monitorId, enabled) {
    try {
      monitors = await api.setMonitorDisplay(monitorId, enabled);
      displays = await api.listDisplays();
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  async function handleCloseDisplay(label) {
    try {
      await api.closeDisplay(label);
      const list = await api.listMonitors();
      monitors = list;
      displays = await api.listDisplays();
      error = "";
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="shell">
  {#if error}
    <pre class="error">{error}</pre>
  {/if}

  <main>
    <section class="stage-area">
      <Browser
        {translations}
        {activeIds}
        onToggleTranslation={toggleTranslation}
        onVerseSelected={handleVerseSelected}
        onReferenceSelected={handleReferenceSelected}
        {history}
        onPickHistory={handlePickHistory}
        {settings}
        {displays}
        {monitors}
        onLiveChange={handleLiveSettingsChange}
        onSave={handleSaveSettings}
        onReset={handleResetSettings}
        onToggleMonitor={handleToggleMonitor}
        onCloseDisplay={handleCloseDisplay}
        {blanked}
        {frozen}
        onToggleBlank={toggleBlank}
        onToggleFreeze={toggleFreeze}
        onClear={doClear}
        {selectedMode}
        onSetMode={setMode}
        {assets}
        {coverage}
        visibleIds={settings?.visibleTranslationIds ?? null}
        onApplyDefaults={applyDefaultVersions}
        {templates}
        activeTemplate={activeTemplate}
        onSelectTemplate={handleSelectTemplate}
        onLivePreviewTemplate={handleLiveTemplatePreview}
        onSaveTemplate={handleSaveTemplate}
        onCreateTemplate={handleCreateTemplate}
        onDuplicateTemplate={handleDuplicateTemplate}
        onDeleteTemplate={handleDeleteTemplate}
      />
    </section>

    <aside class="rail">
      <section class="preview">
        <header>
          <span class="label">
            Preview
            {#if preview}
              <span class="pv-ref-badge">{preview.reference}</span>
            {/if}
            {#if activeTemplate}
              <span class="tpl-name">· {activeTemplate.name}</span>
            {/if}
          </span>
          {#if preview}
            <button class="ghost" onclick={clearPreview} title="Clear preview">✕</button>
          {/if}
        </header>

        <div class="preview-stage" class:idle={!preview}>
          {#if preview && activeTemplate}
            {#if activeTemplate.code && activeTemplate.code.trim()}
              <div class="pv-code">
                <CodeTemplate template={activeTemplate} payload={preview} {assets} />
              </div>
            {:else}
            <div
              class="pv-verse mode-{preview.mode}"
              style:--bg={activeTemplate.background}
              style:--fg={activeTemplate.foreground}
              style:--ref-color={activeTemplate.referenceColor}
              style:--tag-color={activeTemplate.tagColor}
              style:--font-family={activeTemplate.fontFamily}
              style:--font-size="{activeTemplate.fontSize * 3.6}px"
              style:--font-weight={activeTemplate.fontWeight}
              style:--line-height={activeTemplate.lineHeight}
              style:--letter-spacing="{activeTemplate.letterSpacing}em"
              style:--ref-scale={activeTemplate.referenceScale}
              style:--tag-scale={activeTemplate.tagScale}
              style:--align={activeTemplate.textAlign}
            >
              {#if activeTemplate.showReference}
                <div class="pv-reference">
                  {activeTemplate.uppercaseReference
                    ? preview.reference.toUpperCase()
                    : preview.reference}
                </div>
              {/if}
              <div class="pv-lines">
                {#each preview.lines as line (line.translationId)}
                  <div class="pv-line">
                    {#if activeTemplate.showTag && preview.mode !== "single"}
                      <span class="pv-tag">{line.abbreviation}</span>
                    {/if}
                    <p>{line.text}</p>
                  </div>
                {/each}
              </div>
            </div>
            {/if}
          {:else}
            <p class="pv-idle">Select a verse to preview</p>
          {/if}
        </div>

        <button class="go-live" disabled={!preview || previewLoading} onclick={goLive} title="Enter">
          GO LIVE
          <small>{previewLoading ? "Loading…" : "Enter ↵"}</small>
        </button>
      </section>

      <!-- What is actually on screen right now (not a copy of the preview). -->
      <section class="live-panel" class:live={!!current}>
        <div class="live-head">
          <span class="dot"></span>
          <span class="live-label">
            {current ? `LIVE · ${current.mode.toUpperCase()}` : "OFF AIR"}
          </span>
        </div>

        {#if current}
          <div class="sum-row">
            <span>Verse</span>
            <strong>{current.reference}</strong>
          </div>
          <div class="sum-row">
            <span>Versions</span>
            <strong>{current.lines.map((l) => l.abbreviation).join(" · ")}</strong>
          </div>
          <div class="sum-row">
            <span>Lines</span>
            <strong>{current.lines.length}</strong>
          </div>

          <ul class="sum-lines">
            {#each current.lines as line (line.translationId)}
              <li>
                <em>{line.abbreviation}</em>
                <span>{line.text}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    </aside>
  </main>
</div>

<style>
  /* ── shell: flexbox so conditional error row is harmless ──── */

  .shell {
    display: flex;
    flex-direction: column;
    height: 100dvh;
    min-height: 0;
    overflow: hidden;
  }

  /* ── error ─────────────────────────────────────────────────── */

  .error {
    color: #c33;
    background: #fee;
    padding: 10px clamp(16px, 1.4vw, 24px);
    margin: 0;
    font-size: 12px;
    flex-shrink: 0;
  }

  /* ── main grid ─────────────────────────────────────────────── */

  main {
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(360px, 30vw, 520px);
    grid-template-rows: minmax(0, 1fr);
    gap: 1px;
    background: #e5e7eb;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .stage-area {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    background: #fff;
    min-height: 0;
    overflow: hidden;
  }

  /* ── right rail ── */

  .rail {
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 1px;
    background: #e5e7eb;
    min-height: 0;
    overflow: hidden;
  }

  .preview {
    display: grid;
    grid-template-rows: auto minmax(clamp(140px, 24vh, 320px), 1fr) auto;
    gap: clamp(10px, 1.2vh, 16px);
    padding: clamp(12px, 1.4vh, 18px) clamp(12px, 1.2vw, 18px);
    background: #fff;
    min-height: 0;
    overflow-y: auto;
  }
  .preview header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0;
    border: none;
    background: none;
    flex-shrink: 0;
  }
  .preview .label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: #6b7280;
  }
  .preview .tpl-name {
    font-weight: 400;
    text-transform: none;
    letter-spacing: 0;
    color: #9ca3af;
    font-size: 10px;
    margin-left: 4px;
  }
  .preview .pv-ref-badge {
    margin-left: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    background: #eef2ff;
    color: #3730a3;
    font-family: ui-monospace, monospace;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.02em;
    text-transform: none;
  }
  .preview .ghost {
    background: none;
    border: none;
    cursor: pointer;
    font-size: 14px;
    color: #9ca3af;
    padding: 2px 8px;
    border-radius: 4px;
    line-height: 1;
  }
  .preview .ghost:hover { background: #f3f4f6; color: #374151; }

  .preview-stage {
    background: #05070d;
    border-radius: 10px;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background-color 0.2s ease;
  }
  .preview-stage.idle { background: #0b0f18; }
  .pv-code {
    width: 100%;
    height: 100%;
    background: #05070d;
  }
  .pv-idle {
    color: #2a3555;
    font-size: clamp(12px, 0.9vw, 14px);
    margin: 0;
    letter-spacing: 0.04em;
  }

  .pv-verse {
    background: var(--bg);
    color: var(--fg);
    font-family: var(--font-family);
    padding: clamp(14px, 1.6vw, 22px) clamp(12px, 1.2vw, 18px);
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: stretch;
    gap: calc(var(--font-size) * 0.5);
    height: 100%;
    width: 100%;
    text-align: var(--align);
    overflow-y: auto;
    transition: background-color 0.2s ease, color 0.2s ease;
  }
  .pv-reference {
    font-size: calc(var(--font-size) * var(--ref-scale));
    font-weight: 600;
    letter-spacing: 0.16em;
    color: var(--ref-color);
    transition: color 0.2s ease;
  }
  .pv-lines {
    display: flex;
    flex-direction: column;
    gap: calc(var(--font-size) * 0.4);
  }
  .pv-lines.mode-compare {
    flex-direction: row;
    align-items: flex-start;
    gap: calc(var(--font-size) * 0.6);
    text-align: left;
  }
  .pv-lines.mode-compare .pv-line { flex: 1; }
  .pv-line { display: flex; flex-direction: column; gap: 0.1em; }
  .pv-line p {
    margin: 0;
    font-size: var(--font-size);
    font-weight: var(--font-weight);
    line-height: var(--line-height);
    letter-spacing: var(--letter-spacing);
  }
  .pv-tag {
    font-family: ui-monospace, monospace;
    font-size: calc(var(--font-size) * var(--tag-scale));
    letter-spacing: 0.16em;
    color: var(--tag-color);
    opacity: 0.9;
    transition: color 0.2s ease;
  }

  .go-live {
    padding: clamp(12px, 1.6vh, 18px);
    background: #5b8cff;
    border: none;
    border-radius: 10px;
    color: #fff;
    font-family: inherit;
    font-size: clamp(13px, 1vw, 16px);
    font-weight: 700;
    letter-spacing: 0.14em;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    transition: background 0.12s ease, transform 0.06s ease;
    flex-shrink: 0;
  }
  .go-live:hover:not(:disabled) { background: #4a7bf0; }
  .go-live:active:not(:disabled) { transform: scale(0.99); }
  .go-live:disabled {
    background: #d1d5db;
    color: #9ca3af;
    cursor: not-allowed;
  }
  .go-live small {
    font-size: 10px;
    font-weight: 500;
    letter-spacing: 0.05em;
    opacity: 0.85;
    padding: 2px 6px;
    background: rgba(255, 255, 255, 0.15);
    border-radius: 4px;
  }
  .go-live:disabled small { background: rgba(0, 0, 0, 0.05); }

  /* ── what is live right now ── */
  .live-panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: clamp(10px, 1.1vh, 14px) clamp(14px, 1.2vw, 20px);
    background: #fff;
    overflow-y: auto;
    min-height: 0;
  }
  .live-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .live-head .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #d1d5db;
    flex-shrink: 0;
  }
  .live-panel.live .dot {
    background: #ef4444;
    box-shadow: 0 0 0 4px rgba(239, 68, 68, 0.15);
    animation: pulse 2s ease-in-out infinite;
  }
  @keyframes pulse {
    0%, 100% { box-shadow: 0 0 0 4px rgba(239, 68, 68, 0.15); }
    50% { box-shadow: 0 0 0 6px rgba(239, 68, 68, 0.08); }
  }
  .live-label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: #9ca3af;
  }
  .live-panel.live .live-label { color: #ef4444; }
  .sum-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }
  .sum-row span {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: #9ca3af;
  }
  .sum-row strong {
    font-family: ui-monospace, monospace;
    font-size: 11.5px;
    font-weight: 600;
    color: #111827;
    text-align: right;
  }
  .sum-lines {
    list-style: none;
    margin: 4px 0 0;
    padding: 8px 0 0;
    border-top: 1px solid #e5e7eb;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 22vh;
    overflow-y: auto;
  }
  .sum-lines li {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 11.5px;
    line-height: 1.4;
  }
  .sum-lines em {
    flex-shrink: 0;
    font-style: normal;
    font-family: ui-monospace, monospace;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.05em;
    padding: 1px 6px;
    border-radius: 999px;
    background: #e0e7ff;
    color: #3730a3;
  }
  .sum-lines span { color: #374151; }
</style>
