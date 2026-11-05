<script>
  import { onMount } from "svelte";
  import { api } from "./api.js";
  import Settings from "./Settings.svelte";
  import Designer from "./Designer.svelte";

  let {
    translations = [],
    activeIds = [],
    onToggleTranslation,
    onVerseSelected,
    onReferenceSelected,
    // ── history of passages sent live ──
    history = [],
    onPickHistory,
    // ── configuration (rendered as the third space) ──
    settings = null,
    displays = [],
    monitors = [],
    onLiveChange,
    onSave,
    onReset,
    onToggleMonitor,
    onCloseDisplay,
    onApplyDefaults,
    blanked = false,
    frozen = false,
    onToggleBlank,
    onToggleFreeze,
    onClear,
    selectedMode = "parallel",
    onSetMode,
    // ── uploaded resources ──
    assets = null,
    // coverage: which books each translation can be queried for
    coverage = [],
    // settings: which translations to show in the selector (null = all)
    visibleIds = null,
    // ── design (templates) ──
    templates = [],
    activeTemplate = null,
    onSelectTemplate,
    onLivePreviewTemplate,
    onSaveTemplate,
    onCreateTemplate,
    onDuplicateTemplate,
    onDeleteTemplate,
  } = $props();

  let books = $state([]);
  let testament = $state(null); // null | "ot" | "nt"
  let selectedBook = $state(null);
  let chapterVerses = $state([]);
  let selectedChapter = $state(null);
  // One or more verse numbers (a contiguous passage).
  let selectedVerses = $state([]);
  let anchorVerse = $state(null);
  let dragging = $state(false);
  let loading = $state(false);

  // `16`, `16-18` — the span handed to the store and the display.
  const verseSpan = $derived(
    selectedVerses.length
      ? selectedVerses.length === 1
        ? `${selectedVerses[0]}`
        : `${Math.min(...selectedVerses)}-${Math.max(...selectedVerses)}`
      : null
  );

  // The exact thing being previewed, used for the availability filter and the
  // reference sent to preview/live.
  const activeReference = $derived(
    selectedBook
      ? selectedChapter
        ? `${selectedBook.name} ${selectedChapter}${verseSpan ? `:${verseSpan}` : ""}`
        : selectedBook.name
      : null
  );

  // search lives inside the book selector as a third first-level choice
  let searching = $state(false);
  let searchQuery = $state("");
  let searchResults = $state([]);
  let searchBusy = $state(false);
  let searchTimer;
  let searchInputEl = $state(null);
  // Guards against an in-flight search landing after the field was cleared.
  let searchSeq = 0;

  // Ctrl+P: a dismissable cheat-sheet of every book and its short code.
  let guideOpen = $state(false);
  let guide = $state([]);
  // Ctrl+Shift+P: every keyboard command the app listens for.
  let commandsOpen = $state(false);

  // The palette prints the platform's real modifier; handlers accept both.
  const isMac =
    typeof navigator !== "undefined" &&
    /mac/i.test(navigator.platform || navigator.userAgent);
  const MOD = isMac ? "⌘" : "Ctrl";
  const COMMANDS = [
    {
      title: "Live",
      items: [{ keys: ["Enter"], desc: "Take the preview live" }],
    },
    {
      title: "Go to",
      items: [
        { keys: [MOD, "S"], desc: "Back to the search box" },
        { keys: [MOD, "A"], desc: "Translations selector" },
        { keys: [MOD, "T"], desc: "History of what went live" },
        { keys: [MOD, "P"], desc: "Book short names" },
        { keys: [MOD, "Shift", "P"], desc: "This list of commands" },
      ],
    },
    {
      title: "Verse stepping",
      items: [
        { keys: [MOD, "F"], desc: "Next verse in the preview" },
        { keys: [MOD, "B"], desc: "Previous verse in the preview" },
      ],
    },
    {
      title: "Search",
      items: [
        { keys: ["Enter"], desc: "Jump to the typed reference" },
        { keys: [MOD, "D"], desc: "Clear the search field" },
      ],
    },
    {
      title: "Back",
      items: [
        { keys: ["Esc"], desc: "Close a dialog, or go back one step" },
        { keys: ["Backspace"], desc: "Go back one step while browsing" },
      ],
    },
  ];
  // Two-step "Clear history" so a stray click can't wipe it.
  let clearArmed = $state(false);
  let clearTimer;
  const guideOt = $derived(guide.filter((entry) => entry.testament === "ot"));
  const guideNt = $derived(guide.filter((entry) => entry.testament === "nt"));
  // Ids of translations that can serve the exact reference in view (null = not
  // narrowed to a reference yet).
  let refIds = $state(null);

  // Ask the store which translations really have this verse/chapter/range.
  $effect(() => {
    const reference = activeReference;

    if (!selectedBook || !selectedChapter) {
      refIds = null;
      return;
    }

    let cancelled = false;
    api
      .availableTranslations(reference)
      .then((ids) => {
        if (!cancelled) refIds = ids;
      })
      .catch(() => {
        if (!cancelled) refIds = null;
      });
    return () => {
      cancelled = true;
    };
  });

  // Two top-level spaces: pick translations, or pick a passage.
  let section = $state("books"); // "books" | "translations" | "config" | "design"

  const visibleBooks = $derived(
    testament ? books.filter((b) => b.testament === testament) : []
  );

  const coverageMap = $derived(
    new Map(coverage.map((c) => [c.id, new Set(c.books ?? [])]))
  );

  // Only offer translations that actually have text for what's in view.
  // (If coverage is unavailable we show everything rather than nothing.)
  const hasCoverage = $derived(coverage.length > 0);

  // Config curates what the selector offers; downloading a version doesn't have
  // to mean showing it.
  const visibleTranslations = $derived(
    visibleIds == null
      ? translations
      : translations.filter((t) => visibleIds.includes(t.id))
  );

  const listedTranslations = $derived(
    refIds
      ? visibleTranslations.filter((t) => refIds.includes(t.id))
      : selectedBook && hasCoverage
        ? visibleTranslations.filter((t) =>
            coverageMap.get(t.id)?.has(selectedBook.name)
          )
        : visibleTranslations
  );

  const listedActiveCount = $derived(
    listedTranslations.filter((t) => activeIds.includes(t.id)).length
  );

  const verseCount = $derived(
    selectedBook && selectedChapter
      ? chapterVerses[selectedChapter - 1] ?? 0
      : 0
  );

  // One space, deepening one level at a time.
  const step = $derived(
    section === "translations"
      ? "translations"
      : section === "config"
        ? "config"
        : section === "design"
          ? "design"
          : section === "history"
            ? "history"
            : searching
              ? "search"
              : !testament
                ? "testament"
                : !selectedBook
                  ? "books"
                  : !selectedChapter
                    ? "chapters"
                    : "verses"
  );

  // Changing any part of the path re-runs the fade-in.
  const flowKey = $derived(
    [step, testament, selectedBook?.name, selectedChapter].join(":")
  );

  const testamentName = $derived(
    testament === "ot"
      ? "Old Testament"
      : testament === "nt"
        ? "New Testament"
        : ""
  );

  const hint = $derived(
    step === "translations"
      ? `${listedActiveCount} of ${listedTranslations.length} selected`
      : step === "history"
        ? history.length
          ? `${history.length} recent`
          : ""
        : step === "config" || step === "design"
          ? ""
          : step === "search"
          ? searchBusy
            ? "Searching…"
            : searchResults.length
              ? `${searchResults.length} results`
              : ""
          : loading
            ? "Loading…"
            : step === "books"
              ? `${visibleBooks.length} books`
              : step === "chapters"
                ? `${selectedBook?.chapterCount ?? 0} chapters`
                : step === "verses"
                  ? `${verseCount} verses · drag or Shift-click · Ctrl+F/B step`
                  : ""
  );

  // Sizing hints for the auto-fit grid: cards grow to fill the space but never
  // overflow it, so the whole level is always visible without scrolling.
  // (Translations no longer use this — that grid scrolls instead.)
  const gridParams = $derived(
    step === "books"
      ? { n: visibleBooks.length, targetW: 132, minW: 92, maxW: 210, minH: 46, maxH: 66, gap: 6 }
      : step === "chapters"
        ? { n: selectedBook?.chapterCount ?? 0, targetW: 58, minW: 38, maxW: 76, minH: 38, maxH: 56, gap: 6 }
        : { n: verseCount, targetW: 58, minW: 38, maxW: 76, minH: 38, maxH: 56, gap: 6 }
  );

  // Action: pick a column count / cell size so `n` cards fill the box exactly.
  function autofit(node, params) {
    let p = params;

    function measure() {
      const W = node.clientWidth;
      const H = node.clientHeight;
      if (!W || !H || !p.n) {
        node.style.gridTemplateColumns = "";
        node.style.gridAutoRows = "";
        return;
      }
      const gap = p.gap ?? 6;
      node.style.gap = `${gap}px`;
      let cols = Math.max(1, Math.min(p.n, Math.floor((W + gap) / (p.targetW + gap))));
      let cw, rows, ch;
      const calc = (c) => {
        cw = (W - gap * (c - 1)) / c;
        rows = Math.ceil(p.n / c);
        ch = (H - gap * (rows - 1)) / rows;
      };
      calc(cols);
      // Not enough height: use more (narrower) columns until cells fit.
      let guard = 0;
      while (ch < p.minH && cols < p.n && cw > p.minW && guard++ < 2000) {
        cols++;
        calc(cols);
      }
      // Avoid absurdly wide cards when there are few items.
      while (cw > p.maxW && cols < p.n && guard++ < 4000) {
        cols++;
        calc(cols);
      }
      // Never overflow: computed cw/ch fit by construction; only shrink to caps.
      cw = Math.min(cw, p.maxW);
      ch = Math.min(ch, p.maxH);
      node.style.gridTemplateColumns = `repeat(${cols}, ${cw}px)`;
      node.style.gridAutoRows = `${ch}px`;
    }

    const ro = new ResizeObserver(measure);
    ro.observe(node);
    requestAnimationFrame(measure);

    return {
      update(next) {
        p = next;
        measure();
      },
      destroy() {
        ro.disconnect();
      },
    };
  }

  onMount(async () => {
    try {
      books = await api.listBooks();
    } catch (e) {
      console.error(e);
    }

    try {
      guide = await api.shortReferenceGuide();
    } catch (e) {
      console.error(e);
    }

    const onKey = (e) => {
      // Escape closes whichever cheat-sheet is open before anything else.
      if (commandsOpen && e.key === "Escape") {
        e.preventDefault();
        commandsOpen = false;
        return;
      }
      if (guideOpen && e.key === "Escape") {
        e.preventDefault();
        guideOpen = false;
        return;
      }
      // Ctrl/Cmd+Shift+P lists every keyboard command.
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        e.shiftKey &&
        e.key.toLowerCase() === "p"
      ) {
        e.preventDefault();
        commandsOpen = !commandsOpen;
        if (commandsOpen) guideOpen = false;
        return;
      }
      // Ctrl/Cmd+P toggles the book short-name cheat-sheet.
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === "p"
      ) {
        e.preventDefault();
        guideOpen = !guideOpen;
        if (guideOpen) commandsOpen = false;
        return;
      }
      // Ctrl/Cmd+S brings the search box back without losing the selection.
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === "s"
      ) {
        e.preventDefault();
        focusSearch();
        return;
      }
      // Ctrl/Cmd+A jumps to the translations selector.
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === "a"
      ) {
        e.preventDefault();
        section = "translations";
        return;
      }
      // Ctrl/Cmd+T opens the history of passages sent live.
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === "t"
      ) {
        e.preventDefault();
        section = "history";
        return;
      }
      // Ctrl/Cmd+F / Ctrl/Cmd+B step the preview one verse. Ctrl+F is usually
      // "find", so intercept it; Ctrl+B normally bolds text.
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        (e.key.toLowerCase() === "f" || e.key.toLowerCase() === "b")
      ) {
        e.preventDefault();
        stepVerse(e.key.toLowerCase() === "f" ? 1 : -1);
        return;
      }
      // Ctrl/Cmd+D clears the search field (and its findings).
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === "d" &&
        step === "search"
      ) {
        e.preventDefault();
        clearSearchField();
        return;
      }
      if (e.key !== "Escape" && e.key !== "Backspace") return;
      const tag = e.target?.tagName;
      const inField =
        tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
      // Let Escape close the search even from its input; Backspace stays typing.
      if (inField && !(e.key === "Escape" && step === "search")) return;
      if (section !== "books" || step === "testament") return;
      e.preventDefault();
      goBack();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      clearTimeout(searchTimer);
      clearTimeout(clearTimer);
    };
  });

  function countBooks(t) {
    return books.filter((b) => b.testament === t).length;
  }

  function goRoot() {
    searching = false;
    testament = null;
    selectedBook = null;
    selectedChapter = null;
    clearVerses();
    chapterVerses = [];
  }

  // One level up — friendly, predictable.
  function goBack() {
    if (step === "search") {
      searching = false;
    } else if (step === "verses") {
      selectedChapter = null;
      clearVerses();
    } else if (step === "chapters") {
      selectedBook = null;
      clearVerses();
      chapterVerses = [];
    } else if (step === "books") {
      goRoot();
    }
  }

  // ── search ──
  function openSearch() {
    testament = null;
    selectedBook = null;
    selectedChapter = null;
    clearVerses();
    chapterVerses = [];
    searching = true;
  }

  /** Ctrl/Cmd+S: reopen search over the current selection, keeping the query. */
  function focusSearch() {
    section = "books";
    searching = true;
    if (searchQuery.trim() && !searchResults.length) runSearch();
  }

  /** Ctrl/Cmd+D: empty the search box and its findings. */
  function clearSearchField() {
    clearTimeout(searchTimer);
    searchSeq += 1; // drop any search still in flight
    searchQuery = "";
    searchResults = [];
    searchBusy = false;
    searchInputEl?.focus();
  }

  function onSearchInput(event) {
    searchQuery = event.currentTarget.value;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(runSearch, 180);
  }

  async function runSearch() {
    const q = searchQuery.trim();
    if (!q) {
      searchResults = [];
      searchBusy = false;
      return;
    }
    const seq = ++searchSeq;
    searchBusy = true;
    try {
      const hits = await api.searchVerses(q, activeIds, 40);
      if (seq === searchSeq) searchResults = hits;
    } catch (e) {
      console.error(e);
      if (seq === searchSeq) searchResults = [];
    } finally {
      if (seq === searchSeq) searchBusy = false;
    }
  }

  // `<book><chapter>:<verse>[-<verse>]` — the space is optional:
  // `math 3:12-14`, `math3:12-14`, `1yoh 1:2`, `1yoh1:2`.
  const SHORT_REF = /^[1-3]?\s*[a-z]{2,6}\s*\d+\s*:\s*\d+(?:\s*[-–]\s*\d+)?$/i;

  /** Parse a canonical reference (as returned by the store) into a selection. */
  function parseCanonical(reference) {
    const match = /^(.+?)\s+(\d+)(?::(\d+)(?:\s*[-–]\s*(\d+))?)?$/.exec(
      reference.trim()
    );
    if (!match) return null;
    const book = books.find(
      (b) => b.name.toLowerCase() === match[1].trim().toLowerCase()
    );
    if (!book) return null;
    const start = match[3] ? Number(match[3]) : null;
    return {
      reference,
      book: book.name,
      testament: book.testament,
      chapter: Number(match[2]),
      verseStart: start,
      verseEnd: match[4] ? Number(match[4]) : start,
    };
  }

  /** Select a resolved passage, load its verses, and send it to the preview. */
  async function applyResolved(resolved, closeSearch = true, notify = true) {
    const book = books.find((b) => b.name === resolved.book);
    if (!book) return;

    const start = resolved.verseStart;
    const end = resolved.verseEnd ?? start;
    const span = start ? (end !== start ? `${start}-${end}` : `${start}`) : null;
    const already =
      selectedBook?.name === book.name &&
      selectedChapter === resolved.chapter &&
      verseSpan === span;

    testament = book.testament;
    selectedBook = book;
    selectedChapter = resolved.chapter;
    setVerses(start ? rangeBetween(start, end) : []);

    if (!already) {
      chapterVerses = [];
      loading = true;
      try {
        chapterVerses = await api.getChapterVerses(book.name);
      } catch (e) {
        console.error(e);
      } finally {
        loading = false;
      }
    }

    if (closeSearch) {
      searching = false;
      searchResults = [];
    }

    if (notify) onReferenceSelected?.(resolved.reference, book.testament);
  }

  /** Reopen a passage from history: update the selector, then preview it. */
  async function pickHistory(entry) {
    const resolved = parseCanonical(entry.reference);
    // Start the preview immediately, then bring the selector in step.
    onPickHistory?.(entry, resolved?.testament ?? null);
    if (resolved) await applyResolved(resolved, false, false);
  }

  function formatWhen(at) {
    if (!at) return "";
    const seconds = Math.max(0, Math.round((Date.now() - at) / 1000));
    if (seconds < 60) return "just now";
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return `${minutes}m ago`;
    const hours = Math.round(minutes / 60);
    if (hours < 24) return `${hours}h ago`;
    const days = Math.round(hours / 24);
    if (days < 7) return `${days}d ago`;
    return new Date(at).toLocaleDateString();
  }

  async function clearHistory() {
    if (!clearArmed) {
      clearArmed = true;
      clearTimeout(clearTimer);
      clearTimer = setTimeout(() => (clearArmed = false), 3000);
      return;
    }
    clearTimeout(clearTimer);
    clearArmed = false;
    try {
      await api.clearHistory();
    } catch (e) {
      console.error(e);
    }
  }

  async function pickFinding(reference) {
    const resolved = parseCanonical(reference);
    if (!resolved) {
      onReferenceSelected?.(reference, null);
      return;
    }
    await applyResolved(resolved, false);
  }

  /** Enter in the search box: jump to a Swahili short reference. */
  async function jumpToShortReference() {
    const query = searchQuery.trim();
    if (!query) return;
    clearTimeout(searchTimer);

    if (!SHORT_REF.test(query)) {
      runSearch();
      return;
    }

    let resolved = null;
    try {
      resolved = await api.resolveShortReference(query);
    } catch (e) {
      console.error(e);
    }
    if (!resolved) {
      // Not one of the short codes — let the ordinary search handle it.
      runSearch();
      return;
    }
    await applyResolved(resolved);
  }

  function autofocus(node) {
    node.focus();
  }

  function pickTestament(t) {
    testament = t;
    selectedBook = null;
    selectedChapter = null;
    clearVerses();
    chapterVerses = [];
  }

  async function pickBook(book) {
    // Re-entering the same book: just step back, no refetch.
    if (selectedBook?.name === book.name && chapterVerses.length) {
      selectedChapter = null;
      clearVerses();
      return;
    }
    selectedBook = book;
    selectedChapter = null;
    clearVerses();
    chapterVerses = [];
    loading = true;
    try {
      chapterVerses = await api.getChapterVerses(book.name);
    } catch (e) {
      console.error(e);
    } finally {
      loading = false;
    }
  }

  function pickChapter(chapter) {
    selectedChapter = chapter;
    clearVerses();
  }

  // ── verse selection (click, drag, or Shift-click for a range) ──
  function clearVerses() {
    selectedVerses = [];
    anchorVerse = null;
    dragging = false;
  }

  function setVerses(verses) {
    selectedVerses = [...new Set(verses)].sort((a, b) => a - b);
  }

  function rangeBetween(a, b) {
    const [lo, hi] = a <= b ? [a, b] : [b, a];
    const out = [];
    for (let v = lo; v <= hi; v += 1) out.push(v);
    return out;
  }

  function onVerseDown(verse, event) {
    if (event.shiftKey && anchorVerse != null) {
      setVerses(rangeBetween(anchorVerse, verse));
    } else {
      anchorVerse = verse;
      setVerses([verse]);
    }
    dragging = true;
    // Stop the browser from starting a text selection while dragging.
    event.preventDefault();
  }

  function onVerseEnter(verse) {
    if (!dragging || anchorVerse == null) return;
    setVerses(rangeBetween(anchorVerse, verse));
  }

  function endVerseDrag() {
    if (!dragging) return;
    dragging = false;
    commitVerses();
  }

  /** Send the selected passage to the preview. */
  function commitVerses() {
    if (!selectedBook || !selectedChapter || !selectedVerses.length) return;
    onVerseSelected?.(activeReference, selectedBook.testament);
  }

  /** Ctrl+F / Ctrl+B: step the preview one verse within the chapter. */
  function stepVerse(delta) {
    if (!selectedBook || !selectedChapter || !selectedVerses.length) return;
    const max = chapterVerses[selectedChapter - 1] ?? 0;
    if (!max) return;

    const start = Math.min(...selectedVerses);
    const end = Math.max(...selectedVerses);
    const target = delta > 0 ? end + delta : start + delta;
    if (target < 1 || target > max) return; // first/last verse: do nothing

    anchorVerse = target;
    setVerses([target]);
    onVerseSelected?.(
      `${selectedBook.name} ${selectedChapter}:${target}`,
      selectedBook.testament
    );
  }
