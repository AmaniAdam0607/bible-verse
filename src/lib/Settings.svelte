<script>
  import { onMount } from "svelte";
  import { api } from "./api.js";

  let {
    settings,
    onLiveChange,   // (draft) => void         — instant
    onSave,         // (draft) => Promise<void>
    onReset,        // () => Promise<void>
    displays = [],
    monitors = [],
    translations = [],
    coverage = [],
    onApplyDefaults,
    onToggleMonitor,
    onCloseDisplay,
    // runtime controls, surfaced here so the preview rail stays clean
    blanked = false,
    frozen = false,
    onToggleBlank,
    onToggleFreeze,
    onClear,
    selectedMode = "parallel",
    onSetMode,
    embedded = false,
  } = $props();

  let draft = $state(null);
  let lastLoaded = $state(null);

  // "cards" is the configuration index; any other value is an open section.
  let view = $state("cards");

  // Which store is serving verse text (imported database vs seed fallback).
  let storeInfo = $state(null);

  // LAN URL for browser displays (phones/tablets on the same network).
  let webDisplay = $state(null);

  // Sync draft when the incoming settings reference changes (e.g. on load
  // or on reset), but not on every keystroke.
  $effect(() => {
    if (!settings) return;
    const fingerprint = JSON.stringify(settings);
    if (fingerprint === lastLoaded) return;
    draft = { ...settings };
    lastLoaded = fingerprint;
  });

  let saveTimer;
  function touch(patch) {
    if (!draft) return;
    draft = { ...draft, ...patch };
    onLiveChange?.(draft);
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => onSave?.(draft), 400);
  }

  async function doReset() {
    if (!confirm("Reset all settings to defaults?")) return;
    await onReset?.();
  }

  async function copyWebUrl() {
    if (!webDisplay?.url) return;
    try {
      await navigator.clipboard.writeText(webDisplay.url);
    } catch {
      /* clipboard may be unavailable; the URL stays selectable */
    }
  }

  const MODES = [
    { value: "parallel", title: "Parallel", desc: "All translations stacked" },
    { value: "single", title: "Single", desc: "One translation, centered" },
    { value: "compare", title: "Compare", desc: "Two translations side by side" },
  ];

  const SECTIONS = [
    { id: "transport", title: "Transport", desc: "Blank the output, freeze the verse, or clear the screen." },
    { id: "mode", title: "Display mode", desc: "How multiple translations are arranged on screen." },
    { id: "versions", title: "Default versions", desc: "Shown automatically for Old and New Testament references." },
    { id: "visible", title: "Visible versions", desc: "Which downloaded versions appear in the selector." },
    { id: "displays", title: "Screens", desc: "Choose which detected screens show verses. All are off by default." },
    { id: "bible", title: "Bible data", desc: "Where verse text is coming from." },
    { id: "identity", title: "Identity", desc: "Shown on the display window when no verse is on screen." },
    { id: "startup", title: "Startup", desc: "How the app behaves when it launches." },
    { id: "defaults", title: "Defaults", desc: "Applied to newly opened display windows." },
    { id: "behavior", title: "Behavior", desc: "Keyboard and interaction preferences." },
    { id: "reset", title: "Reset", desc: "Restore every setting to its default.", danger: true },
  ];

  const current = $derived(SECTIONS.find((s) => s.id === view) ?? null);

  function summary(id) {
    if (!draft) return "";
    switch (id) {
      case "transport":
        if (blanked) return "Blanked";
        if (frozen) return "Frozen";
        return "On air";
      case "mode": return selectedMode;
      case "versions": {
        const label = (id) =>
          translations.find((t) => t.id === id)?.abbreviation ?? "Auto";
        return `OT ${label(draft.defaultOtTranslationId)} · NT ${label(draft.defaultNtTranslationId)}`;
      }
      case "displays": return displays.length ? `${displays.length} open` : "None open";
      case "visible": {
        const ids = draft.visibleTranslationIds;
        if (ids == null) return `All ${translations.length}`;
        return `${ids.length} of ${translations.length} shown`;
      }
      case "bible":
        if (!storeInfo) return "";
        return storeInfo.provider === "sqlite"
          ? `${storeInfo.translations} translations`
          : "Seed data only";
      case "identity": return draft.churchName?.trim() || "Not set";
      case "startup": return draft.alwaysOnTop ? "Always on top" : "Normal windows";
      case "defaults": return draft.defaultMode ?? "";
      case "behavior": return draft.keyboardShortcuts ? "Shortcuts on" : "Shortcuts off";
      default: return "";
    }
  }

  function openSection(id) {
    view = id;
  }

  // Which versions can serve each testament, for the default pickers.
  const coverageSets = $derived(
    new Map(coverage.map((c) => [c.id, new Set(c.books ?? [])]))
  );
  const otVersions = $derived(
    translations.filter(
      (t) => isVisible(t.id) && coverageSets.get(t.id)?.has("Genesis")
    )
  );
  const ntVersions = $derived(
    translations.filter(
      (t) => isVisible(t.id) && coverageSets.get(t.id)?.has("Matthew")
    )
  );

  /** `null` means "every downloaded version is shown". */
  function isVisible(id) {
    const ids = draft?.visibleTranslationIds;
    if (ids == null) return true;
    return ids.includes(id);
  }

  function setVisible(id, shown) {
    const current =
      draft?.visibleTranslationIds ?? translations.map((t) => t.id);
    const next = shown
      ? [...new Set([...current, id])]
      : current.filter((x) => x !== id);
    touch({ visibleTranslationIds: next });
  }

  function setAllVisible(shown) {
    // Unset (null) is the natural "all" state; empty means none.
    touch({ visibleTranslationIds: shown ? null : [] });
  }

  function setDefaultVersion(which, value) {
    touch(
      which === "ot"
        ? { defaultOtTranslationId: value }
        : { defaultNtTranslationId: value }
    );
    onApplyDefaults?.({
      ot: draft?.defaultOtTranslationId ?? null,
      nt: draft?.defaultNtTranslationId ?? null,
    });
  }

  function backToCards() {
    view = "cards";
  }

  onMount(() => {
    api
      .storeInfo()
      .then((info) => (storeInfo = info))
      .catch(() => (storeInfo = null));

    api
      .webDisplayInfo()
      .then((info) => (webDisplay = info))
      .catch(() => (webDisplay = null));

    const onKey = (e) => {
      if (e.key !== "Escape") return;
      const tag = e.target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (view === "cards") return;
      e.preventDefault();
      backToCards();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
</script>

<div class="config">
  {#if view !== "cards" || !embedded}
    <header class="config-head">
      {#if view === "cards"}
        <span class="title">Configuration</span>
      {:else}
        <button class="back" onclick={backToCards} title="Back (Esc)">
          <span aria-hidden="true">←</span>
          <span class="back-label">Back</span>
        </button>
        <nav class="crumbs" aria-label="Breadcrumb">
          <button class="crumb" onclick={backToCards}>Configuration</button>
          <span class="sep">›</span>
          <span class="crumb current">{current?.title ?? ""}</span>
        </nav>
      {/if}
    </header>
  {/if}

  <div class="config-stage">
    {#key view}
      <div class="flow-in">
        {#if !draft}
          <p class="empty">Loading settings…</p>
        {:else if view === "cards"}
          <div class="cat-grid">
            {#each SECTIONS as s (s.id)}
              <button
                class="cat-card"
                class:danger={s.danger}
                onclick={() => openSection(s.id)}
              >
                <span class="cat-title">{s.title}</span>
                <span class="cat-desc">{s.desc}</span>
                {#if summary(s.id)}<span class="cat-meta">{summary(s.id)}</span>{/if}
              </button>
            {/each}
          </div>
        {:else if view === "transport"}
          <div class="form-wrap">
            <div class="action-cards">
              <button class="action-card" class:on={blanked} onclick={onToggleBlank}>
                <span class="ac-title">{blanked ? "Unblank" : "Blank"}</span>
                <span class="ac-desc">Hide all output on the displays</span>
              </button>
              <button class="action-card" class:on={frozen} onclick={onToggleFreeze}>
                <span class="ac-title">{frozen ? "Unfreeze" : "Freeze"}</span>
                <span class="ac-desc">Hold the current verse in place</span>
              </button>
              <button class="action-card" onclick={onClear}>
                <span class="ac-title">Clear</span>
                <span class="ac-desc">Remove the verse from screen</span>
              </button>
            </div>
          </div>
        {:else if view === "mode"}
          <div class="form-wrap">
            <div class="action-cards">
              {#each MODES as m (m.value)}
                <button
                  class="action-card"
                  class:on={selectedMode === m.value}
                  onclick={() => onSetMode?.(m.value)}
                >
                  <span class="ac-title">{m.title}</span>
                  <span class="ac-desc">{m.desc}</span>
                </button>
              {/each}
            </div>
            <p class="warn-note">Applies to the next verse you send live.</p>
          </div>
        {:else if view === "bible"}
          <div class="form-wrap">
            {#if storeInfo?.provider === "sqlite"}
              <p class="data-ok">Imported database in use.</p>
            {:else}
              <p class="data-warn">
                Running on <strong>seed data</strong> — only a handful of sample verses exist,
                so most references will show nothing. Import the database (or rebuild the app so
                it picks one up), then restart.
              </p>
            {/if}

            <div class="data-rows">
              <div class="data-row">
                <span>Source</span>
                <strong>{storeInfo?.provider ?? "unknown"}</strong>
              </div>
              <div class="data-row">
                <span>Translations</span>
                <strong>{storeInfo?.translations ?? "—"}</strong>
              </div>
              <div class="data-row">
                <span>Verses</span>
                <strong>{(storeInfo?.verses ?? 0).toLocaleString()}</strong>
              </div>
              <div class="data-row">
                <span>Database</span>
                <code>{storeInfo?.database ?? "—"}</code>
              </div>
            </div>

            <p class="warn-note">
              Import or refresh the database with <code>python3 bibles/import_ebible.py</code>,
              then restart the app.
            </p>
          </div>
        {:else if view === "versions"}
          <div class="form-wrap">
            <label class="field">
              <span>Old Testament version</span>
              <select
                value={draft.defaultOtTranslationId ?? ""}
                onchange={(e) => setDefaultVersion("ot", e.currentTarget.value || null)}
              >
                <option value="">Automatic — best-covered</option>
                {#each otVersions as t (t.id)}
                  <option value={t.id}>{t.abbreviation} — {t.name}</option>
                {/each}
              </select>
            </label>

            <label class="field">
              <span>New Testament version</span>
              <select
                value={draft.defaultNtTranslationId ?? ""}
                onchange={(e) => setDefaultVersion("nt", e.currentTarget.value || null)}
              >
                <option value="">Automatic — best-covered</option>
                {#each ntVersions as t (t.id)}
                  <option value={t.id}>{t.abbreviation} — {t.name}</option>
                {/each}
              </select>
            </label>

            <p class="warn-note">
              These show automatically until you pick other versions in the Translations
              list. Only versions containing that testament are offered —
              a New-Testament-only version can't serve an Old Testament reference.
            </p>
          </div>
        {:else if view === "visible"}
          <div class="form-wrap">
            <div class="vis-head">
              <span>Show in the version selector</span>
              <div class="vis-actions">
                <button onclick={() => setAllVisible(true)}>All</button>
                <button onclick={() => setAllVisible(false)}>None</button>
              </div>
            </div>
            <p class="warn-note">
              Unchecked versions stay downloaded and can still be used as defaults — they
              just don't list in the selector.
            </p>
            <ul class="vis-list">
              {#each translations as t (t.id)}
                <li>
                  <label class="check">
                    <input
                      type="checkbox"
                      checked={isVisible(t.id)}
                      onchange={(e) => setVisible(t.id, e.currentTarget.checked)}
                    />
                    <span><strong>{t.abbreviation}</strong>{t.name}</span>
                  </label>
                </li>
              {/each}
            </ul>
          </div>
        {:else if view === "identity"}
          <div class="form-wrap">
            <label class="field">
              <span>Church name</span>
              <input
                type="text"
                placeholder="Grace Community Church"
                value={draft.churchName}
                oninput={(e) => touch({ churchName: e.currentTarget.value })}
              />
            </label>
            <label class="field">
              <span>Idle message</span>
              <input
                type="text"
                placeholder="Waiting for scripture"
                value={draft.idleMessage}
                oninput={(e) => touch({ idleMessage: e.currentTarget.value })}
              />
            </label>
            <label class="check">
              <input
                type="checkbox"
                checked={draft.showBranding}
                onchange={(e) => touch({ showBranding: e.currentTarget.checked })}
              />
              <span>Show branding on the idle screen</span>
            </label>
          </div>
        {:else if view === "startup"}
          <div class="form-wrap">
            <label class="check">
              <input
                type="checkbox"
                checked={draft.alwaysOnTop}
                onchange={(e) => touch({ alwaysOnTop: e.currentTarget.checked })}
              />
              <span>Keep display windows always on top</span>
            </label>
            <p class="warn-note">
              Screens are never opened automatically — choose them under
              <strong>Screens</strong>.
            </p>
          </div>
        {:else if view === "defaults"}
          <div class="form-wrap">
            <label class="field">
              <span>Default display mode</span>
              <select
                value={draft.defaultMode}
                onchange={(e) => touch({ defaultMode: e.currentTarget.value })}
              >
                {#each MODES as m (m.value)}
                  <option value={m.value}>{m.title} — {m.desc}</option>
                {/each}
              </select>
            </label>
          </div>
        {:else if view === "behavior"}
          <div class="form-wrap">
            <label class="check">
              <input
                type="checkbox"
                checked={draft.keyboardShortcuts}
                onchange={(e) => touch({ keyboardShortcuts: e.currentTarget.checked })}
              />
              <span>Enable keyboard shortcuts (<code>Enter</code> takes the preview live)</span>
            </label>
          </div>
        {:else if view === "displays"}
          <div class="form-wrap">
            <p class="empty-note">
              Every screen starts off. Switch on only the ones on stage — verses
              are sent to all of them.
            </p>

            <div class="monitor-grid">
              {#each monitors as mon (mon.id)}
                <label class="monitor-card" class:on={mon.open}>
                  <span class="monitor-text">
                    <strong>{mon.name}</strong>
                    <span class="monitor-meta">
                      {mon.width}×{mon.height}
                      {#if mon.isPrimary}<em>primary</em>{/if}
                      {#if mon.isBuiltin}<em>built-in</em>{/if}
                    </span>
                  </span>
                  <input
                    class="switch"
                    type="checkbox"
                    checked={mon.open}
                    onchange={(e) => onToggleMonitor?.(mon.id, e.currentTarget.checked)}
                    aria-label="Show verses on {mon.name}"
                  />
                </label>
              {:else}
                <p class="empty-note">No monitors detected.</p>
              {/each}
            </div>

            {#if displays.length > 0}
              <ul class="display-list">
                {#each displays as d (d.label)}
                  <li>
                    <span class="dot"></span>
                    <strong>{d.monitor ?? d.label}</strong>
                    <span class="mode">{d.mode}</span>
                    <button
                      class="ghost"
                      onclick={() => onCloseDisplay?.(d.label)}
                      title="Close window"
                    >Close</button>
                  </li>
                {/each}
              </ul>
            {/if}

            <div class="web-display">
              <span class="label">Browser display</span>
              {#if webDisplay?.url}
                <div class="web-url">
                  <code>{webDisplay.url}</code>
                  <button class="ghost" onclick={copyWebUrl}>Copy</button>
                </div>
                <p class="empty-note">
                  Open this on any device on the same network.
                </p>
              {:else if webDisplay?.error}
                <p class="empty-note">Not available — {webDisplay.error}</p>
              {:else}
                <p class="empty-note">Starting…</p>
              {/if}
            </div>
          </div>
        {:else if view === "reset"}
          <div class="form-wrap">
            <p class="warn-note">
              This clears every preference and restores the built-in defaults.
            </p>
            <button class="danger-btn" onclick={doReset}>
              Reset all settings to defaults
            </button>
          </div>
        {/if}
      </div>
    {/key}
  </div>
</div>

<style>
  .config {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: #fff;
  }

  /* ── header ── */
  .config-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px clamp(16px, 2vw, 28px);
    border-bottom: 1px solid #e5e7eb;
    min-height: 48px;
  }
  .config-head .title {
    font-size: 13px;
    font-weight: 650;
    color: #111827;
  }
  .back {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 12px;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    color: #374151;
    background: #fff;
    border: 1px solid #d1d5db;
    border-radius: 999px;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.12s, border-color 0.12s, transform 0.12s;
  }
  .back:hover { background: #f3f4f6; border-color: #9ca3af; }
  .back:active { transform: translateX(-1px); }

  .crumbs {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    overflow: hidden;
  }
  .crumb {
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    padding: 5px 9px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    color: #6b7280;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.12s, color 0.12s;
  }
  .crumb:hover { background: #f3f4f6; color: #111827; }
  .crumb.current { color: #111827; cursor: default; }
  .crumb.current:hover { background: transparent; }
  .sep { color: #d1d5db; font-size: 12px; }

  /* ── stage ── */
  .config-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .flow-in {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    animation: flow-in 240ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  @keyframes flow-in {
    from { opacity: 0; transform: translateY(10px); }
    to { opacity: 1; transform: none; }
  }
  @media (prefers-reduced-motion: reduce) {
    .flow-in { animation: none; }
  }

  /* ── configuration index cards ── */
  .cat-grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 14px;
    align-content: start;
    padding: clamp(16px, 2.4vh, 28px) clamp(16px, 2.4vw, 32px);
  }
  .cat-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
    padding: 18px 20px;
    font: inherit;
    text-align: left;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 12px;
    cursor: pointer;
    transition: background 0.14s, border-color 0.14s, transform 0.14s, box-shadow 0.14s;
  }
  .cat-card:hover {
    background: #eef2ff;
    border-color: #c7d2fe;
    transform: translateY(-2px);
    box-shadow: 0 8px 20px rgba(91, 140, 255, 0.16);
  }
  .cat-title { font-size: 14px; font-weight: 650; color: #111827; }
  .cat-desc {
    font-size: 12px;
    line-height: 1.35;
    color: #6b7280;
  }
  .cat-meta {
    margin-top: auto;
    padding-top: 8px;
    font-size: 10px;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: #9ca3af;
  }
  .cat-card.danger:hover {
    background: #fef2f2;
    border-color: #fecaca;
    box-shadow: 0 8px 20px rgba(185, 28, 28, 0.12);
  }
  .cat-card.danger .cat-title { color: #b91c1c; }

  /* ── section forms ── */
  .form-wrap {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    width: 100%;
    max-width: 640px;
    margin: 0 auto;
    padding: clamp(18px, 2.6vh, 30px) clamp(16px, 2.4vw, 32px) 40px;
    box-sizing: border-box;
  }

  /* runtime control cards (transport / mode) */
  .action-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 12px;
  }
  .action-card {
    display: flex;
    flex-direction: column;
    gap: 5px;
    align-items: flex-start;
    padding: 16px 18px;
    font: inherit;
    text-align: left;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 12px;
    cursor: pointer;
    transition: background 0.14s, border-color 0.14s, transform 0.14s, box-shadow 0.14s;
  }
  .action-card:hover {
    background: #eef2ff;
    border-color: #c7d2fe;
    transform: translateY(-2px);
    box-shadow: 0 8px 20px rgba(91, 140, 255, 0.16);
  }
  .action-card.on {
    background: #5b8cff;
    border-color: #5b8cff;
    color: #fff;
  }
  .ac-title { font-size: 14px; font-weight: 650; color: #111827; }
  .action-card.on .ac-title { color: #fff; }
  .ac-desc { font-size: 12px; line-height: 1.35; color: #6b7280; }
  .action-card.on .ac-desc { color: rgba(255, 255, 255, 0.88); }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 18px;
  }
  .field > span {
    font-size: 12px;
    font-weight: 500;
    color: #6b7280;
  }
  .field input[type="text"],
  .field select {
    padding: 10px 12px;
    font: inherit;
    font-size: 13px;
    color: #111827;
    background: #fff;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
    outline: none;
    width: 100%;
    box-sizing: border-box;
    transition: border-color 0.12s, box-shadow 0.12s;
  }
  .field input[type="text"]:focus,
  .field select:focus {
    border-color: #5b8cff;
    box-shadow: 0 0 0 3px rgba(91, 140, 255, 0.15);
  }

  .check {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 10px;
    margin-bottom: 16px;
    cursor: pointer;
  }
  .check input[type="checkbox"] {
    width: 16px;
    height: 16px;
    accent-color: #5b8cff;
    flex-shrink: 0;
  }
  .check span {
    font-size: 13px;
    color: #111827;
  }
  .check code {
    background: #f3f4f6;
    padding: 1px 5px;
    border-radius: 4px;
    font-family: ui-monospace, monospace;
    font-size: 11px;
  }

  /* display windows */
  .display-list {
    list-style: none;
    margin: 0 0 14px;
    padding: 0;
  }
  .display-list li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
    margin-bottom: 6px;
    font-size: 13px;
  }
  .display-list .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #34d399;
    box-shadow: 0 0 0 3px rgba(52, 211, 153, 0.2);
    flex-shrink: 0;
  }
  .display-list strong {
    font-family: ui-monospace, monospace;
    font-size: 12px;
    color: #111827;
    flex: 1;
  }
  .display-list .mode {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    padding: 2px 8px;
    background: #e0e7ff;
    color: #3730a3;
    border-radius: 999px;
  }
  .display-list .ghost {
    background: none;
    border: none;
    color: #9ca3af;
    font-size: 12px;
    cursor: pointer;
    padding: 2px 8px;
    border-radius: 4px;
  }
  .display-list .ghost:hover { background: #e5e7eb; color: #374151; }

  .empty-note {
    color: #9ca3af;
    font-size: 13px;
    margin: 0 0 14px;
    padding: 14px;
    background: #f9fafb;
    border-radius: 8px;
    border: 1px dashed #e5e7eb;
    text-align: center;
  }

  .monitor-grid {
    display: grid;
    gap: 10px;
  }

  .monitor-card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 12px 14px;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    background: #fff;
    cursor: pointer;
    transition: border-color 0.12s, background 0.12s;
  }
  .monitor-card.on {
    border-color: #5b8cff;
    background: #f2f6ff;
  }

  .monitor-text {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .monitor-text strong {
    font-size: 13px;
    font-weight: 600;
    color: #111827;
  }
  .monitor-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    font-size: 11px;
    color: #6b7280;
  }
  .monitor-meta em {
    font-style: normal;
    font-size: 10px;
    padding: 1px 6px;
    background: #e5e7eb;
    color: #374151;
    border-radius: 4px;
  }

  /* Rounded pill switch, drawn from a checkbox so it stays accessible. */
  .switch {
    appearance: none;
    flex: none;
    width: 40px;
    height: 23px;
    border-radius: 999px;
    background: #d1d5db;
    position: relative;
    cursor: pointer;
    transition: background 0.15s;
  }
  .switch::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 17px;
    height: 17px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25);
    transition: transform 0.15s;
  }
  .switch:checked { background: #5b8cff; }
  .switch:checked::after { transform: translateX(17px); }
  .switch:focus-visible {
    outline: 2px solid #5b8cff;
    outline-offset: 2px;
  }

  .web-display {
    margin-top: 18px;
    padding-top: 16px;
    border-top: 1px dashed #e5e7eb;
  }
  .web-display .label {
    display: block;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: #9ca3af;
    margin-bottom: 8px;
  }
  .web-url {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }
  .web-url code {
    flex: 1;
    padding: 8px 10px;
    background: #f3f4f6;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
    font-family: ui-monospace, monospace;
    font-size: 12px;
    color: #111827;
    user-select: all;
    overflow-x: auto;
    white-space: nowrap;
  }
  .web-url .ghost {
    background: none;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
    padding: 7px 12px;
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    color: #6b7280;
    cursor: pointer;
  }
  .web-url .ghost:hover { background: #f3f4f6; color: #111827; }

  /* visible-versions checklist */
  .vis-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }
  .vis-head span {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: #6b7280;
  }
  .vis-actions { display: flex; gap: 6px; }
  .vis-actions button {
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
  .vis-actions button:hover { background: #e0e7ff; }
  .vis-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    overflow: hidden;
  }
  .vis-list li {
    background: #fff;
    border-bottom: 1px solid #f3f4f6;
  }
  .vis-list li:last-child { border-bottom: none; }
  .vis-list .check {
    width: 100%;
    box-sizing: border-box;
    margin: 0;
    padding: 9px 12px;
  }
  .vis-list .check span { font-size: 12.5px; color: #374151; }
  .vis-list .check strong {
    font-family: ui-monospace, monospace;
    font-size: 11px;
    font-weight: 700;
    color: #3730a3;
    margin-right: 8px;
  }

  .warn-note {
    font-size: 12.5px;
    color: #6b7280;
    line-height: 1.5;
    margin: 0 0 16px;
  }
  .warn-note code {
    background: #f3f4f6;
    padding: 1px 5px;
    border-radius: 4px;
    font-family: ui-monospace, monospace;
    font-size: 11px;
  }

  /* bible data readout */
  .data-ok,
  .data-warn {
    margin: 0 0 14px;
    padding: 10px 14px;
    border-radius: 8px;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .data-ok {
    color: #065f46;
    background: #ecfdf5;
    border: 1px solid #a7f3d0;
  }
  .data-warn {
    color: #92400e;
    background: #fffbeb;
    border: 1px solid #fde68a;
  }
  .data-rows {
    display: flex;
    flex-direction: column;
    gap: 1px;
    background: #e5e7eb;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    overflow: hidden;
    margin-bottom: 16px;
  }
  .data-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 14px;
    padding: 10px 14px;
    background: #fff;
    font-size: 13px;
  }
  .data-row span { color: #6b7280; }
  .data-row strong { color: #111827; font-weight: 600; }
  .data-row code {
    font-family: ui-monospace, monospace;
    font-size: 11px;
    color: #374151;
    word-break: break-all;
    text-align: right;
  }
  .danger-btn {
    padding: 10px 18px;
    background: #fef2f2;
    border: 1px solid #fecaca;
    border-radius: 8px;
    color: #b91c1c;
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.12s;
  }
  .danger-btn:hover { background: #fee2e2; }

  .empty {
    color: #9ca3af;
    font-size: 13px;
    padding: 40px;
    text-align: center;
    margin: 0;
  }

  @media (max-width: 560px) {
    .back-label { display: none; }
  }
</style>
