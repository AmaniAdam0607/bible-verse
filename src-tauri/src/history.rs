use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::scripture::DisplayMode;

/// One passage that was sent live. Newest entries come first.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub reference: String,
    pub translation_ids: Vec<String>,
    pub abbreviations: Vec<String>,
    pub mode: DisplayMode,
    /// Unix epoch milliseconds, used for the "2m ago" label.
    pub at: u64,
}

fn path(config_dir: &Path) -> PathBuf {
    config_dir.join("history.json")
}

pub fn load(config_dir: &Path) -> Vec<HistoryEntry> {
    fs::read_to_string(path(config_dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save(config_dir: &Path, entries: &[HistoryEntry]) -> Result<(), String> {
    fs::create_dir_all(config_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(entries).map_err(|e| e.to_string())?;
    fs::write(path(config_dir), json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_round_trips() {
        let dir = std::env::temp_dir().join("anotes-history-test");
        let _ = fs::remove_dir_all(&dir);

        let entries = vec![HistoryEntry {
            reference: "John 3:16".into(),
            translation_ids: vec!["kjv".into()],
            abbreviations: vec!["KJV".into()],
            mode: DisplayMode::Single,
            at: 1,
        }];
        save(&dir, &entries).unwrap();

        let loaded = load(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].reference, "John 3:16");
        assert_eq!(loaded[0].mode, DisplayMode::Single);

        let _ = fs::remove_dir_all(&dir);
    }
}
