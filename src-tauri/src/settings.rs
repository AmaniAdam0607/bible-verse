use serde::{Deserialize, Serialize};

use crate::scripture::DisplayMode;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    // ── identity ──
    pub church_name: String,
    pub idle_message: String,
    pub show_branding: bool,

    // ── startup ──
    pub auto_open_display: bool,
    pub always_on_top: bool,

    // ── defaults ──
    pub default_mode: DisplayMode,

    /// Translation shown automatically for Old Testament references, until the
    /// operator selects others. `None` means "pick the best-covered one".
    #[serde(default)]
    pub default_ot_translation_id: Option<String>,
    /// Same, for New Testament references.
    #[serde(default)]
    pub default_nt_translation_id: Option<String>,

    /// Which translations appear in the version selector. `None` means every
    /// downloaded version is shown; `Some([])` means none.
    #[serde(default)]
    pub visible_translation_ids: Option<Vec<String>>,

    // ── behavior ──
    pub keyboard_shortcuts: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            church_name: "MTBC".into(),
            idle_message: "Karibu tusome Neno la Bwana".into(),
            show_branding: true,

            auto_open_display: true,
            always_on_top: true,

            default_mode: DisplayMode::Parallel,

            default_ot_translation_id: None,
            default_nt_translation_id: None,
            visible_translation_ids: None,

            keyboard_shortcuts: true,
        }
    }
}
