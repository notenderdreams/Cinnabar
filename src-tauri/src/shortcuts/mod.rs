//! User-rebindable shortcut registry: built-in defaults plus persisted overrides.
//!
//! Overrides live in `shortcuts.json` as `{ id: accelerator | null }`; `null`
//! means the user explicitly unbound the action. Accelerators are validated and
//! checked by muda's `Accelerator` parser (the one Tauri menus use), and a binding may not duplicate another's.

mod defaults;

use anyhow::{anyhow, bail, Context, Result};
use muda::accelerator::Accelerator;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{collections::HashMap, fs, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter};

use defaults::DEFAULTS;

/// Parse with muda, the parser behind Tauri menu accelerators; returns trimmed text.
pub fn normalize(input: &str) -> Result<String> {
    let input = input.trim();
    input
        .parse::<Accelerator>()
        .map_err(|e| anyhow!("invalid shortcut `{input}`: {e}"))?;
    Ok(input.to_string())
}

fn same(a: &str, b: &str) -> bool {
    matches!((a.parse::<Accelerator>(), b.parse::<Accelerator>()), (Ok(x), Ok(y)) if x == y)
}

pub type Overrides = HashMap<String, Option<String>>;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ShortcutBinding {
    pub id: String,
    pub label: String,
    pub default_accelerator: Option<String>,
    /// Effective accelerator: the user's override, else the default.
    pub accelerator: Option<String>,
    pub category: String,
    pub description: String,
}

pub struct ShortcutManager {
    path: PathBuf,
    overrides: Mutex<Overrides>,
}

