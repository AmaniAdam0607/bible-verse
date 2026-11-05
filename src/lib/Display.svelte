<script>
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "./api.js";
  import VerseRenderer from "./VerseRenderer.svelte";

  let { label } = $props();

  let payload = $state(null);
  let template = $state(null);
  let assets = $state(null);
  let settings = $state({
    churchName: "BibleShow",
    idleMessage: "Waiting for scripture",
    showBranding: true,
  });
  let blanked = $state(false);
  let frozen = $state(false);

  onMount(() => {
    const unlisteners = [];

    (async () => {
      const [currentVerse, currentTemplate, currentSettings, currentAssets] =
        await Promise.all([
          api.getCurrentVerse().catch(() => null),
          api.getActiveTemplate().catch(() => null),
          api.getSettings().catch(() => null),
          api.listAssets().catch(() => null),
        ]);
      if (currentVerse) payload = currentVerse;
      if (currentTemplate) template = currentTemplate;
      if (currentSettings) settings = currentSettings;
      if (currentAssets) assets = currentAssets;

      unlisteners.push(
        await listen("display:verse", (e) => {
          if (!frozen) payload = e.payload;
        }),
        await listen("display:template", (e) => {
          template = e.payload;
        }),
        await listen("display:settings", (e) => {
          settings = e.payload;
        }),
        await listen("display:blank", (e) => {
          blanked = e.payload;
        }),
        await listen("display:freeze", (e) => {
          frozen = e.payload;
        }),
        await listen("display:clear", () => {
          payload = null;
        }),
        await listen("assets-changed", (e) => {
          assets = e.payload;
        }),
      );
    })();

    return () => unlisteners.forEach((fn) => fn());
  });
</script>

<!-- The stage is always painted dark, so a display window can never flash
     white while its first template is still on the way. -->
<div class="stage" class:hidden={blanked}>
  {#if blanked}
    <!-- intentionally empty: black for cutoff -->
  {:else if payload && template}
    <VerseRenderer {payload} {template} {assets} />
  {:else if template}
    <div
      class="idle"
      style:--bg={template.background}
      style:--fg={template.foreground}
      style:--ref-color={template.referenceColor}
      style:--font-family={template.fontFamily}
    >
      {#if settings.showBranding}
        <h1>{settings.churchName}</h1>
      {:else}
        <h1>BibleShow</h1>
      {/if}
      <p>{settings.idleMessage}</p>
    </div>
  {/if}
</div>

<style>
  .stage {
    position: fixed;
    inset: 0;
    background: #05070d;
  }
  .stage.hidden { background: #000; }

  .idle {
    position: fixed;
    inset: 0;
    background: var(--bg);
    color: var(--fg);
    font-family: var(--font-family);
    display: grid;
    place-items: center;
    text-align: center;
    cursor: none;
    user-select: none;
    transition: background-color 0.2s ease, color 0.2s ease;
  }
  .idle h1 {
    font-size: 2.4vmin;
    font-weight: 500;
    letter-spacing: 0.3em;
    text-transform: uppercase;
    margin: 0 0 1.6vmin;
    color: var(--ref-color);
    opacity: 0.55;
  }
  .idle p {
    font-size: 1.7vmin;
    margin: 0;
    font-family: ui-monospace, monospace;
    opacity: 0.35;
  }
</style>
