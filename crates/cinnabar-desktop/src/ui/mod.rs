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
        Ok(name
            .strip_prefix("cinnabar/")
            .and_then(icons::svg_asset)
            .map(|svg| Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
