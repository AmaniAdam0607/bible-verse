<script>
  import CodeTemplate from "./CodeTemplate.svelte";

  let { payload, template, assets = null } = $props();

  // A non-empty `code` field means the designer took over with code.
  const isCode = $derived(!!(template.code && template.code.trim()));

  const visibleLines = $derived(
    payload.mode === "single"
      ? payload.lines.slice(0, 1)
      : payload.mode === "compare"
        ? payload.lines.slice(0, 2)
        : payload.lines
  );

  const style = $derived(`
    --bg: ${template.background};
    --fg: ${template.foreground};
    --ref-color: ${template.referenceColor};
    --tag-color: ${template.tagColor};
    --font-family: ${template.fontFamily};
    --font-size: ${template.fontSize}vmin;
    --font-weight: ${template.fontWeight};
    --line-height: ${template.lineHeight};
    --letter-spacing: ${template.letterSpacing}em;
    --ref-scale: ${template.referenceScale};
    --tag-scale: ${template.tagScale};
    --max-width: ${template.maxWidth}vw;
    --padding: ${template.padding}vmin;
    --align: ${template.textAlign};
  `);
</script>

{#if isCode}
  <div class="code-stage">
    <CodeTemplate {template} {payload} {assets} />
  </div>
{:else}
<div class="stage" {style}>
  <article class="verse mode-{payload.mode}">
    {#if template.showReference}
      <div class="reference">
        {template.uppercaseReference
          ? payload.reference.toUpperCase()
          : payload.reference}
      </div>
    {/if}

    <div class="lines">
      {#each visibleLines as line (line.translationId)}
        <section class="line">
          {#if template.showTag && payload.mode !== "single"}
            <span class="tag">{line.abbreviation}</span>
          {/if}
          <p>{line.text}</p>
        </section>
      {/each}
    </div>
  </article>
</div>
{/if}

<style>
  .code-stage {
    position: fixed;
    inset: 0;
  }

  .stage {
    position: fixed;
    inset: 0;
    background: var(--bg);
    color: var(--fg);
    font-family: var(--font-family);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--padding);
    cursor: none;
    user-select: none;
    overflow: hidden;
    transition: background-color 0.2s ease, color 0.2s ease;
  }

  .verse {
    width: 100%;
    max-width: var(--max-width);
    display: flex;
    flex-direction: column;
    gap: calc(var(--font-size) * 0.5);
    text-align: var(--align);
  }

  .reference {
    font-size: calc(var(--font-size) * var(--ref-scale));
    font-weight: 600;
    letter-spacing: 0.16em;
    color: var(--ref-color);
    transition: color 0.2s ease;
  }

  .lines {
    display: flex;
    flex-direction: column;
    gap: calc(var(--font-size) * 0.4);
  }

  .line {
    display: flex;
    flex-direction: column;
    gap: 0.1em;
  }

  .line p {
    margin: 0;
    font-size: var(--font-size);
    font-weight: var(--font-weight);
    line-height: var(--line-height);
    letter-spacing: var(--letter-spacing);
  }

  .tag {
    font-family: ui-monospace, monospace;
    font-size: calc(var(--font-size) * var(--tag-scale));
    letter-spacing: 0.16em;
    color: var(--tag-color);
    opacity: 0.9;
    transition: color 0.2s ease;
  }

  /* compare mode: two columns */
  .mode-compare .lines {
    flex-direction: row;
    align-items: flex-start;
    gap: calc(var(--font-size) * 0.7);
    text-align: left;
  }
  .mode-compare .line { flex: 1; }
</style>
