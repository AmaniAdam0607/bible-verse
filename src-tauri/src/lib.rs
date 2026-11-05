mod history;
mod scripture;
mod server;
mod settings;
mod templates;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use display_info::DisplayInfo;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindowBuilder};

use history::HistoryEntry;
use scripture::{
    format_reference, group_lines, parse_reference, parse_short_reference, BookInfo, DisplayMode,
    DisplayPayload, InMemoryStore, ScriptureStore, SearchHit, SqliteStore, Translation,
};
use settings::AppSettings;
use templates::{blank_user_template, builtin_templates, Template, TemplatesFile, DEFAULT_ID};

// ── Constants ────────────────────────────────────────────────────────────

const CONTROLLER_LABEL: &str = "main";
const EVT_DISPLAYS_CHANGED: &str = "controller:displays-changed";
const EVT_TEMPLATES_CHANGED: &str = "controller:templates-changed";
const EVT_SETTINGS_CHANGED: &str = "controller:settings-changed";
const EVT_VERSE: &str = "display:verse";
const EVT_TEMPLATE: &str = "display:template";
const EVT_SETTINGS: &str = "display:settings";
const EVT_HISTORY_CHANGED: &str = "controller:history-changed";
const EVT_BLANK: &str = "display:blank";
const EVT_FREEZE: &str = "display:freeze";
const EVT_CLEAR: &str = "display:clear";
const EVT_ASSETS_CHANGED: &str = "assets-changed";

// ── IPC shapes ───────────────────────────────────────────────────────────

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MonitorInfo {
    /// OS display id — stable while the monitor stays connected.
    id: String,
    name: String,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    scale_factor: f64,
    is_primary: bool,
    is_builtin: bool,
    /// A display window is already showing on this monitor.
    open: bool,
}

fn monitor_name(d: &DisplayInfo) -> String {
    let friendly = d.friendly_name.trim();
    if !friendly.is_empty() {
        return friendly.to_string();
    }
    let name = d.name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    format!("Display {}", d.id)
}

fn monitor_info(d: &DisplayInfo, open: bool) -> MonitorInfo {
    MonitorInfo {
        id: d.id.to_string(),
        name: monitor_name(d),
        width: d.width,
        height: d.height,
        x: d.x,
        y: d.y,
        scale_factor: d.scale_factor as f64,
        is_primary: d.is_primary,
        is_builtin: d.is_builtin,
        open,
    }
}

