import { invoke } from "@tauri-apps/api/core";

export const api = {
  // ── monitors & windows ──────────────────────────────────────────
  listMonitors: () => invoke("get_available_displays"),
  // Turn the display window on/off for ONE monitor; returns the fresh list.
  setMonitorDisplay: (monitorId, enabled) =>
    invoke("set_monitor_display", { monitorId, enabled }),
  closeDisplay: (label) => invoke("close_window", { label }),
  listDisplays: () => invoke("list_displays"),
  webDisplayInfo: () => invoke("web_display_info"),

  // ── scripture data ──────────────────────────────────────────────
  listTranslations: () => invoke("list_translations"),
  translationCoverage: () => invoke("translation_coverage"),
  storeInfo: () => invoke("store_info"),
  availableTranslations: (reference) => invoke("available_translations", { reference }),
  listBooks: () => invoke("list_books"),
  getChapterVerses: (book) => invoke("get_chapter_verses", { book }),

  // ── search ──────────────────────────────────────────────────────
  searchVerses: (query, ids = [], limit) =>
    invoke("search_verses", { query, translationIds: ids, limit }),
  // ── history (passages sent live, newest first) ──────────────────
  listHistory: () => invoke("list_history"),
  clearHistory: () => invoke("clear_history"),
  // Swahili short reference (`math 3:12-14`, `1yoh 1:2`) → canonical passage.
  resolveShortReference: (reference) =>
    invoke("resolve_short_reference", { reference }),
  // Cheat-sheet of every book and its short code (Ctrl+P).
  shortReferenceGuide: () => invoke("short_reference_guide"),

  // ── preview / live ──────────────────────────────────────────────
  previewVerse: (reference, ids = [], mode = null) =>
    invoke("preview_verse", { reference, translationIds: ids, mode }),

  showVerse: (reference, ids = [], mode = null) =>
    invoke("show_verse", { reference, translationIds: ids, mode }),

  getCurrentVerse: () => invoke("get_current_verse"),

  // ── transport ───────────────────────────────────────────────────
  blank: (blanked) => invoke("set_screens_blank", { blanked }),
  freeze: (frozen) => invoke("set_screens_frozen", { frozen }),
  clear: () => invoke("clear_screens"),

  // ── assets (uploaded images / videos) ───────────────────────────
  listAssets: () => invoke("list_assets"),
  saveAsset: (name, dataUrl) => invoke("save_asset", { name, dataUrl }),
  deleteAsset: (name) => invoke("delete_asset", { name }),

  // ── templates ───────────────────────────────────────────────────
  listTemplates: () => invoke("list_templates"),
  getActiveTemplate: () => invoke("get_active_template"),
  setActiveTemplate: (id) => invoke("set_active_template", { id }),
  saveTemplate: (template) => invoke("save_template", { template }),
  createTemplate: (name) => invoke("create_template", { name }),
  draftTemplate: (id) => invoke("draft_template", { id }),
  duplicateTemplate: (id) => invoke("duplicate_template", { id }),
  deleteTemplate: (id) => invoke("delete_template", { id }),

  // ── settings ────────────────────────────────────────────────────
  getSettings: () => invoke("get_settings"),
  saveSettings: (settings) => invoke("save_settings", { settings }),
  resetSettings: () => invoke("reset_settings"),
};