impl ShortcutManager {
    /// Load overrides from `path`; a missing or corrupt file yields defaults.
    pub fn load(path: PathBuf) -> Self {
        let overrides = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
                log::warn!("ignoring corrupt {}: {error}", path.display());
                Overrides::new()
            }),
            Err(_) => Overrides::new(),
        };
        Self {
            path,
            overrides: Mutex::new(overrides),
        }
    }

    pub fn default_bindings() -> Vec<ShortcutBinding> {
        Self::resolve(&Overrides::new())
    }

    pub fn bindings(&self) -> Vec<ShortcutBinding> {
        Self::resolve(&self.lock())
    }

    /// Effective canonical accelerator for `id`, if bound.
    pub fn accelerator(&self, id: &str) -> Option<String> {
        Self::resolve(&self.lock())
            .into_iter()
            .find(|b| b.id == id)
            .and_then(|b| b.accelerator)
    }

    /// Bind `id` to `accelerator`, or unbind it with `None`.
    pub fn change(&self, id: &str, accelerator: Option<&str>) -> Result<()> {
        let default = DEFAULTS
            .iter()
            .find(|row| row.0 == id)
            .ok_or_else(|| anyhow!("unknown shortcut `{id}`"))?
            .2;
        let value = accelerator.map(normalize).transpose()?;

        let mut overrides = self.lock();
        if let Some(value) = &value {
            let clash = Self::resolve(&overrides)
                .into_iter()
                .find(|b| b.id != id && b.accelerator.as_deref().is_some_and(|a| same(a, value)));
            if let Some(clash) = clash {
                bail!("{value} is already used by \"{}\"", clash.label);
            }
        }
        let default = default.and_then(|d| normalize(d).ok());
        if value
            .as_deref()
            .zip(default.as_deref())
            .is_some_and(|(a, b)| same(a, b))
        {
            overrides.remove(id);
        } else {
            overrides.insert(id.to_string(), value);
        }
        Self::save(&self.path, &overrides)
    }

    pub fn reset(&self, id: &str) -> Result<()> {
        if !DEFAULTS.iter().any(|row| row.0 == id) {
            bail!("unknown shortcut `{id}`");
        }
        let mut overrides = self.lock();
        overrides.remove(id);
        // Resetting may collide with another override that took the default.
        let reset = Self::resolve(&overrides)
            .into_iter()
            .find(|b| b.id == id)
            .and_then(|b| b.accelerator);
        if let Some(accelerator) = reset {
            let clash = Self::resolve(&overrides).into_iter().find(|b| {
                b.id != id
                    && b.accelerator
                        .as_deref()
                        .is_some_and(|a| same(a, &accelerator))
            });
            if let Some(clash) = clash {
                bail!(
                    "default {accelerator} is already used by \"{}\"",
                    clash.label
                );
            }
        }
        Self::save(&self.path, &overrides)
    }

    pub fn snapshot(&self) -> Overrides {
        self.lock().clone()
    }

    /// Roll back to a [`snapshot`](Self::snapshot), e.g. after a failed menu rebuild.
    pub fn restore(&self, snapshot: Overrides) -> Result<()> {
        let mut overrides = self.lock();
        *overrides = snapshot;
        Self::save(&self.path, &overrides)
    }

    /// Dispatch a shortcut action to the webview via native-menu-action event
    pub fn dispatch(app: &AppHandle, action_id: &str) -> Result<()> {
        app.emit("native-menu-action", action_id)?;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Overrides> {
        self.overrides
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn resolve(overrides: &Overrides) -> Vec<ShortcutBinding> {
        DEFAULTS
            .iter()
            .map(|&(id, label, default, category, description)| {
                let default = default.map(|d| normalize(d).unwrap_or_else(|_| d.to_string()));
                // A stale or invalid stored override must not break startup: fall back.
                let accelerator = match overrides.get(id) {
                    Some(Some(v)) => normalize(v).ok().or_else(|| default.clone()),
                    Some(None) => None,
                    None => default.clone(),
                };
                ShortcutBinding {
                    id: id.to_string(),
                    label: label.to_string(),
                    default_accelerator: default,
                    accelerator,
                    category: category.to_string(),
                    description: description.to_string(),
                }
            })
            .collect()
    }

    fn save(path: &PathBuf, overrides: &Overrides) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)
                .with_context(|| format!("failed to create {}", dir.display()))?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(overrides)?)
            .with_context(|| format!("failed to write {}", tmp.display()))?;
        fs::rename(&tmp, path).with_context(|| format!("failed to replace {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager() -> ShortcutManager {
        let path = std::env::temp_dir()
            .join(format!("cinnabar-shortcuts-{}", uuid::Uuid::new_v4()))
            .join("shortcuts.json");
        ShortcutManager::load(path)
    }

    #[test]
    fn default_bindings_include_required_menu_actions() {
        let bindings = ShortcutManager::default_bindings();
        let ids: Vec<&str> = bindings.iter().map(|b| b.id.as_str()).collect();
        for id in [
            "import_annotations",
            "export_annotations",
            "open_transfer_modal",
            "open_pdf",
            "toggle_theme",
            "toggle_invert",
            "view_continuous",
            "view_single",
            "view_spread",
            "settings",
        ] {
            assert!(ids.contains(&id), "missing {id}");
        }
    }

    #[test]
    fn defaults_are_valid_and_conflict_free() {
        let mut seen = std::collections::HashSet::new();
        for (id, _, default, _, _) in DEFAULTS {
            if let Some(default) = default {
                assert!(normalize(default).is_ok(), "{id}: {default}");
                assert!(seen.insert(normalize(default).unwrap()), "{id} duplicates");
            }
        }
    }

    #[test]
    fn change_persists_and_reset_restores() {
        let m = manager();
        m.change("toggle_sidebar", Some("ctrl+shift+b")).unwrap();
        assert_eq!(m.accelerator("toggle_sidebar").unwrap(), "ctrl+shift+b");

        let reloaded = ShortcutManager::load(m.path.clone());
        assert_eq!(
            reloaded.accelerator("toggle_sidebar").unwrap(),
            "ctrl+shift+b"
        );

        m.reset("toggle_sidebar").unwrap();
        assert_eq!(m.accelerator("toggle_sidebar").unwrap(), "CmdOrCtrl+B");
        assert!(m.snapshot().is_empty());
    }

    #[test]
    fn unbind_and_conflicts() {
        let m = manager();
        m.change("zoom_in", None).unwrap();
        assert_eq!(m.accelerator("zoom_in"), None);

        let err = m.change("zoom_out", Some("cmdorctrl+o")).unwrap_err();
        assert!(err.to_string().contains("Open PDF"));
        assert!(m.change("nope", Some("a")).is_err());
        assert!(m.change("zoom_out", Some("bogus+a")).is_err());
    }

    #[test]
    fn reset_refuses_when_default_was_taken() {
        let m = manager();
        m.change("zoom_in", Some("F9")).unwrap();
        m.change("zoom_out", Some("CmdOrCtrl+=")).unwrap();
        assert!(m.reset("zoom_in").is_err());
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let m = manager();
        fs::create_dir_all(m.path.parent().unwrap()).unwrap();
        fs::write(&m.path, "{not json").unwrap();
        let loaded = ShortcutManager::load(m.path.clone());
        assert_eq!(loaded.accelerator("open_pdf").unwrap(), "CmdOrCtrl+O");
    }
}
