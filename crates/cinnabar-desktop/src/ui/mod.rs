pub(crate) mod icons;

use gpui::*;
use std::borrow::Cow;

pub fn font_family() -> &'static str {
    if cfg!(target_os = "macos") {
        ".SystemUIFont"
    } else if cfg!(target_os = "windows") {
        "Segoe UI"
    } else {
        "sans-serif"
    }
}

pub fn titlebar_inset() -> f32 {
    if cfg!(target_os = "macos") { 80. } else { 12. }
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, name: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if name.starts_with("icons/") {
            return gpui_component_assets::Assets.load(name);
        }
        Ok(name
            .strip_prefix("cinnabar/")
            .and_then(icons::svg_asset)
            .map(|svg| Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_component_assets::Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::Assets;
    use gpui::AssetSource;

    #[test]
    fn custom_and_widget_icons_share_the_asset_source() {
        for name in [
            "cinnabar/Highlighter",
            "cinnabar/Cursor-fill",
            "icons/check.svg",
            "icons/chevron-down.svg",
            "icons/loader-circle.svg",
            "icons/close.svg",
        ] {
            let bytes = Assets.load(name).unwrap().expect(name);
            assert!(std::str::from_utf8(&bytes).unwrap().contains("<svg"));
        }
        assert!(Assets.load("cinnabar/not-an-icon").unwrap().is_none());
        assert!(!Assets.list("icons/").unwrap().is_empty());
    }
}
