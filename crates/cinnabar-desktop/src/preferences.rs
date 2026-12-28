use cinnabar_core::settings::{self, NativeSettings};
use gpui::{App, Global};
use std::path::PathBuf;

#[derive(Default)]
pub struct Preferences {
    pub current: NativeSettings,
    directory: Option<PathBuf>,
    pub error: Option<String>,
}

impl Global for Preferences {}

impl Preferences {
    pub fn load(directory: PathBuf) -> Self {
        match settings::load(&directory) {
            Ok(current) => Self {
                current,
                directory: Some(directory),
                error: None,
            },
            Err(error) => Self {
                current: NativeSettings::default(),
                directory: Some(directory),
                error: Some(format!("Preferences could not be restored: {error:#}")),
            },
        }
    }

    pub fn update(cx: &mut App, change: impl FnOnce(&mut NativeSettings)) -> Result<(), String> {
        let preferences = cx.global_mut::<Self>();
        change(&mut preferences.current);
        let directory = preferences
            .directory
            .as_ref()
            .ok_or_else(|| "Preferences are not available yet.".to_string())?;
        settings::save(directory, &preferences.current)
            .map_err(|error| format!("Preferences could not be saved: {error:#}"))
    }
}
