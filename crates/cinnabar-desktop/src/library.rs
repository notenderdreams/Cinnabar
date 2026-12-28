use cinnabar_core::library::LibraryState;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub struct ReadingSession {
    library: LibraryState,
    document_id: String,
    page: Arc<Mutex<u32>>,
}

impl ReadingSession {
    pub fn new(library: LibraryState, document_id: String, page: u32) -> Self {
        Self {
            library,
            document_id,
            page: Arc::new(Mutex::new(page)),
        }
    }

    pub fn set_page(&self, page: u32) {
        if let Ok(mut current) = self.page.lock() {
            *current = page;
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let page = self.page.lock().map_err(|error| error.to_string())?;
        self.library
            .touch_document(&self.document_id, Some(*page), None)
            .map_err(|error| error.to_string())
    }
}

pub fn open() -> Result<LibraryState, String> {
    let directory = data_directory(
        std::env::var_os("CINNABAR_DATA_DIR").map(PathBuf::from),
        dirs::data_dir(),
    )?;
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    LibraryState::open(&directory.join("library.sqlite3")).map_err(|error| error.to_string())
}

fn data_directory(
    override_path: Option<PathBuf>,
    platform: Option<PathBuf>,
) -> Result<PathBuf, String> {
    override_path
        .or_else(|| platform.map(|path| path.join("com.cinnabar.desktop")))
        .ok_or_else(|| "Could not locate the application data directory.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_existing_desktop_identifier() {
        assert_eq!(
            data_directory(None, Some(PathBuf::from("data"))).unwrap(),
            PathBuf::from("data").join("com.cinnabar.desktop")
        );
    }

    #[test]
    fn isolated_directory_overrides_the_platform_location() {
        assert_eq!(
            data_directory(Some(PathBuf::from("isolated")), None).unwrap(),
            PathBuf::from("isolated")
        );
        assert!(data_directory(None, None).is_err());
    }
}