</script>

<svelte:window onpointerup={endVerseDrag} />

<div class="flow">
  <!-- Space switcher: translations · book selector · config · design -->
  <div class="flow-top">
    <div class="segmented" role="tablist" aria-label="Selection mode">
      <button
        role="tab"
        aria-selected={section === "translations"}
        class:on={section === "translations"}
        onclick={() => (section = "translations")}
      >Translations</button>
      <button
        role="tab"
        aria-selected={section === "books"}
        class:on={section === "books"}
        onclick={() => (section = "books")}
      >Book selector</button>
      <button
        role="tab"
        aria-selected={section === "history"}
        class:on={section === "history"}
        onclick={() => (section = "history")}
      >History</button>
      <button
        role="tab"
        aria-selected={section === "config"}
        class:on={section === "config"}
        onclick={() => (section = "config")}
      >Config</button>
      <button
        role="tab"
        aria-selected={section === "design"}
        class:on={section === "design"}
        onclick={() => (section = "design")}
      >Design</button>
    </div>
    {#if hint}<span class="hint">{hint}</span>{/if}
  </div>

  <!-- Path trail (book selector only) -->
  {#if section === "books"}
    <div class="flow-sub">
      {#if step !== "testament"}
        <button class="back" onclick={goBack} title="Back (Esc)">
          <span aria-hidden="true">←</span>
          <span class="back-label">Back</span>
        </button>
      {/if}
      <nav class="crumbs" aria-label="Breadcrumb">
        <button
          class="crumb"
          class:current={step === "testament"}
          onclick={goRoot}
          title="Back to testaments"
        >Testaments</button>
        {#if searching}
          <span class="sep">›</span>
          <span class="crumb current">Search</span>
        {/if}
        {#if testament}
          <span class="sep">›</span>
          <button
            class="crumb"
            class:current={step === "books"}
            onclick={() => pickTestament(testament)}
            title="{testamentName} books"
          >{testamentName}</button>
        {/if}
        {#if selectedBook}
          <span class="sep">›</span>
          <button
            class="crumb"
            class:current={step === "chapters"}
            onclick={() => pickBook(selectedBook)}
            title="{selectedBook.name} chapters"
          >{selectedBook.name}</button>
        {/if}
        {#if selectedChapter}
          <span class="sep">›</span>
          <button class="crumb current" onclick={() => pickChapter(selectedChapter)}>
            {selectedChapter}
          </button>
        {/if}
      </nav>
    </div>
  {/if}

  <div
    class="stage"
    class:center={step === "testament"}
    class:bare={step === "config" || step === "design"}
  >
    {#if step === "config"}
      <Settings
        {settings}
        {displays}
        {monitors}
        {translations}
        {coverage}
        onApplyDefaults={onApplyDefaults}
        onLiveChange={onLiveChange}
        onSave={onSave}
        onReset={onReset}
        onToggleMonitor={onToggleMonitor}
        onCloseDisplay={onCloseDisplay}
        {blanked}
        {frozen}
        onToggleBlank={onToggleBlank}
        onToggleFreeze={onToggleFreeze}
        onClear={onClear}
        {selectedMode}
        onSetMode={onSetMode}
        embedded={true}
      />
    {:else if step === "design"}
      <Designer
        {templates}
        active={activeTemplate}
        {assets}
        onSelect={onSelectTemplate}
        onLivePreview={onLivePreviewTemplate}
        onSave={onSaveTemplate}
        onNew={onCreateTemplate}
        onDuplicate={onDuplicateTemplate}
        onDelete={onDeleteTemplate}
      />
    {:else}
    {#key flowKey}
      <div class="flow-in" class:fill={step !== "testament"}>
        {#if step === "translations"}
          <div class="translation-view">
            {#if activeReference}
              <p class="list-note">
                Showing {listedTranslations.length} of {visibleTranslations.length} versions that
                have <strong>{activeReference}</strong>.
              </p>
            {/if}
            <div class="translation-grid">
              {#each listedTranslations as t (t.id)}
                <button
                  class:on={activeIds.includes(t.id)}
                  onclick={() => onToggleTranslation?.(t.id)}
                  title={t.name}
                  aria-pressed={activeIds.includes(t.id)}
                >
                  <span class="tr-abbrev">{t.abbreviation}</span>
                  <span class="tr-name">{t.name}</span>
                  <span class="tr-lang">{t.language}</span>
                </button>
              {/each}
            </div>
          </div>
        {:else if step === "history"}
          <div class="history-view">
            {#if history.length}
              <div class="history-bar">
                <button
                  class="history-clear"
                  class:armed={clearArmed}
                  onclick={clearHistory}
                  title="Remove every history entry"
                >{clearArmed ? "Confirm clear?" : "Clear history"}</button>
              </div>
              <ul class="history-list">
                {#each history as entry, i (entry.reference + entry.at + i)}
                  <li>
                    <button class="history-item" onclick={() => pickHistory(entry)}>
                      <span class="h-ref">{entry.reference}</span>
                      <span class="h-meta">{entry.abbreviations.join(" · ")}</span>
                      <span class="h-when">{formatWhen(entry.at)}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="empty">
                No history yet — verses you send live appear here, newest first.
              </p>
            {/if}
          </div>
        {:else if step === "testament"}
          <div class="testaments">
            <button class="testament-card" onclick={() => pickTestament("ot")}>
              <span class="tc-name">Old Testament</span>
              <span class="tc-meta">{countBooks("ot")} books</span>
            </button>
            <button class="testament-card" onclick={() => pickTestament("nt")}>
              <span class="tc-name">New Testament</span>
              <span class="tc-meta">{countBooks("nt")} books</span>
            </button>
            <button class="testament-card search-card" onclick={openSearch}>
              <span class="tc-name">Search</span>
              <span class="tc-meta">Find a word or reference</span>
            </button>
          </div>
        {:else if step === "search"}
          <div class="search-view">
            <div class="search-box">
              <input
                type="search"
                placeholder="Short ref — math 3:12-14 · 1yoh 1:2 — or a word"
                value={searchQuery}
                bind:this={searchInputEl}
                autocapitalize="none"
                autocorrect="off"
                autocomplete="off"
                spellcheck="false"
                oninput={onSearchInput}
                onkeydown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    jumpToShortReference();
                  }
                }}
                use:autofocus
              />
              {#if searchBusy}<span class="search-busy">Searching…</span>{/if}
            </div>

            <div class="findings">
              {#if searchResults.length}
                {#each searchResults as hit (hit.translationId + hit.reference + hit.text)}
                  <button class="finding" onclick={() => pickFinding(hit.reference)}>
                    <span class="f-abbrev">{hit.abbreviation}</span>
                    <span class="f-ref">{hit.reference}</span>
                    <span class="f-snippet">{hit.text}</span>
                  </button>
                {/each}
              {:else if searchQuery.trim() && !searchBusy}
                <p class="empty">No matches for “{searchQuery.trim()}”.</p>
              {:else if !searchQuery.trim()}
                <p class="empty">
                  Type a Swahili short reference — <code>math 3:12-14</code>,
                  <code>1yoh 1:2</code>, <code>zab 23:1</code> — and press Enter,
                  or search for a word.
                </p>
              {/if}
            </div>
          </div>
        {:else if step === "books" && !visibleBooks.length}
          <p class="empty">Loading…</p>
        {:else if step === "books"}
          <div class="grid book-grid" use:autofit={gridParams}>
            {#each visibleBooks as b (b.name)}
              <button
                class:on={selectedBook?.name === b.name}
                onclick={() => pickBook(b)}
                title="{b.name} · {b.chapterCount} chapters"
              >{b.name}</button>
            {/each}
          </div>
        {:else if step === "chapters"}
          <div class="grid number-grid" use:autofit={gridParams}>
            {#each Array(selectedBook.chapterCount) as _, i (i)}
              <button
                class:on={selectedChapter === i + 1}
                onclick={() => pickChapter(i + 1)}
              >{i + 1}</button>
            {/each}
          </div>
        {:else}
          <div class="grid number-grid" use:autofit={gridParams}>
            {#each Array(verseCount) as _, i (i)}
              <button
                class:on={selectedVerses.includes(i + 1)}
                onpointerdown={(e) => onVerseDown(i + 1, e)}
                onpointerenter={() => onVerseEnter(i + 1)}
                title="Verse {i + 1}"
              >{i + 1}</button>
            {/each}
          </div>
        {/if}
      </div>
    {/key}
    {/if}
  </div>

  {#if commandsOpen}
    <div class="guide-layer">
      <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
      <div
        class="guide-backdrop"
        role="presentation"
        onclick={() => (commandsOpen = false)}
      ></div>
      <div class="guide" role="dialog" aria-modal="true" aria-label="Keyboard commands">
        <header>
          <div>
            <h2>Keyboard commands</h2>
            <p>
              Press <code>Esc</code> to dismiss · <code>{MOD}+P</code> lists book
              short names
            </p>
          </div>
          <button
            class="guide-close"
            onclick={() => (commandsOpen = false)}
            title="Close (Esc)"
            aria-label="Close"
          >×</button>
        </header>
        <div class="guide-body commands-body">
          {#each COMMANDS as group (group.title)}
            <section>
              <h3>{group.title}</h3>
              <ul class="cmd-list">
                {#each group.items as item (item.desc)}
                  <li class="cmd">
                    <span class="cmd-desc">{item.desc}</span>
                    <span class="keys">
                      {#each item.keys as key (key)}
                        <kbd>{key}</kbd>
                      {/each}
                    </span>
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
          <p class="cmd-note">
            <code>Enter</code> only takes the preview live while shortcuts are
            enabled in <strong>Config → Behavior</strong>.
          </p>
        </div>
      </div>
    </div>
  {/if}

  {#if guideOpen}
    <div class="guide-layer">
      <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
      <div
        class="guide-backdrop"
        role="presentation"
        onclick={() => (guideOpen = false)}
      ></div>
      <div class="guide" role="dialog" aria-modal="true" aria-label="Book short names">
        <header>
          <div>
            <h2>Book short names</h2>
            <p>
              Type <code>book chapter:verse</code> — e.g.
              <code>math 3:12-14</code>, <code>1yoh 1:2</code>.
            </p>
          </div>
          <button
            class="guide-close"
            onclick={() => (guideOpen = false)}
            title="Close (Esc)"
            aria-label="Close"
          >×</button>
        </header>
        <div class="guide-body">
          <section>
            <h3>Old Testament</h3>
            <ul>
              {#each guideOt as entry (entry.book)}
                <li title={entry.book}>
                  {entry.name} <span class="short">({entry.short})</span>
                </li>
              {/each}
            </ul>
          </section>
          <section>
            <h3>New Testament</h3>
            <ul>
              {#each guideNt as entry (entry.book)}
                <li title={entry.book}>
                  {entry.name} <span class="short">({entry.short})</span>
                </li>
              {/each}
            </ul>
          </section>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .flow {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: #fff;
  }

  /* ── space switcher ── */
  .flow-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px clamp(16px, 2vw, 28px);
    border-bottom: 1px solid #e5e7eb;
  }
  .segmented {
    display: inline-flex;
    padding: 3px;
    background: #f3f4f6;
    border: 1px solid #e5e7eb;
    border-radius: 999px;
  }
  .segmented button {
    padding: 6px 16px;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    color: #6b7280;
    background: transparent;
    border: none;
    border-radius: 999px;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.14s, color 0.14s;
  }
  .segmented button:hover { color: #111827; }
  .segmented button.on {
    background: #fff;
    color: #111827;
    box-shadow: 0 1px 3px rgba(17, 24, 39, 0.12);
  }
  .hint { font-size: 11px; color: #9ca3af; white-space: nowrap; }

  /* ── path trail ── */
  .flow-sub {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px clamp(16px, 2vw, 28px) 8px;
    border-bottom: 1px solid #f3f4f6;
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
  .stage {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    padding: clamp(12px, 1.8vh, 22px) clamp(16px, 2.4vw, 32px);
  }
  .stage.center { justify-content: center; }
  .stage.bare { padding: 0; }

  .flow-in {
    width: 100%;
    animation: flow-in 240ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .flow-in.fill {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  @keyframes flow-in {
    from { opacity: 0; transform: translateY(10px); }
    to { opacity: 1; transform: none; }
  }
  @media (prefers-reduced-motion: reduce) {
    .flow-in { animation: none; }
  }

  /* ── stage: testaments ── */
  .testaments {
    width: 100%;
    max-width: 900px;
    margin: 0 auto;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 14px;
  }
  .testament-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
    padding: clamp(20px, 3vh, 34px) clamp(20px, 2vw, 28px);
    font: inherit;
    text-align: left;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 12px;
    cursor: pointer;
    transition: background 0.14s, border-color 0.14s, transform 0.14s, box-shadow 0.14s;
  }
  .testament-card:hover {
    background: #eef2ff;
    border-color: #c7d2fe;
    transform: translateY(-2px);
    box-shadow: 0 8px 20px rgba(91, 140, 255, 0.16);
  }
  .tc-name { font-size: 16px; font-weight: 650; color: #111827; }
  .tc-meta {
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #9ca3af;
  }
  .search-card { border-style: dashed; }

  /* ── stage: search ── */
  .search-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .search-box {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .search-box input {
    flex: 1;
    padding: 12px 16px;
    font: inherit;
    font-size: 14px;
    color: #111827;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    outline: none;
    transition: border-color 0.12s, box-shadow 0.12s, background 0.12s;
  }
  .search-box input:focus {
    background: #fff;
    border-color: #5b8cff;
    box-shadow: 0 0 0 3px rgba(91, 140, 255, 0.15);
  }
  .search-busy { font-size: 11px; color: #9ca3af; white-space: nowrap; }

  .findings {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .finding {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 10px 14px;
    font: inherit;
    text-align: left;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    cursor: pointer;
    transition: background 0.12s, border-color 0.12s, transform 0.12s;
  }
  .finding:hover {
    background: #eef2ff;
    border-color: #c7d2fe;
    transform: translateY(-1px);
  }
  .f-abbrev {
    flex-shrink: 0;
    font-family: ui-monospace, monospace;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    padding: 2px 7px;
    border-radius: 999px;
    background: #e0e7ff;
    color: #3730a3;
  }
  .f-ref {
    flex-shrink: 0;
    font-size: 12px;
    font-weight: 650;
    color: #111827;
  }
  .f-snippet {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    color: #6b7280;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* ── stage: auto-fit card grids ── */
  .grid {
    display: grid;
    justify-content: center;
    align-content: center;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .grid button {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px;
    font: inherit;
    user-select: none;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
    cursor: pointer;
    text-align: center;
    overflow: hidden;
    transition: background 0.1s, border-color 0.1s, color 0.1s, transform 0.1s;
  }
  .grid button:hover {
    background: #eef2ff;
    border-color: #c7d2fe;
    transform: translateY(-1px);
  }
  .grid button.on {
    background: #5b8cff;
    border-color: #5b8cff;
    color: #fff;
    box-shadow: 0 2px 6px rgba(91, 140, 255, 0.35);
  }

  .book-grid button {
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.2;
    white-space: normal;
    word-break: break-word;
  }

  .number-grid button {
    font-family: ui-monospace, monospace;
    font-size: 14px;
    font-weight: 600;
  }

  /* ── translations: scrollable grid of comfortably sized cards ── */
  .translation-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .list-note {
    margin: 0;
    font-size: 12px;
    color: #6b7280;
    flex-shrink: 0;
  }
  .list-note strong { color: #111827; font-weight: 600; }

  .translation-grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    grid-auto-rows: 92px;
    gap: 8px;
    align-content: start;
    padding-right: 6px;
  }
  .translation-grid button {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    padding: 8px 10px;
    font: inherit;
    text-align: center;
    overflow: hidden;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
    cursor: pointer;
    transition: background 0.1s, border-color 0.1s, color 0.1s, transform 0.1s;
  }
  .translation-grid button:hover {
    background: #eef2ff;
    border-color: #c7d2fe;
    transform: translateY(-1px);
  }
  .translation-grid button.on {
    background: #5b8cff;
    border-color: #5b8cff;
    color: #fff;
    box-shadow: 0 2px 6px rgba(91, 140, 255, 0.35);
  }
  .tr-abbrev {
    font-family: ui-monospace, monospace;
    font-size: 17px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .tr-name {
    font-size: 11.5px;
    font-weight: 500;
    line-height: 1.2;
    opacity: 0.82;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tr-lang {
    font-size: 10px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    opacity: 0.55;
  }

  .empty {
    color: #9ca3af;
    font-size: 12px;
    padding: 24px 12px;
    margin: 0;
    text-align: center;
  }
  .empty code {
    font-size: 11px;
    padding: 1px 5px;
    border-radius: 5px;
    background: #f3f4f6;
    color: #374151;
  }

  /* ── Ctrl+P book short-name cheat-sheet ── */
  .guide-layer {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }
  .guide-backdrop {
    position: absolute;
    inset: 0;
    background: rgba(17, 24, 39, 0.38);
  }
  .guide {
    position: relative;
    width: min(780px, 100%);
    max-height: min(82vh, 760px);
    display: flex;
    flex-direction: column;
    background: #fff;
    border: 1px solid #e5e7eb;
    border-radius: 16px;
    box-shadow: 0 24px 64px rgba(17, 24, 39, 0.25);
    overflow: hidden;
    animation: guide-in 160ms ease-out;
  }
  @keyframes guide-in {
    from { opacity: 0; transform: translateY(6px) scale(0.99); }
    to { opacity: 1; transform: none; }
  }
  .guide header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 20px 14px;
    border-bottom: 1px solid #f3f4f6;
  }
  .guide h2 {
    margin: 0 0 4px;
    font-size: 14px;
    font-weight: 700;
    color: #111827;
  }
  .guide header p {
    margin: 0;
    font-size: 12px;
    color: #6b7280;
  }
  .guide header code {
    font-size: 11px;
    padding: 1px 5px;
    border-radius: 5px;
    background: #f3f4f6;
    color: #374151;
  }
  .guide-close {
    flex: none;
    width: 30px;
    height: 30px;
    display: grid;
    place-items: center;
    font-size: 20px;
    line-height: 1;
    color: #6b7280;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 8px;
    cursor: pointer;
  }
  .guide-close:hover { background: #f3f4f6; color: #111827; }
  .guide-body {
    overflow-y: auto;
    padding: 14px 20px 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .guide-body h3 {
    margin: 0 0 6px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #9ca3af;
  }
  .guide-body ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 2px 14px;
  }
  .guide-body li {
    font-size: 12px;
    line-height: 1.35;
    color: #374151;
    padding: 3px 0;
  }
  .guide-body .short {
    color: #6b7280;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  /* ── Ctrl+Shift+P command palette ── */
  .guide-body .cmd-list {
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .guide-body .cmd {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 7px 0;
    border-bottom: 1px solid #f3f4f6;
    font-size: 12px;
    color: #374151;
  }
  .guide-body .cmd:last-child { border-bottom: 0; }
  .cmd-desc { min-width: 0; }
  .keys {
    display: inline-flex;
    flex: none;
    gap: 4px;
  }
  .keys kbd {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 10px;
    line-height: 1;
    padding: 4px 6px;
    border: 1px solid #e5e7eb;
    border-bottom-width: 2px;
    border-radius: 6px;
    background: #f9fafb;
    color: #111827;
    white-space: nowrap;
  }
  .cmd-note {
    margin: 0;
    font-size: 11px;
    color: #9ca3af;
  }
  .cmd-note code {
    font-size: 10px;
    padding: 1px 5px;
    border-radius: 5px;
    background: #f3f4f6;
    color: #374151;
  }

  /* ── history of passages sent live ── */
  .history-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .history-list {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow-y: auto;
  }
  .history-bar {
    display: flex;
    justify-content: flex-end;
    padding-bottom: 8px;
  }
  .history-clear {
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    padding: 5px 10px;
    color: #6b7280;
    background: transparent;
    border: 1px solid #e5e7eb;
    border-radius: 7px;
    cursor: pointer;
    transition: background 0.12s, color 0.12s, border-color 0.12s;
  }
  .history-clear:hover { background: #f3f4f6; color: #111827; }
  .history-clear.armed {
    background: #fef2f2;
    border-color: #fecaca;
    color: #b91c1c;
  }
  .history-item {
    width: 100%;
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: baseline;
    gap: 12px;
    padding: 10px 14px;
    background: #f9fafb;
    border: 1px solid #e5e7eb;
    border-radius: 10px;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background 0.12s, border-color 0.12s;
  }
  .history-item:hover { background: #fff; border-color: #9ca3af; }
  .h-ref { font-size: 13px; font-weight: 700; color: #111827; }
  .h-meta {
    font-size: 10px;
    font-family: ui-monospace, monospace;
    letter-spacing: 0.04em;
    color: #6b7280;
  }
  .h-when { font-size: 10px; color: #9ca3af; white-space: nowrap; }

  @media (max-width: 560px) {
    .back-label { display: none; }
  }
</style>
