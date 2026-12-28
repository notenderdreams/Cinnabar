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
    let directory = directory()?;
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    LibraryState::open(&directory.join("library.sqlite3")).map_err(|error| error.to_string())
}

pub fn directory() -> Result<PathBuf, String> {
    data_directory(
        std::env::var_os("CINNABAR_DATA_DIR").map(PathBuf::from),
        dirs::data_dir(),
    )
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

    #[test]
    fn reopened_library_keeps_latest_page_without_overwriting_annotation_metadata() {
        let directory = tempfile::tempdir().unwrap();
        let pdf = crate::test_support::multipage_pdf(directory.path());
        let database = directory.path().join("library.sqlite3");
        let library = LibraryState::open(&database).unwrap();
        let document = library.import_file(&pdf).unwrap();
        assert_eq!(document.num_pages, Some(3));
        library.update_document_state(&document.id, 2, 17).unwrap();
        library.set_favorite(&document.id, true).unwrap();
        let session = ReadingSession::new(library.clone(), document.id, 2);
        let pending = session.clone();
        session.set_page(3);
        session.save().unwrap();
        pending.save().unwrap();
        drop(session);
        drop(pending);
        drop(library);
        let reopened = LibraryState::open(&database).unwrap().snapshot().unwrap();
        assert_eq!(reopened.documents.len(), 1);
        let document = &reopened.documents[0];
        assert_eq!(document.last_read_page, Some(3));
        assert_eq!(document.annotation_count, Some(17));
        assert!(document.favorite);
        assert_eq!(document.num_pages, Some(3));
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "requires the external PDFium runtime"
    )]
    fn native_backend_opens_the_same_multipage_library_document() {
        let directory = tempfile::tempdir().unwrap();
        let path = crate::test_support::multipage_pdf(directory.path());
        let document = cinnabar_pdf::Document::open(&path).unwrap();
        assert_eq!(document.page_count, 3);
        assert!(
            document
                .page_text(2)
                .unwrap()
                .contains("Native reader fixture")
        );
        let rendered = cinnabar_pdf::Document::render_file(&path, 3, 240).unwrap();
        assert_eq!(rendered.buffer().dimensions(), (240, 320));
    }
}
