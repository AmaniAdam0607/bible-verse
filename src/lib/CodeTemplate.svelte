<script>
  import { buildTemplateSrcdoc } from "./codeTemplate.js";

  let { template, payload, assets = null } = $props();

  let srcdoc = $state("");
  let started = false;

  // The rendered document is a pure function of (template, assets, payload):
  // every change rebuilds it, so the output can never show a stale verse.
  // `postMessage` updates were used before, but they silently failed inside the
  // sandboxed iframe, leaving the preview stuck on the first verse.
  $effect(() => {
    const doc = buildTemplateSrcdoc(template, payload, assets);
    // Coalesce bursts (rapid verse clicks, typing in the editor).
    const delay = started ? 90 : 0;
    const id = setTimeout(() => {
      srcdoc = doc;
    }, delay);
    started = true;
    return () => clearTimeout(id);
  });
</script>

<iframe {srcdoc} sandbox="allow-scripts" title="Template"></iframe>

<style>
  iframe {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
    background: transparent;
  }
</style>