/// One display window per monitor, named after the monitor it shows on.
fn display_label(monitor_id: &str) -> String {
    format!("display-{monitor_id}")
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DisplayInfoOut {
    label: String,
    mode: DisplayMode,
    /// Which monitor this window was opened on (None if unknown).
    monitor: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TemplatesBundle {
    templates: Vec<Template>,
    active: Template,
}

// ── State ────────────────────────────────────────────────────────────────

struct DisplayRecord {
    monitor_id: String,
    monitor_name: String,
    mode: DisplayMode,
}

struct AppState {
    current: Option<DisplayPayload>,
    displays: HashMap<String, DisplayRecord>,
    blanked: bool,
    frozen: bool,

    templates: Vec<Template>,
    active_template_id: String,

    settings: AppSettings,

    history: Vec<HistoryEntry>,

    config_dir: PathBuf,
}

impl AppState {
    fn new(config_dir: PathBuf) -> Self {
        let tfile = load_templates_file(&config_dir);

        let mut templates = builtin_templates();
        templates.extend(tfile.user_templates);
        for template in templates.iter_mut() {
            template.migrate_code();
        }

        let active_template_id = tfile
            .active_id
            .filter(|id| templates.iter().any(|t| &t.id == id))
            .unwrap_or_else(|| DEFAULT_ID.to_string());

        let settings = load_settings_file(&config_dir);
        let history = history::load(&config_dir);

        AppState {
            current: None,
            displays: HashMap::new(),
            blanked: false,
            frozen: false,
            templates,
            active_template_id,
            settings,
            history,
            config_dir,
        }
    }

    fn snapshot_displays(&self) -> Vec<DisplayInfoOut> {
        let mut list: Vec<DisplayInfoOut> = self
            .displays
            .iter()
            .map(|(label, rec)| DisplayInfoOut {
                label: label.clone(),
                mode: rec.mode,
                monitor: (!rec.monitor_name.is_empty()).then(|| rec.monitor_name.clone()),
            })
            .collect();
        list.sort_by(|a, b| a.label.cmp(&b.label));
        list
    }

    pub(crate) fn active_template(&self) -> Template {
        self.templates
            .iter()
            .find(|t| t.id == self.active_template_id)
            .cloned()
            .or_else(|| self.templates.first().cloned())
            .unwrap_or_else(|| builtin_templates().remove(0))
    }

    /// One JSON-ready view of everything the LAN display needs.
    pub(crate) fn web_snapshot(&self) -> crate::server::WebSnapshot {
        crate::server::WebSnapshot {
            verse: self.current.clone(),
            template: self.active_template(),
            settings: self.settings.clone(),
            blanked: self.blanked,
            frozen: self.frozen,
        }
    }

    /// Absolute path for a named uploaded asset, if the name is safe.
    pub(crate) fn asset_path(&self, name: &str) -> Option<PathBuf> {
        sanitize_asset_name(name)
            .ok()
            .map(|clean| assets_dir(&self.config_dir).join(clean))
    }
}

// ── Persistence: templates ──────────────────────────────────────────────

fn templates_path(config_dir: &PathBuf) -> PathBuf {
    config_dir.join("templates.json")
}

fn load_templates_file(config_dir: &PathBuf) -> TemplatesFile {
    fs::read_to_string(templates_path(config_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<TemplatesFile>(&raw).ok())
        .unwrap_or_default()
}

fn save_templates_file(state: &AppState) -> Result<(), String> {
    fs::create_dir_all(&state.config_dir).map_err(|e| e.to_string())?;

    let file = TemplatesFile {
        user_templates: state
            .templates
            .iter()
            .filter(|t| !t.builtin)
            .cloned()
            .collect(),
        active_id: Some(state.active_template_id.clone()),
    };

    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(templates_path(&state.config_dir), json).map_err(|e| e.to_string())
}

// ── Persistence: settings ───────────────────────────────────────────────

fn settings_path(config_dir: &PathBuf) -> PathBuf {
    config_dir.join("settings.json")
}

fn load_settings_file(config_dir: &PathBuf) -> AppSettings {
    fs::read_to_string(settings_path(config_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
        .unwrap_or_default()
}

fn save_settings_file(state: &AppState) -> Result<(), String> {
    fs::create_dir_all(&state.config_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&state.settings).map_err(|e| e.to_string())?;
    fs::write(settings_path(&state.config_dir), json).map_err(|e| e.to_string())
}

/// Remember a passage the moment it is sent to the displays.
fn record_history(app: &AppHandle, state: &State<'_, Mutex<AppState>>, payload: &DisplayPayload) {
    let entry = HistoryEntry {
        reference: payload.reference.clone(),
        translation_ids: payload
            .lines
            .iter()
            .map(|line| line.translation_id.clone())
            .collect(),
        abbreviations: payload
            .lines
            .iter()
            .map(|line| line.abbreviation.clone())
            .collect(),
        mode: payload.mode,
        at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    };

    // Newest first; an identical passage moves back to the top instead of
    // repeating, and the list is capped.
    let list = {
        let Ok(mut guard) = state.lock() else {
            return;
        };
        guard.history.retain(|existing| {
            !(existing.reference == entry.reference
                && existing.translation_ids == entry.translation_ids
                && existing.mode == entry.mode)
        });
        guard.history.insert(0, entry);
        guard.history.truncate(100);
        let _ = history::save(&guard.config_dir, &guard.history);
        guard.history.clone()
    };

    let _ = app.emit_to(CONTROLLER_LABEL, EVT_HISTORY_CHANGED, list);
}

/// Drops settings that point at translations the store no longer has.
/// Returns `true` when something was changed (so it can be persisted).
fn sanitize_settings(settings: &mut AppSettings, store: &dyn ScriptureStore) -> bool {
    use std::collections::HashSet;

    let known: HashSet<String> = store.translations().into_iter().map(|t| t.id).collect();
    let mut changed = false;

    for slot in [
        &mut settings.default_ot_translation_id,
        &mut settings.default_nt_translation_id,
    ] {
        if let Some(id) = slot.as_ref() {
            if !known.contains(id) {
                *slot = None;
                changed = true;
            }
        }
    }

    if let Some(list) = settings.visible_translation_ids.clone() {
        let kept: Vec<String> = list
            .iter()
            .filter(|id| known.contains(*id))
            .cloned()
            .collect();
        if kept.is_empty() {
            // Nothing it listed survives — show everything rather than none.
            settings.visible_translation_ids = None;
            changed = true;
        } else if kept.len() != list.len() {
            settings.visible_translation_ids = Some(kept);
            changed = true;
        }
    }

    changed
}
// ── Broadcast helpers ────────────────────────────────────────────────────

fn broadcast_displays(app: &AppHandle, state: &State<'_, Mutex<AppState>>) {
    if let Ok(guard) = state.lock() {
        let list = guard.snapshot_displays();
        let _ = app.emit_to(CONTROLLER_LABEL, EVT_DISPLAYS_CHANGED, list);
    }
}

fn broadcast_templates(app: &AppHandle, state: &State<'_, Mutex<AppState>>) {
    if let Ok(guard) = state.lock() {
        let bundle = TemplatesBundle {
            templates: guard.templates.clone(),
            active: guard.active_template(),
        };
        let _ = app.emit_to(CONTROLLER_LABEL, EVT_TEMPLATES_CHANGED, bundle);
    }
}

fn broadcast_settings(app: &AppHandle, state: &State<'_, Mutex<AppState>>) {
    if let Ok(guard) = state.lock() {
        let settings = guard.settings.clone();
        let _ = app.emit_to(CONTROLLER_LABEL, EVT_SETTINGS_CHANGED, settings);
    }
}

fn emit_template_to_displays(app: &AppHandle, state: &State<'_, Mutex<AppState>>) {
    if let Ok(guard) = state.lock() {
        let template = guard.active_template();
        let labels: Vec<String> = guard.displays.keys().cloned().collect();
        drop(guard);
        for label in &labels {
            let _ = app.emit_to(label.as_str(), EVT_TEMPLATE, &template);
        }
    }
}

fn emit_settings_to_displays(app: &AppHandle, state: &State<'_, Mutex<AppState>>) {
    if let Ok(guard) = state.lock() {
        let settings = guard.settings.clone();
        let labels: Vec<String> = guard.displays.keys().cloned().collect();
        drop(guard);
        for label in &labels {
            let _ = app.emit_to(label.as_str(), EVT_SETTINGS, &settings);
        }
    }
}

// ── Monitor enumeration ──────────────────────────────────────────────────

fn monitor_list(state: &State<'_, Mutex<AppState>>) -> Result<Vec<MonitorInfo>, String> {
    let open: Vec<String> = match state.lock() {
        Ok(guard) => guard
            .displays
            .values()
            .map(|rec| rec.monitor_id.clone())
            .collect(),
        Err(_) => Vec::new(),
    };
    let displays = DisplayInfo::all().map_err(|e| format!("display enumeration failed: {e}"))?;
    Ok(displays
        .iter()
        .map(|d| {
            let id = d.id.to_string();
            monitor_info(d, open.iter().any(|open_id| *open_id == id))
        })
        .collect())
}

#[tauri::command]
fn get_available_displays(state: State<'_, Mutex<AppState>>) -> Result<Vec<MonitorInfo>, String> {
    monitor_list(&state)
}

// ── Display window management ────────────────────────────────────────────

/// Open or close the display window on one monitor.
///
/// Nothing is shown until the operator explicitly enables a screen, and every
/// monitor — including the built-in one — is switched off by default.
/// Returns the fresh monitor list so the UI can re-render immediately.
#[tauri::command]
fn set_monitor_display(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    web: State<'_, WebDisplay>,
    monitor_id: String,
    enabled: bool,
) -> Result<Vec<MonitorInfo>, String> {
    let label = display_label(&monitor_id);

    if !enabled {
        // Drop the record first so the returned snapshot never says "open"
        // for a window that is already on its way out.
        if let Ok(mut guard) = state.lock() {
            guard.displays.remove(&label);
        }
        if let Some(window) = app.get_webview_window(&label) {
            window.close().map_err(|e| e.to_string())?;
        }
        broadcast_displays(&app, &state);
        return monitor_list(&state);
    }

    if app.get_webview_window(&label).is_some() {
        return monitor_list(&state);
    }

    let displays = DisplayInfo::all().map_err(|e| format!("display enumeration failed: {e}"))?;
    let target = displays
        .iter()
        .find(|d| d.id.to_string() == monitor_id)
        .cloned()
        .ok_or_else(|| format!("monitor {monitor_id} is no longer connected"))?;

    let (default_mode, always_on_top) = {
        let guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        (guard.settings.default_mode, guard.settings.always_on_top)
    };

    // The LAN display page is a self-contained document served by the app, so
    // the window does not depend on the SvelteKit bundle loading correctly in
    // a packaged build — and it renders exactly like a browser display.
    let url = if web.error.is_none() {
        let raw = format!("http://127.0.0.1:{}/", web.port);
        tauri::WebviewUrl::External(
            raw.parse::<tauri::Url>()
                .map_err(|e| format!("bad display url: {e}"))?,
        )
    } else {
        // No server: fall back to the bundled frontend.
        tauri::WebviewUrl::App("index.html".into())
    };

    let window = WebviewWindowBuilder::new(&app, &label, url)
        .title(format!("anotes — {}", monitor_name(&target)))
        .decorations(false)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .always_on_top(always_on_top)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;

    // `display-info` reports physical pixels while Tauri's builder sizes are
    // logical; placing in physical space lands on the right monitor even when
    // Windows uses per-monitor scaling.
    let _ = window.set_position(tauri::PhysicalPosition::new(target.x, target.y));
    let _ = window.set_size(tauri::PhysicalSize::new(target.width, target.height));
    let _ = window.show();
    let _ = window.set_fullscreen(true);

    {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        guard.displays.insert(
            label.clone(),
            DisplayRecord {
                monitor_id: monitor_id.clone(),
                monitor_name: monitor_name(&target),
                mode: default_mode,
            },
        );
    }

    broadcast_displays(&app, &state);
    emit_template_to_displays(&app, &state);
    emit_settings_to_displays(&app, &state);

    let app_for_event = app.clone();
    let label_for_event = label.clone();
    window.on_window_event(move |event| {
        if !matches!(event, tauri::WindowEvent::Destroyed) {
            return;
        }
        let managed = app_for_event.state::<Mutex<AppState>>();
        let list = match managed.lock() {
            Ok(mut guard) => {
                guard.displays.remove(&label_for_event);
                Some(guard.snapshot_displays())
            }
            Err(_) => None,
        };
        if let Some(list) = list {
            let _ = app_for_event.emit_to(CONTROLLER_LABEL, EVT_DISPLAYS_CHANGED, list);
        }
    });

    monitor_list(&state)
}

#[tauri::command]
fn close_window(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    label: String,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window(&label) else {
        return Err(format!("display `{label}` not found"));
    };
    // Forget it before closing so the controller's refresh never reports a
    // window that is already on its way out.
    if let Ok(mut guard) = state.lock() {
        guard.displays.remove(&label);
    }
    window.close().map_err(|e| e.to_string())?;
    broadcast_displays(&app, &state);
    Ok(())
}

#[tauri::command]
fn list_displays(state: State<'_, Mutex<AppState>>) -> Result<Vec<DisplayInfoOut>, String> {
    let guard = state
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?;
    Ok(guard.snapshot_displays())
}

/// LAN display server status, shown in Config.
struct WebDisplay {
    port: u16,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebDisplayInfo {
    url: Option<String>,
    port: u16,
    error: Option<String>,
}

#[tauri::command]
fn web_display_info(web: State<'_, WebDisplay>) -> WebDisplayInfo {
    let url = if web.error.is_none() {
        let ip = local_ip_address::local_ip()
            .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
        Some(format!("http://{ip}:{}", web.port))
    } else {
        None
    };
    WebDisplayInfo {
        url,
        port: web.port,
        error: web.error.clone(),
    }
}

// ── Scripture commands ───────────────────────────────────────────────────

#[tauri::command]
fn list_translations(store: State<'_, Arc<dyn ScriptureStore>>) -> Vec<Translation> {
    store.translations()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslationCoverage {
    id: String,
    books: Vec<String>,
}

/// Which books each translation can actually be queried for.
#[tauri::command]
fn translation_coverage(store: State<'_, Arc<dyn ScriptureStore>>) -> Vec<TranslationCoverage> {
    store
        .books_by_translation()
        .into_iter()
        .map(|(id, books)| TranslationCoverage { id, books })
        .collect()
}

/// Which translations can serve one exact reference (falls back to all).
#[tauri::command]
fn available_translations(
    store: State<'_, Arc<dyn ScriptureStore>>,
    reference: String,
) -> Vec<String> {
    match parse_reference(&reference) {
        Some(parsed) => store.translations_for_reference(&parsed),
        None => store.translations().into_iter().map(|t| t.id).collect(),
    }
}

/// Where verse text is coming from — surfaced in the UI so a seed fallback
/// (imported database missing) can't be mistaken for missing scripture.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StoreInfo {
    provider: String,
    translations: usize,
    verses: usize,
    database: String,
}

#[tauri::command]
fn store_info(
    state: State<'_, Mutex<AppState>>,
    store: State<'_, Arc<dyn ScriptureStore>>,
) -> Result<StoreInfo, String> {
    let guard = state
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?;
    Ok(StoreInfo {
        provider: store.provider().to_string(),
        translations: store.translations().len(),
        verses: store.verse_count(),
        database: guard
            .config_dir
            .join("bibles.sqlite")
            .to_string_lossy()
            .to_string(),
    })
}

#[tauri::command]
fn search_verses(
    store: State<'_, Arc<dyn ScriptureStore>>,
    query: String,
    translation_ids: Vec<String>,
    limit: Option<usize>,
) -> Vec<SearchHit> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    store.search(&query, &translation_ids, limit.unwrap_or(40).min(200))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedReference {
    reference: String,
    book: String,
    testament: String,
    chapter: u32,
    verse_start: Option<u32>,
    verse_end: Option<u32>,
}

/// Resolve a Swahili short reference (`math 3:12-14`, `1yoh 1:2`) to its
/// canonical passage, so the search box can jump straight to that selection.
#[tauri::command]
fn resolve_short_reference(reference: String) -> Option<ResolvedReference> {
    let parsed = parse_short_reference(&reference)?;
    let testament = scripture::list_books()
        .into_iter()
        .find(|b| b.name == parsed.book)
        .map(|b| b.testament)
        .unwrap_or_else(|| "ot".into());
    Some(ResolvedReference {
        reference: format_reference(&parsed),
        book: parsed.book,
        testament,
        chapter: parsed.chapter,
        verse_start: parsed.verse_start,
        verse_end: parsed.verse_end,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShortReferenceBook {
    book: String,
    name: String,
    short: String,
    testament: String,
}

/// Canon-order short-name cheat-sheet shown by the Ctrl+P overlay.
#[tauri::command]
fn short_reference_guide() -> Vec<ShortReferenceBook> {
    scripture::short_reference_guide()
        .into_iter()
        .map(|(book, name, short, testament)| ShortReferenceBook {
            book,
            name,
            short,
            testament,
        })
        .collect()
}

fn build_payload(
    store: &dyn ScriptureStore,
    reference: &str,
    translation_ids: &[String],
    mode: DisplayMode,
) -> Result<DisplayPayload, String> {
    let parsed = parse_reference(reference)
        .ok_or_else(|| format!("`{reference}` is not a valid scripture reference"))?;

    let all = store.translations();
    let order: Vec<String> = if translation_ids.is_empty() {
        all.iter().map(|t| t.id.clone()).collect()
    } else {
        translation_ids.to_vec()
    };

    let found = store.lookup(&parsed, &order);
    if found.is_empty() {
        return Err(format!(
            "no text for `{}` in the selected translations",
            format_reference(&parsed)
        ));
    }

    Ok(DisplayPayload {
        reference: format_reference(&parsed),
        mode,
        lines: group_lines(&found, &order, &all),
    })
}

#[tauri::command]
fn preview_verse(
    store: State<'_, Arc<dyn ScriptureStore>>,
    reference: String,
    translation_ids: Vec<String>,
    mode: Option<DisplayMode>,
) -> Result<DisplayPayload, String> {
    build_payload(
        store.inner().as_ref(),
        &reference,
        &translation_ids,
        mode.unwrap_or(DisplayMode::Parallel),
    )
}

#[tauri::command]
fn show_verse(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    store: State<'_, Arc<dyn ScriptureStore>>,
    reference: String,
    translation_ids: Vec<String>,
    mode: Option<DisplayMode>,
) -> Result<DisplayPayload, String> {
    let chosen = mode.unwrap_or(DisplayMode::Parallel);
    let payload = build_payload(store.inner().as_ref(), &reference, &translation_ids, chosen)?;

    let targets: Vec<(String, DisplayMode)> = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        guard.blanked = false;

        let mut targets = Vec::new();
        for (label, rec) in guard.displays.iter_mut() {
            if mode.is_some() {
                rec.mode = chosen;
            }
            targets.push((label.clone(), rec.mode));
        }
        guard.current = Some(payload.clone());
        targets
    };

    record_history(&app, &state, &payload);

    for (label, m) in &targets {
        let mut per_display = payload.clone();
        per_display.mode = *m;
        let _ = app.emit_to(label.as_str(), EVT_VERSE, per_display);
    }

    broadcast_displays(&app, &state);
    println!("[show_verse] `{reference}` → {} display(s)", targets.len());
    Ok(payload)
}

#[tauri::command]
fn list_history(state: State<'_, Mutex<AppState>>) -> Vec<HistoryEntry> {
    state
        .lock()
        .map(|guard| guard.history.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn clear_history(app: AppHandle, state: State<'_, Mutex<AppState>>) -> Vec<HistoryEntry> {
    let list = {
        let Ok(mut guard) = state.lock() else {
            return Vec::new();
        };
        guard.history.clear();
        let _ = history::save(&guard.config_dir, &guard.history);
        guard.history.clone()
    };
    let _ = app.emit_to(CONTROLLER_LABEL, EVT_HISTORY_CHANGED, list.clone());
    list
}

#[tauri::command]
fn get_current_verse(state: State<'_, Mutex<AppState>>) -> Result<Option<DisplayPayload>, String> {
    let guard = state
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?;
    Ok(guard.current.clone())
}

#[tauri::command]
fn set_screens_blank(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    blanked: bool,
) -> Result<bool, String> {
    let labels: Vec<String> = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        guard.blanked = blanked;
        guard.displays.keys().cloned().collect()
    };
    for label in &labels {
        let _ = app.emit_to(label.as_str(), EVT_BLANK, blanked);
    }
    Ok(blanked)
}

#[tauri::command]
fn set_screens_frozen(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    frozen: bool,
) -> Result<bool, String> {
    let (labels, current) = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        guard.frozen = frozen;
        (
            guard.displays.keys().cloned().collect::<Vec<_>>(),
            guard.current.clone(),
        )
    };
    for label in &labels {
        let _ = app.emit_to(label.as_str(), EVT_FREEZE, frozen);
    }
    if !frozen {
        if let Some(p) = current {
            for label in &labels {
                let _ = app.emit_to(label.as_str(), EVT_VERSE, p.clone());
            }
        }
    }
    Ok(frozen)
}

#[tauri::command]
fn clear_screens(app: AppHandle, state: State<'_, Mutex<AppState>>) -> Result<(), String> {
    let labels: Vec<String> = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        guard.current = None;
        guard.displays.keys().cloned().collect()
    };
    for label in &labels {
        let _ = app.emit_to(label.as_str(), EVT_CLEAR, ());
    }
    Ok(())
}

#[tauri::command]
fn list_books() -> Vec<BookInfo> {
    scripture::list_books()
}

#[tauri::command]
fn get_chapter_verses(book: String) -> Result<Vec<u32>, String> {
    scripture::chapter_verse_counts(&book).ok_or_else(|| format!("unknown book `{book}`"))
}

// ── Template commands ────────────────────────────────────────────────────

#[tauri::command]
fn list_templates(state: State<'_, Mutex<AppState>>) -> Result<TemplatesBundle, String> {
    let guard = state
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?;
    Ok(TemplatesBundle {
        templates: guard.templates.clone(),
        active: guard.active_template(),
    })
}

#[tauri::command]
fn get_active_template(state: State<'_, Mutex<AppState>>) -> Result<Template, String> {
    let guard = state
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?;
    Ok(guard.active_template())
}

#[tauri::command]
fn set_active_template(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: String,
) -> Result<Template, String> {
    let active = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        if !guard.templates.iter().any(|t| t.id == id) {
            return Err(format!("template `{id}` not found"));
        }
        guard.active_template_id = id;
        save_templates_file(&guard)?;
        guard.active_template()
    };
    emit_template_to_displays(&app, &state);
    broadcast_templates(&app, &state);
    Ok(active)
}

#[tauri::command]
fn save_template(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    template: Template,
) -> Result<Template, String> {
    let (saved, is_active) = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;

        let existing_idx = guard.templates.iter().position(|t| t.id == template.id);

        let saved = match existing_idx {
            Some(idx) => {
                if guard.templates[idx].builtin {
                    return Err("built-in templates are read-only — duplicate to edit".into());
                }
                guard.templates[idx] = Template {
                    builtin: false,
                    ..template.clone()
                };
                guard.templates[idx].clone()
            }
            None => {
                let mut t = template.clone();
                t.builtin = false;
                guard.templates.push(t.clone());
                t
            }
        };

        save_templates_file(&guard)?;
        let is_active = guard.active_template_id == saved.id;
        (saved, is_active)
    };

    if is_active {
        emit_template_to_displays(&app, &state);
    }
    broadcast_templates(&app, &state);
    Ok(saved)
}

#[tauri::command]
fn create_template(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    name: Option<String>,
) -> Result<Template, String> {
    let created = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;

        // Unique id + friendly name.
        let base_id = "template";
        let mut id = format!("{base_id}-1");
        let mut counter = 2;
        while guard.templates.iter().any(|t| t.id == id) {
            id = format!("{base_id}-{counter}");
            counter += 1;
        }

        let base_name = name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Untitled template".into());
        let mut new_name = base_name.clone();
        let mut name_counter = 2;
        while guard.templates.iter().any(|t| t.name == new_name) {
            new_name = format!("{base_name} {name_counter}");
            name_counter += 1;
        }

        let template = blank_user_template(&id, &new_name);
        guard.templates.push(template.clone());
        save_templates_file(&guard)?;
        template
    };

    broadcast_templates(&app, &state);
    Ok(created)
}

#[tauri::command]
fn draft_template(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: String,
) -> Result<Template, String> {
    let draft = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;

        let source = guard
            .templates
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or_else(|| format!("template `{id}` not found"))?;

        let base_id = format!("{}-draft", source.id);
        let mut new_id = base_id.clone();
        let mut id_counter = 2;
        while guard.templates.iter().any(|t| t.id == new_id) {
            new_id = format!("{base_id}-{id_counter}");
            id_counter += 1;
        }

        let base_name = format!("{} (draft)", source.name);
        let mut new_name = base_name.clone();
        let mut name_counter = 2;
        while guard.templates.iter().any(|t| t.name == new_name) {
            new_name = format!("{base_name} {name_counter}");
            name_counter += 1;
        }

        let mut draft = source.clone();
        draft.id = new_id;
        draft.name = new_name;
        draft.builtin = false;

        guard.templates.push(draft.clone());
        save_templates_file(&guard)?;
        draft
    };

    broadcast_templates(&app, &state);
    Ok(draft)
}

#[tauri::command]
fn duplicate_template(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: String,
) -> Result<Template, String> {
    let copy = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;

        let source = guard
            .templates
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or_else(|| format!("template `{id}` not found"))?;

        let base_id = format!("{}-copy", source.id);
        let mut new_id = base_id.clone();
        let mut counter = 2;
        while guard.templates.iter().any(|t| t.id == new_id) {
            new_id = format!("{base_id}-{counter}");
            counter += 1;
        }

        let mut new_name = format!("{} (copy)", source.name);
        let mut name_counter = 2;
        while guard.templates.iter().any(|t| t.name == new_name) {
            new_name = format!("{} (copy {})", source.name, name_counter);
            name_counter += 1;
        }

        let mut draft = source.clone();
        draft.id = new_id;
        draft.name = new_name;
        draft.builtin = false;

        // A legacy style-only template has no code yet — give the copy the
        // documented starter so it opens with something to edit.
        if draft
            .code
            .as_deref()
            .map(|c| c.trim().is_empty())
            .unwrap_or(true)
        {
            let seeded = blank_user_template(&draft.id, &draft.name);
            draft.code = seeded.code;
        }

        guard.templates.push(draft.clone());
        save_templates_file(&guard)?;
        draft
    };

    broadcast_templates(&app, &state);
    Ok(copy)
}

#[tauri::command]
fn delete_template(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: String,
) -> Result<TemplatesBundle, String> {
    let (bundle, was_active) = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;

        let entry = guard
            .templates
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or_else(|| format!("template `{id}` not found"))?;

        if entry.builtin {
            return Err("built-in templates cannot be deleted".into());
        }

        let was_active = guard.active_template_id == id;
        guard.templates.retain(|t| t.id != id);

        if was_active {
            guard.active_template_id = guard
                .templates
                .first()
                .map(|t| t.id.clone())
                .unwrap_or_else(|| DEFAULT_ID.into());
        }

        save_templates_file(&guard)?;

        let bundle = TemplatesBundle {
            templates: guard.templates.clone(),
            active: guard.active_template(),
        };
        (bundle, was_active)
    };

    if was_active {
        emit_template_to_displays(&app, &state);
    }
    broadcast_templates(&app, &state);
    Ok(bundle)
}

// ── Asset commands ───────────────────────────────────────────────────────
//
// Uploaded images/videos live in `<config>/assets`. Templates refer to them by
// name — `{{asset:logo.png}}` — and the frontend resolves each one to an
// `asset://` URL the webview is allowed to load.

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AssetInfo {
    name: String,
    path: String,
    kind: String,
    size: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetsBundle {
    dir: String,
    items: Vec<AssetInfo>,
}

fn assets_dir(config_dir: &PathBuf) -> PathBuf {
    config_dir.join("assets")
}

fn asset_kind(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" | "ico" => "image",
        "mp4" | "webm" | "mov" | "m4v" | "ogv" | "ogg" => "video",
        _ => "file",
    }
}

/// Keep only a safe basename — no slashes, no traversal.
fn sanitize_asset_name(raw: &str) -> Result<String, String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned: String = base
        .chars()
        .map(|c| if c == ' ' { '-' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let trimmed = cleaned.trim_matches('-').trim_matches('.').to_string();
    if trimmed.is_empty() {
        return Err("invalid file name".into());
    }
    Ok(trimmed)
}

fn read_assets(config_dir: &PathBuf) -> Vec<AssetInfo> {
    let dir = assets_dir(config_dir);
    let mut items = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            items.push(AssetInfo {
                kind: asset_kind(name).into(),
                name: name.to_string(),
                path: path.to_string_lossy().to_string(),
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            });
        }
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

fn assets_bundle(state: &AppState) -> AssetsBundle {
    AssetsBundle {
        dir: assets_dir(&state.config_dir).to_string_lossy().to_string(),
        items: read_assets(&state.config_dir),
    }
}

#[tauri::command]
fn list_assets(state: State<'_, Mutex<AppState>>) -> Result<AssetsBundle, String> {
    let guard = state
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?;
    Ok(assets_bundle(&guard))
}

#[tauri::command]
fn save_asset(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    name: String,
    data_url: String,
) -> Result<AssetsBundle, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let payload = data_url
        .split_once(',')
        .map(|(_, data)| data)
        .ok_or_else(|| "malformed upload".to_string())?;
    let bytes = STANDARD
        .decode(payload)
        .map_err(|e| format!("could not decode upload: {e}"))?;

    let bundle = {
        let guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        let dir = assets_dir(&guard.config_dir);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

        let clean = sanitize_asset_name(&name)?;
        let (stem, ext) = match clean.rsplit_once('.') {
            Some((s, e)) => (s.to_string(), format!(".{e}")),
            None => (clean.clone(), String::new()),
        };
        let mut target = clean.clone();
        let mut counter = 2;
        while dir.join(&target).exists() {
            target = format!("{stem}-{counter}{ext}");
            counter += 1;
        }

        fs::write(dir.join(&target), bytes).map_err(|e| e.to_string())?;
        assets_bundle(&guard)
    };

    let _ = app.emit(EVT_ASSETS_CHANGED, &bundle);
    Ok(bundle)
}

#[tauri::command]
fn delete_asset(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    name: String,
) -> Result<AssetsBundle, String> {
    let bundle = {
        let guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        let path = assets_dir(&guard.config_dir).join(sanitize_asset_name(&name)?);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        assets_bundle(&guard)
    };

    let _ = app.emit(EVT_ASSETS_CHANGED, &bundle);
    Ok(bundle)
}

// ── Settings commands ────────────────────────────────────────────────────

#[tauri::command]
fn get_settings(state: State<'_, Mutex<AppState>>) -> Result<AppSettings, String> {
    let guard = state
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?;
    Ok(guard.settings.clone())
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let (saved, always_on_top_changed, always_on_top) = {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        let changed = guard.settings.always_on_top != settings.always_on_top;
        guard.settings = settings.clone();
        save_settings_file(&guard)?;
        (settings.clone(), changed, settings.always_on_top)
    };

    // Apply always-on-top change to every open display window immediately.
    if always_on_top_changed {
        let labels: Vec<String> = {
            let guard = state
                .lock()
                .map_err(|_| "state lock poisoned".to_string())?;
            guard.displays.keys().cloned().collect()
        };
        for label in &labels {
            if let Some(win) = app.get_webview_window(label) {
                let _ = win.set_always_on_top(always_on_top);
            }
        }
    }

    emit_settings_to_displays(&app, &state);
    broadcast_settings(&app, &state);
    Ok(saved)
}

#[tauri::command]
fn reset_settings(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<AppSettings, String> {
    let defaults = AppSettings::default();

    {
        let mut guard = state
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        guard.settings = defaults.clone();
        save_settings_file(&guard)?;
    }

    emit_settings_to_displays(&app, &state);
    broadcast_settings(&app, &state);
    Ok(defaults)
}

// ── Entry point ──────────────────────────────────────────────────────────

/// Copy the database that ships with the installer into the config dir.
/// Returns true only when it actually copied — an existing DB is never replaced.
fn copy_database(source: &Path, target: &Path) -> std::io::Result<bool> {
    if target.exists() {
        return Ok(false);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, target)?;
    Ok(true)
}

/// The bundled `bibles.sqlite`, wherever Tauri put it for this build.
fn bundled_bible_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(dir) = app.path().resource_dir() {
        for relative in ["resources/bibles.sqlite", "bibles.sqlite"] {
            let candidate = dir.join(relative);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    // Dev builds: the resource still lives in the source tree.
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/bibles.sqlite");
    dev.exists().then_some(dev)
}

fn install_bundled_bible(app: &AppHandle, target: &Path) -> bool {
    if target.exists() {
        return false;
    }
    let Some(source) = bundled_bible_path(app) else {
        eprintln!(
            "[bible] no bundled database found; {} will fall back to seed data",
            target.display()
        );
        return false;
    };
    match copy_database(&source, target) {
        Ok(true) => {
            println!(
                "[bible] installed bundled database from {}",
                source.display()
            );
            true
        }
        Ok(false) => false,
        Err(err) => {
            eprintln!("[bible] could not install bundled database: {err}");
            false
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            fs::create_dir_all(&config_dir)?;

            // Prefer the imported SQLite database; fall back to seed data.
            let db_path = config_dir.join("bibles.sqlite");
            // A fresh install has no database yet: copy the one shipped with
            // the installer into the per-user config directory.
            if !db_path.exists() {
                install_bundled_bible(app.handle(), &db_path);
            }
            let store: Arc<dyn ScriptureStore> = if db_path.exists() {
                match SqliteStore::open(&db_path) {
                    Ok(store) => Arc::new(store),
                    Err(e) => {
                        eprintln!("bible database unavailable ({e}); using seed data");
                        Arc::new(InMemoryStore::new())
                    }
                }
            } else {
                Arc::new(InMemoryStore::new())
            };

            let mut state = AppState::new(config_dir);

            // Settings can outlive the data they point at (a version gets pruned,
            // a database is swapped). Drop references that no longer resolve.
            if sanitize_settings(&mut state.settings, store.as_ref()) {
                let _ = save_settings_file(&state);
            }

            app.manage(Mutex::new(state));
            app.manage(store);

            // Expose the display over the LAN for phones, tablets and TVs.
            match server::start(app.handle().clone(), 8722) {
                Ok(port) => {
                    let ip = local_ip_address::local_ip()
                        .map(|ip| ip.to_string())
                        .unwrap_or_else(|_| "127.0.0.1".into());
                    println!("[web display] http://{ip}:{port}");
                    app.manage(WebDisplay { port, error: None });
                }
                Err(error) => {
                    eprintln!("[web display] unavailable: {error}");
                    app.manage(WebDisplay {
                        port: 8722,
                        error: Some(error),
                    });
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_available_displays,
            set_monitor_display,
            close_window,
            list_displays,
            web_display_info,
            list_books,
            get_chapter_verses,
            list_translations,
            translation_coverage,
            available_translations,
            store_info,
            search_verses,
            resolve_short_reference,
            short_reference_guide,
            preview_verse,
            show_verse,
            get_current_verse,
            list_history,
            clear_history,
            set_screens_blank,
            set_screens_frozen,
            clear_screens,
            list_templates,
            get_active_template,
            set_active_template,
            save_template,
            create_template,
            draft_template,
            duplicate_template,
            delete_template,
            list_assets,
            save_asset,
            delete_asset,
            get_settings,
            save_settings,
            reset_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_settings_drops_unknown_translations() {
        let store = InMemoryStore::new();
        let known = store.translations()[0].id.clone();

        let mut settings = AppSettings {
            default_ot_translation_id: Some(known.clone()),
            default_nt_translation_id: Some("pruned-away".into()),
            visible_translation_ids: Some(vec![known.clone(), "pruned-away".into()]),
            ..AppSettings::default()
        };

        assert!(sanitize_settings(&mut settings, &store));
        assert_eq!(
            settings.default_ot_translation_id.as_deref(),
            Some(known.as_str())
        );
        assert_eq!(settings.default_nt_translation_id, None);
        assert_eq!(settings.visible_translation_ids, Some(vec![known]));
    }

    #[test]
    fn sanitize_settings_falls_back_to_all_when_visibility_is_emptied() {
        let store = InMemoryStore::new();
        let mut settings = AppSettings {
            visible_translation_ids: Some(vec!["pruned-away".into()]),
            ..AppSettings::default()
        };

        assert!(sanitize_settings(&mut settings, &store));
        assert_eq!(settings.visible_translation_ids, None);
    }

    #[test]
    fn sanitize_settings_leaves_valid_settings_alone() {
        let store = InMemoryStore::new();
        let known = store.translations()[0].id.clone();
        let mut settings = AppSettings {
            default_ot_translation_id: Some(known.clone()),
            visible_translation_ids: Some(vec![known]),
            ..AppSettings::default()
        };

        assert!(!sanitize_settings(&mut settings, &store));
    }

    #[test]
    fn bundled_database_copies_only_when_missing() {
        let dir = std::env::temp_dir().join("anotes-db-copy-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let source = dir.join("source.sqlite");
        let target = dir.join("nested/target.sqlite");
        fs::write(&source, b"scripture").unwrap();

        assert!(copy_database(&source, &target).unwrap());
        assert_eq!(fs::read(&target).unwrap(), b"scripture");

        // A second launch must not replace the user's database.
        fs::write(&source, b"newer").unwrap();
        assert!(!copy_database(&source, &target).unwrap());
        assert_eq!(fs::read(&target).unwrap(), b"scripture");

        let _ = fs::remove_dir_all(&dir);
    }
}
