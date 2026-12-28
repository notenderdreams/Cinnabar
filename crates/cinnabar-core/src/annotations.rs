use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX_JSON_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NormalizedRect {
    fn validate(self) -> Result<()> {
        if ![self.x, self.y, self.width, self.height]
            .into_iter()
            .all(f32::is_finite)
            || self.x < 0.
            || self.y < 0.
            || self.width <= 0.
            || self.height <= 0.
            || self.x + self.width > 1.00001
            || self.y + self.height > 1.00001
        {
            bail!("Annotation rectangles must be finite and within the page.");
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct TextHighlight {
    pub page: u32,
    pub rects: Vec<NormalizedRect>,
    pub color: u32,
    pub text: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    annotations: Vec<Value>,
    #[serde(default)]
    updated_at: u64,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

struct State {
    connection: Connection,
    key: String,
    record: Record,
}

#[derive(Clone)]
pub struct AnnotationDocument(Arc<Mutex<State>>);

impl AnnotationDocument {
    pub fn open(directory: &Path, source: &Path) -> Result<Self> {
        let key = source_key(source)?;
        std::fs::create_dir_all(directory)?;
        let mut connection = Connection::open(directory.join("native-annotations.sqlite3"))?;
        connection.busy_timeout(Duration::from_secs(2))?;
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > 1 {
            bail!("This annotation database was created by a newer Cinnabar version.");
        }
        if version == 0 {
            let objects: u32 = connection.query_row(
                "SELECT count(*) FROM sqlite_master WHERE name NOT GLOB 'sqlite_*'",
                [],
                |row| row.get(0),
            )?;
            if objects != 0 {
                bail!("An unrecognized unversioned annotation database already exists.");
            }
            let transaction = connection.transaction()?;
            transaction.execute_batch(
                "CREATE TABLE IF NOT EXISTS document_annotations (
                    document_key TEXT PRIMARY KEY NOT NULL,
                    record_json TEXT NOT NULL
                );
                PRAGMA user_version = 1;",
            )?;
            transaction.commit()?;
        }
        let stored: Option<String> = connection
            .query_row(
                "SELECT record_json FROM document_annotations WHERE document_key = ?1",
                [&key],
                |row| row.get(0),
            )
            .optional()?;
        let record = match stored {
            Some(json) => parse_record(&json).context("Saved annotations could not be read")?,
            None => Record::default(),
        };
        Ok(Self(Arc::new(Mutex::new(State {
            connection,
            key,
            record,
        }))))
    }

    pub fn verify_source(&self, source: &Path) -> Result<()> {
        let key = source_key(source)?;
        let state = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Annotation lock was poisoned"))?;
        if key != state.key {
            bail!("The source PDF changed outside Cinnabar. Reopen it before exporting.");
        }
        Ok(())
    }

    pub fn highlights(&self, page_count: u32) -> Result<Vec<TextHighlight>> {
        let state = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Annotation lock was poisoned"))?;
        state
            .record
            .annotations
            .iter()
            .map(decode_highlight)
            .filter_map(|result| match result {
                Ok(Some(highlight)) if highlight.page <= page_count => Some(Ok(highlight)),
                Ok(_) => None,
                Err(error) => Some(Err(error)),
            })
            .collect()
    }

    pub fn export_highlights(&self, page_count: u32) -> Result<Vec<TextHighlight>> {
        let highlights = self.highlights(page_count)?;
        if highlights.len() != self.count()? {
            bail!("This document contains annotations the native PDF exporter cannot yet render. Export annotation JSON instead to preserve them.");
        }
        Ok(highlights)
    }

    pub fn count(&self) -> Result<usize> {
        Ok(self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Annotation lock was poisoned"))?
            .record
            .annotations
            .len())
    }

    pub fn add_highlight(&self, highlight: TextHighlight, page_count: u32) -> Result<()> {
        if highlight.page == 0 || highlight.page > page_count || highlight.rects.is_empty() {
            bail!("The highlight does not belong to a valid PDF page.");
        }
        for rect in &highlight.rects {
            rect.validate()?;
        }
        let [r, g, b, alpha] = highlight.color.to_be_bytes();
        let annotation = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "type": "highlight-text",
            "pageNumber": highlight.page,
            "rects": highlight.rects,
            "color": format!("#{r:02x}{g:02x}{b:02x}"),
            "opacity": f64::from(alpha) / 255.,
            "text": highlight.text,
            "createdAt": now_ms(),
        });
        self.modify(|record| {
            record.annotations.push(annotation);
            Ok(())
        })
    }

    pub fn add_area_highlight(
        &self,
        page: u32,
        rect: NormalizedRect,
        color: u32,
        page_count: u32,
    ) -> Result<()> {
        if page == 0 || page > page_count {
            bail!("The highlight does not belong to a valid PDF page.");
        }
        rect.validate()?;
        let [r, g, b, alpha] = color.to_be_bytes();
        let annotation = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "type": "highlight-rect",
            "pageNumber": page,
            "x": rect.x,
            "y": rect.y,
            "width": rect.width,
            "height": rect.height,
            "color": format!("#{r:02x}{g:02x}{b:02x}"),
            "opacity": f64::from(alpha) / 255.,
            "style": "box",
            "createdAt": now_ms(),
        });
        self.modify(|record| {
            record.annotations.push(annotation);
            Ok(())
        })
    }

    pub fn import_json(&self, input: &str, page_count: u32) -> Result<()> {
        let imported = parse_record(input)?;
        for annotation in &imported.annotations {
            if annotation["pageNumber"]
                .as_u64()
                .is_none_or(|page| page > u64::from(page_count))
            {
                bail!("An imported annotation refers to a page outside this PDF.");
            }
        }
        self.modify(|record| {
            let mut ids: HashSet<String> = record
                .annotations
                .iter()
                .filter_map(|annotation| annotation["id"].as_str().map(str::to_owned))
                .collect();
            for mut annotation in imported.annotations {
                let id = annotation["id"].as_str().unwrap_or_default();
                if id.is_empty() || !ids.insert(id.to_owned()) {
                    let id = uuid::Uuid::new_v4().to_string();
                    ids.insert(id.clone());
                    annotation["id"] = Value::String(id);
                }
                record.annotations.push(annotation);
            }
            for (key, value) in imported.extra {
                record.extra.entry(key).or_insert(value);
            }
            Ok(())
        })
    }

    pub fn export_json(&self) -> Result<String> {
        let state = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Annotation lock was poisoned"))?;
        serde_json::to_string_pretty(&state.record).context("Could not serialize annotations")
    }

    fn modify(&self, change: impl FnOnce(&mut Record) -> Result<()>) -> Result<()> {
        let mut state = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Annotation lock was poisoned"))?;
        let key = state.key.clone();
        let transaction = state
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let stored: Option<String> = transaction
            .query_row(
                "SELECT record_json FROM document_annotations WHERE document_key = ?1",
                [&key],
                |row| row.get(0),
            )
            .optional()?;
        let mut next = stored
            .map(|json| parse_record(&json))
            .transpose()?
            .unwrap_or_default();
        let previous_timestamp = next.updated_at;
        change(&mut next)?;
        next.updated_at = now_ms().max(previous_timestamp.saturating_add(1));
        let serialized = serde_json::to_string(&next)?;
        if serialized.len() > MAX_JSON_BYTES {
            bail!("Annotation data exceeds the 64 MiB safety limit.");
        }
        transaction.execute(
            "INSERT INTO document_annotations (document_key, record_json) VALUES (?1, ?2)
             ON CONFLICT(document_key) DO UPDATE SET record_json = excluded.record_json",
            params![key, serialized],
        )?;
        transaction.commit()?;
        state.record = next;
        Ok(())
    }
}

