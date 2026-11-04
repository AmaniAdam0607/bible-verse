<script>
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import Controller from "$lib/Controller.svelte";
  import Display from "$lib/Display.svelte";

  const label = getCurrentWebviewWindow().label;
  const isDisplay = label.startsWith("display-");
</script>

{#if isDisplay}
  <Display {label} />
{:else}
  <Controller />
{/if}

<style>
  :global(html, body) { margin: 0; height: 100%; }
  :global(body) {
    font-family: Inter, system-ui, -apple-system, sans-serif;
    background: #f7f8fa;
    color: #0d1117;
  }
</style>
