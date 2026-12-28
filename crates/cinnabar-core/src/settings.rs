use std::{collections::BTreeMap, fs, io::Write, path::Path};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const FILE_NAME: &str = "native-settings.json";
const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Light,
    #[default]
    Dark,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReadingTheme {
    #[default]
    Default,
    Invert,
    Oled,
    Sepia,
    Nord,
    Matrix,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct NativeSettings {
    pub version: u32,
    pub theme: Theme,
    pub sidebar_open: bool,
    pub assistant_open: bool,
    pub zoom: Option<f32>,
    pub highlight_color: u32,
    pub reading_theme: ReadingTheme,
    pub brightness: u16,
    pub contrast: u16,
    pub grayscale: u16,
    pub sepia_amount: u16,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for NativeSettings {
    fn default() -> Self {
        Self {
            version: VERSION,
            theme: Theme::Dark,
            sidebar_open: true,
            assistant_open: true,
            zoom: None,
            highlight_color: 0xffda42c0,
            reading_theme: ReadingTheme::Default,
            brightness: 100,
            contrast: 100,
            grayscale: 0,
            sepia_amount: 0,
            extra: BTreeMap::new(),
        }
    }
}

impl NativeSettings {
    fn validate(&self) -> Result<()> {
        if self.version != VERSION {
            bail!("Unsupported native settings version {}", self.version);
        }
        if [
            "version",
            "theme",
            "sidebar_open",
            "assistant_open",
            "zoom",
            "highlight_color",
            "reading_theme",
            "brightness",
            "contrast",
            "grayscale",
            "sepia_amount",
        ]
        .iter()
        .any(|key| self.extra.contains_key(*key))
        {
            bail!("Native settings extra fields overlap known fields");
        }
        if !(50..=150).contains(&self.brightness)
            || !(50..=150).contains(&self.contrast)
            || self.grayscale > 100
            || self.sepia_amount > 100
        {
            bail!("Invalid native reading filter settings");
        }
        if let Some(zoom) = self.zoom {
            if !zoom.is_finite() || !(0.001..=1000.0).contains(&zoom) {
                bail!("Invalid native settings zoom");
            }
        }
        Ok(())
    }
}

pub fn load(directory: &Path) -> Result<NativeSettings> {
    let path = directory.join(FILE_NAME);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(NativeSettings::default());
        }
        Err(error) => return Err(error).with_context(|| format!("Reading {}", path.display())),
    };
    let settings: NativeSettings =
        serde_json::from_slice(&bytes).with_context(|| format!("Parsing {}", path.display()))?;
    settings
        .validate()
        .with_context(|| format!("Validating {}", path.display()))?;
    Ok(settings)
}

pub fn save(directory: &Path, settings: &NativeSettings) -> Result<()> {
    settings.validate()?;
    let existing = load(directory)?;
    let mut merged = settings.clone();
    for (key, value) in existing.extra {
        merged.extra.entry(key).or_insert(value);
    }
    let bytes = serde_json::to_vec_pretty(&merged).context("Serializing native settings")?;
    fs::create_dir_all(directory).with_context(|| format!("Creating {}", directory.display()))?;
    let mut file = tempfile::NamedTempFile::new_in(directory)
        .with_context(|| format!("Creating temporary settings in {}", directory.display()))?;
    file.write_all(&bytes).context("Writing native settings")?;
    file.as_file()
        .sync_all()
        .context("Syncing native settings")?;
    file.persist(directory.join(FILE_NAME))
        .map_err(|error| error.error)
        .context("Replacing native settings")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reading_filters_round_trip_and_reject_invalid_ranges() {
        let directory = tempfile::tempdir().unwrap();
        let settings = NativeSettings {
            reading_theme: ReadingTheme::Nord,
            brightness: 85,
            contrast: 125,
            grayscale: 20,
            ..Default::default()
        };
        save(directory.path(), &settings).unwrap();
        assert_eq!(load(directory.path()).unwrap(), settings);
        let original = fs::read(directory.path().join(FILE_NAME)).unwrap();
        let invalid = NativeSettings {
            brightness: 151,
            ..settings
        };
        assert!(save(directory.path(), &invalid).is_err());
        assert_eq!(
            fs::read(directory.path().join(FILE_NAME)).unwrap(),
            original
        );
    }

    #[test]
    fn defaults_and_round_trip() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(load(directory.path()).unwrap(), NativeSettings::default());
        let settings = NativeSettings {
            theme: Theme::Light,
            sidebar_open: false,
            assistant_open: false,
            zoom: Some(1.5),
            highlight_color: 0x123456c0,
            ..Default::default()
        };
        save(directory.path(), &settings).unwrap();
        assert_eq!(load(directory.path()).unwrap(), settings);
    }

    #[test]
    fn missing_fields_default_and_unknown_fields_survive() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            directory.path().join(FILE_NAME),
            br#"{"theme":"light","future":{"x":1}}"#,
        )
        .unwrap();
        let settings = load(directory.path()).unwrap();
        assert_eq!(settings.theme, Theme::Light);
        assert!(settings.sidebar_open);
        save(directory.path(), &NativeSettings::default()).unwrap();
        assert_eq!(
            load(directory.path()).unwrap().extra["future"],
            json!({"x": 1})
        );
    }

    #[test]
    fn refuses_to_overwrite_bad_or_future_files() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(FILE_NAME);
        for contents in [
            r#"{"version":2,"new_field":true}"#,
            r#"{"zoom":-1}"#,
            r#"{"theme":"new-theme"}"#,
            "{broken",
        ] {
            fs::write(&path, contents).unwrap();
            assert!(load(directory.path()).is_err());
            assert!(save(directory.path(), &NativeSettings::default()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        }
    }

    #[test]
    fn invalid_values_are_not_written() {
        let directory = tempfile::tempdir().unwrap();
        for zoom in [f32::NAN, f32::INFINITY, 0.0, 1001.0] {
            let settings = NativeSettings {
                zoom: Some(zoom),
                ..Default::default()
            };
            assert!(save(directory.path(), &settings).is_err());
            assert!(!directory.path().join(FILE_NAME).exists());
        }
        let mut settings = NativeSettings::default();
        settings.extra.insert("version".into(), json!(2));
        assert!(save(directory.path(), &settings).is_err());
    }
}