fn parse_record(input: &str) -> Result<Record> {
    if input.len() > MAX_JSON_BYTES {
        bail!("Annotation data exceeds the 64 MiB safety limit.");
    }
    let parsed: Value = serde_json::from_str(input).context("Invalid annotation JSON")?;
    let record = if parsed.is_array() {
        Record {
            annotations: serde_json::from_value(parsed)?,
            ..Record::default()
        }
    } else {
        serde_json::from_value::<Record>(parsed)
            .context("Expected an annotation array or record")?
    };
    for annotation in &record.annotations {
        if !annotation.is_object()
            || annotation["type"].as_str().is_none()
            || annotation["pageNumber"]
                .as_u64()
                .is_none_or(|page| page == 0 || page > u64::from(u32::MAX))
        {
            bail!("Every annotation needs a type and a positive integer pageNumber.");
        }
        decode_highlight(annotation)?;
    }
    Ok(record)
}

fn decode_highlight(annotation: &Value) -> Result<Option<TextHighlight>> {
    if annotation["style"]
        .as_str()
        .is_some_and(|style| style != "box")
    {
        return Ok(None);
    }
    let rects: Vec<NormalizedRect> = match annotation["type"].as_str() {
        Some("highlight-text") => serde_json::from_value(annotation["rects"].clone())?,
        Some("highlight-rect") => vec![serde_json::from_value(annotation.clone())?],
        _ => return Ok(None),
    };
    if rects.is_empty() {
        bail!("A highlight must contain at least one rectangle.");
    }
    for rect in &rects {
        rect.validate()?;
    }
    let color = annotation["color"]
        .as_str()
        .context("A highlight needs a color")?;
    let rgb = color
        .strip_prefix('#')
        .filter(|value| value.len() == 6)
        .and_then(|value| u32::from_str_radix(value, 16).ok())
        .context("Highlight colors must use #RRGGBB")?;
    let opacity = annotation["opacity"].as_f64().unwrap_or(0.75);
    if !opacity.is_finite() || !(0. ..=1.).contains(&opacity) {
        bail!("Highlight opacity must be between zero and one.");
    }
    Ok(Some(TextHighlight {
        page: annotation["pageNumber"]
            .as_u64()
            .context("Missing highlight page")? as u32,
        rects,
        color: (rgb << 8) | ((opacity * 255.).round() as u32),
        text: annotation["text"].as_str().unwrap_or_default().to_owned(),
    }))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn source_key(source: &Path) -> Result<String> {
    let source = source.canonicalize().context("Could not locate the PDF")?;
    let mut file = File::open(&source).context("Could not fingerprint the PDF")?;
    let mut digest = Sha256::new();
    digest.update(source.as_os_str().as_encoded_bytes());
    digest.update([0]);
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, std::path::PathBuf, AnnotationDocument) {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.pdf");
        std::fs::write(&source, b"source-content").unwrap();
        let document = AnnotationDocument::open(directory.path(), &source).unwrap();
        (directory, source, document)
    }

    fn highlight(page: u32) -> TextHighlight {
        TextHighlight {
            page,
            rects: vec![NormalizedRect {
                x: 0.1,
                y: 0.2,
                width: 0.3,
                height: 0.1,
            }],
            color: 0xffa657c0,
            text: "highlighted text".into(),
        }
    }

    #[test]
    fn highlights_survive_reopening_and_use_legacy_json_shape() {
        let (directory, source, document) = fixture();
        document.add_highlight(highlight(2), 3).unwrap();
        drop(document);
        let reopened = AnnotationDocument::open(directory.path(), &source).unwrap();
        assert_eq!(reopened.highlights(3).unwrap()[0].color, 0xffa657c0);
        let json: Value = serde_json::from_str(&reopened.export_json().unwrap()).unwrap();
        assert_eq!(json["annotations"][0]["pageNumber"], 2);
        assert_eq!(json["annotations"][0]["type"], "highlight-text");
        assert_eq!(json["annotations"][0]["text"], "highlighted text");
    }

    #[test]
    fn area_highlights_survive_reopening_transfer_and_pdf_export() {
        let (directory, source, document) = fixture();
        let rect = highlight(2).rects[0];
        document.add_area_highlight(2, rect, 0xffa657c0, 3).unwrap();
        drop(document);
        let reopened = AnnotationDocument::open(directory.path(), &source).unwrap();
        let output = reopened.export_json().unwrap();
        let json: Value = serde_json::from_str(&output).unwrap();
        let annotation = &json["annotations"][0];
        assert_eq!(annotation["type"], "highlight-rect");
        assert_eq!(annotation["pageNumber"], 2);
        assert_eq!(annotation["style"], "box");
        assert!(annotation.get("rects").is_none());
        let exported = reopened.export_highlights(3).unwrap();
        assert_eq!(exported[0].page, 2);
        assert_eq!(exported[0].color, 0xffa657c0);
        assert_eq!(exported[0].rects[0].x, rect.x);
        assert_eq!(exported[0].rects[0].height, rect.height);
        let (_other_directory, _other_source, other) = fixture();
        other.import_json(&output, 3).unwrap();
        assert_eq!(other.export_highlights(3).unwrap()[0].color, 0xffa657c0);
    }

    #[test]
    fn area_highlights_reject_invalid_pages_and_rectangles_without_writing() {
        let (_directory, _source, document) = fixture();
        let rect = highlight(1).rects[0];
        for page in [0, 4] {
            assert!(document
                .add_area_highlight(page, rect, 0xffa657c0, 3)
                .is_err());
        }
        for invalid in [
            NormalizedRect { width: 0., ..rect },
            NormalizedRect { x: -0.1, ..rect },
            NormalizedRect { width: 1., ..rect },
            NormalizedRect {
                height: f32::NAN,
                ..rect
            },
        ] {
            assert!(document
                .add_area_highlight(1, invalid, 0xffa657c0, 3)
                .is_err());
        }
        assert_eq!(document.count().unwrap(), 0);
    }

    #[test]
    fn changed_source_and_identical_files_at_other_paths_are_isolated() {
        let (directory, source, document) = fixture();
        document.add_highlight(highlight(1), 3).unwrap();
        let copy = directory.path().join("copy.pdf");
        std::fs::copy(&source, &copy).unwrap();
        assert_eq!(
            AnnotationDocument::open(directory.path(), &copy)
                .unwrap()
                .count()
                .unwrap(),
            0
        );
        std::fs::write(&source, b"changed-content").unwrap();
        assert_eq!(
            AnnotationDocument::open(directory.path(), &source)
                .unwrap()
                .count()
                .unwrap(),
            0
        );
        assert_eq!(document.count().unwrap(), 1);
    }

    #[test]
    fn unsupported_annotations_and_record_metadata_round_trip_without_loss() {
        let (_directory, _source, document) = fixture();
        let input = r##"{"annotations":[{"id":"legacy","type":"text-note","pageNumber":1,"text":"Keep me","custom":{"x":3}}],"notebookPageCount":4,"futureMetadata":true}"##;
        document.import_json(input, 3).unwrap();
        let output: Value = serde_json::from_str(&document.export_json().unwrap()).unwrap();
        assert_eq!(output["annotations"][0]["custom"]["x"], 3);
        assert_eq!(output["notebookPageCount"], 4);
        assert_eq!(output["futureMetadata"], true);
        assert!(document.export_highlights(3).is_err());
    }

    #[test]
    fn invalid_import_is_atomic_and_duplicate_ids_are_resolved() {
        let (_directory, _source, document) = fixture();
        document.add_highlight(highlight(1), 3).unwrap();
        let original = document.export_json().unwrap();
        assert!(document
            .import_json(r#"[{"type":"pen","pageNumber":99}]"#, 3)
            .is_err());
        assert_eq!(document.export_json().unwrap(), original);
        document.import_json(&original, 3).unwrap();
        let output: Value = serde_json::from_str(&document.export_json().unwrap()).unwrap();
        assert_ne!(
            output["annotations"][0]["id"],
            output["annotations"][1]["id"]
        );
        assert_eq!(document.count().unwrap(), 2);
    }

    #[test]
    fn failed_save_and_invalid_geometry_do_not_change_memory_or_disk() {
        let (directory, source, document) = fixture();
        let mut invalid = highlight(1);
        invalid.rects[0].x = f32::NAN;
        assert!(document.add_highlight(invalid, 3).is_err());
        document
            .0
            .lock()
            .unwrap()
            .connection
            .execute_batch("PRAGMA query_only = ON")
            .unwrap();
        assert!(document.add_highlight(highlight(1), 3).is_err());
        assert_eq!(document.count().unwrap(), 0);
        assert_eq!(
            AnnotationDocument::open(directory.path(), &source)
                .unwrap()
                .count()
                .unwrap(),
            0
        );
    }

    #[test]
    fn future_database_version_is_not_rewritten() {
        let (directory, source, document) = fixture();
        document
            .0
            .lock()
            .unwrap()
            .connection
            .pragma_update(None, "user_version", 99)
            .unwrap();
        assert!(AnnotationDocument::open(directory.path(), &source).is_err());
        let version: u32 = document
            .0
            .lock()
            .unwrap()
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 99);
    }

    #[test]
    fn separate_sessions_merge_changes_without_losing_existing_annotations() {
        let (directory, source, first) = fixture();
        let second = AnnotationDocument::open(directory.path(), &source).unwrap();
        first.add_highlight(highlight(1), 3).unwrap();
        second.add_highlight(highlight(2), 3).unwrap();
        let reopened = AnnotationDocument::open(directory.path(), &source).unwrap();
        assert_eq!(reopened.count().unwrap(), 2);
    }

    #[test]
    fn changed_sources_are_rejected_before_pdf_export() {
        let (_directory, source, document) = fixture();
        document.verify_source(&source).unwrap();
        std::fs::write(&source, b"changed PDF").unwrap();
        assert!(document.verify_source(&source).is_err());
    }

    #[test]
    fn unrecognized_unversioned_databases_are_not_migrated() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.pdf");
        std::fs::write(&source, b"source-content").unwrap();
        let connection =
            Connection::open(directory.path().join("native-annotations.sqlite3")).unwrap();
        connection
            .execute("CREATE TABLE unrelated (value TEXT)", [])
            .unwrap();
        assert!(AnnotationDocument::open(directory.path(), &source).is_err());
        let version: u32 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 0);
    }
}
