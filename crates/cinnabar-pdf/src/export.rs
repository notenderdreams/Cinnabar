use crate::{PageStroke, SelectionBounds};
use anyhow::{Context, Result, bail};
use lopdf::{Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream, dictionary};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

pub struct PageHighlight {
    pub page: u32,
    pub rects: Vec<SelectionBounds>,
    pub color: u32,
}

pub fn export_highlights(
    source: &Path,
    destination: &Path,
    highlights: &[PageHighlight],
) -> Result<(), String> {
    export_annotations(source, destination, highlights, &[])
}

pub fn export_annotations(
    source: &Path,
    destination: &Path,
    highlights: &[PageHighlight],
    strokes: &[PageStroke],
) -> Result<(), String> {
    save(source, destination, highlights, strokes).map_err(|error| format!("{error:#}"))
}

fn save(
    source: &Path,
    destination: &Path,
    highlights: &[PageHighlight],
    strokes: &[PageStroke],
) -> Result<()> {
    let source = source
        .canonicalize()
        .context("Could not locate the source PDF")?;
    if destination.canonicalize().ok().as_ref() == Some(&source) {
        bail!("Choose a different destination; the source PDF is never overwritten.");
    }
    let mut incremental =
        IncrementalDocument::load(&source).context("Could not parse the PDF for export")?;
    let previous = incremental.get_prev_documents();
    if previous.was_encrypted() || previous.is_encrypted() {
        bail!("Exporting encrypted PDFs is not supported.");
    }
    if previous.objects.values().any(|object| {
        object.as_dict().is_ok_and(|dictionary| {
            dictionary.has(b"ByteRange")
                || dictionary.get(b"Type").and_then(Object::as_name).ok() == Some(b"Sig")
        })
    }) {
        bail!("Exporting signed PDFs is not supported; the original signature is preserved.");
    }
    let pages = previous.get_pages();
    let mut grouped = BTreeMap::<u32, (Vec<&PageHighlight>, Vec<&PageStroke>)>::new();
    for highlight in highlights {
        if !pages.contains_key(&highlight.page) || highlight.rects.is_empty() {
            bail!("A highlight refers to an invalid page or has no rectangles.");
        }
        for rect in &highlight.rects {
            if ![rect.x, rect.y, rect.width, rect.height]
                .into_iter()
                .all(f32::is_finite)
                || rect.x < 0.
                || rect.y < 0.
                || rect.width <= 0.
                || rect.height <= 0.
                || rect.x + rect.width > 1.00001
                || rect.y + rect.height > 1.00001
            {
                bail!("Highlight rectangles must be finite and within the page.");
            }
        }
        grouped.entry(highlight.page).or_default().0.push(highlight);
    }
    for stroke in strokes {
        if !stroke.valid() || !pages.contains_key(&stroke.page) {
            bail!("A drawing stroke has invalid page coordinates, points, or width.");
        }
        grouped.entry(stroke.page).or_default().1.push(stroke);
    }
    for (page, (highlights, strokes)) in grouped {
        append_page(&mut incremental, pages[&page], &highlights, &strokes)?;
    }
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)
        .context("Could not prepare the export destination")?;
    incremental
        .save_to(&mut file)
        .context("Could not write the exported PDF")?;
    file.as_file()
        .sync_all()
        .context("Could not sync the exported PDF")?;
    file.persist(destination)
        .map_err(|error| error.error)
        .context("Could not replace the export destination")?;
    Ok(())
}

fn inherited(document: &Document, page: ObjectId, key: &[u8]) -> Result<Option<Object>> {
    let mut current = page;
    let mut visited = HashSet::new();
    for _ in 0..128 {
        if !visited.insert(current) {
            bail!("The PDF page tree contains a cycle.");
        }
        let dictionary = document.get_dictionary(current)?;
        if let Ok(value) = dictionary.get(key) {
            return Ok(Some(document.dereference(value)?.1.clone()));
        }
        match dictionary.get(b"Parent") {
            Ok(parent) => current = parent.as_reference()?,
            Err(_) => return Ok(None),
        }
    }
    bail!("The PDF page tree is too deep.");
}

fn bounds(value: &Object) -> Result<[f32; 4]> {
    let values = value.as_array()?;
    if values.len() != 4 {
        bail!("The PDF page has an invalid box.");
    }
    let coordinates: Vec<f32> = values
        .iter()
        .map(Object::as_float)
        .collect::<lopdf::Result<_>>()?;
    let [x0, y0, x1, y1] = [
        coordinates[0],
        coordinates[1],
        coordinates[2],
        coordinates[3],
    ];
    if !coordinates.into_iter().all(f32::is_finite) || x0 >= x1 || y0 >= y1 {
        bail!("The PDF page has an invalid box.");
    }
    Ok([x0, y0, x1, y1])
}

fn append_page(
    incremental: &mut IncrementalDocument,
    page: ObjectId,
    highlights: &[&PageHighlight],
    strokes: &[&PageStroke],
) -> Result<()> {
    let document = incremental.get_prev_documents();
    let media =
        bounds(&inherited(document, page, b"MediaBox")?.context("The PDF page has no MediaBox")?)?;
    let crop = inherited(document, page, b"CropBox")?
        .map(|value| bounds(&value))
        .transpose()?
        .unwrap_or(media);
    let crop = [
        crop[0].max(media[0]),
        crop[1].max(media[1]),
        crop[2].min(media[2]),
        crop[3].min(media[3]),
    ];
    if crop[0] >= crop[2] || crop[1] >= crop[3] {
        bail!("The PDF crop box does not intersect its media box.");
    }
    let rotation = inherited(document, page, b"Rotate")?
        .map(|value| value.as_i64())
        .transpose()?
        .unwrap_or(0)
        .rem_euclid(360);
    if rotation % 90 != 0 {
        bail!("The PDF uses an unsupported page rotation.");
    }
    let mut resources = inherited(document, page, b"Resources")?
        .map(|value| value.as_dict().cloned())
        .transpose()?
        .unwrap_or_default();
    let mut graphics = match resources.get(b"ExtGState") {
        Ok(value) => document.dereference(value)?.1.as_dict()?.clone(),
        Err(_) => Dictionary::new(),
    };
    let mut contents = match document.get_dictionary(page)?.get(b"Contents") {
        Ok(value) => match document.dereference(value)?.1 {
            Object::Array(values) => values.clone(),
            Object::Stream(_) => vec![value.clone()],
            _ => bail!("The PDF page has unsupported content references."),
        },
        Err(_) => Vec::new(),
    };
    let mut content = String::from("Q\n");
    for (index, highlight) in highlights.iter().enumerate() {
        let mut name = format!("CinnabarHighlight{}_{}", page.0, index);
        while graphics.has(name.as_bytes()) {
            name.push('_');
        }
        let [r, g, b, alpha] = highlight.color.to_be_bytes();
        graphics.set(
            name.as_bytes(),
            dictionary! {
                "Type" => "ExtGState",
                "BM" => "Multiply",
                "ca" => f32::from(alpha) / 255.,
                "CA" => f32::from(alpha) / 255.,
            },
        );
        content.push_str(&format!(
            "q /{name} gs {} {} {} rg\n",
            f32::from(r) / 255.,
            f32::from(g) / 255.,
            f32::from(b) / 255.
        ));
        for rect in &highlight.rects {
            let u = rect.x;
            let v = rect.y;
            let right = (u + rect.width).min(1.);
            let bottom = (v + rect.height).min(1.);
            for (index, (u, v)) in [(u, v), (right, v), (right, bottom), (u, bottom)]
                .into_iter()
                .enumerate()
            {
                let (x, y) = point(crop, rotation, u, v);
                content.push_str(&format!("{x} {y} {}\n", if index == 0 { "m" } else { "l" }));
            }
            content.push_str("h f\n");
        }
        content.push_str("Q\n");
    }
    for (index, stroke) in strokes
        .iter()
        .filter(|stroke| stroke.highlighter)
        .chain(strokes.iter().filter(|stroke| !stroke.highlighter))
        .enumerate()
    {
        let mut name = format!("CinnabarDrawing{}_{}", page.0, index);
        while graphics.has(name.as_bytes()) {
            name.push('_');
        }
        let [r, g, b, alpha] = stroke.color.to_be_bytes();
        graphics.set(
            name.as_bytes(),
            dictionary! {
                "Type" => "ExtGState",
                "BM" => if stroke.highlighter { "Multiply" } else { "Normal" },
                "ca" => f32::from(alpha) / 255.,
                "CA" => f32::from(alpha) / 255.,
            },
        );
        content.push_str(&format!(
            "q /{name} gs {} {} {} RG {} w 1 J 1 j\n",
            f32::from(r) / 255.,
            f32::from(g) / 255.,
            f32::from(b) / 255.,
            stroke.stroke_width,
        ));
        for (index, &(u, v)) in stroke.points.iter().enumerate() {
            let (x, y) = point(crop, rotation, u, v);
            content.push_str(&format!("{x} {y} {}\n", if index == 0 { "m" } else { "l" }));
        }
        if stroke.points.len() == 1 {
            let (x, y) = point(crop, rotation, stroke.points[0].0, stroke.points[0].1);
            content.push_str(&format!("{x} {y} l\n"));
        }
        content.push_str("S Q\n");
    }
    resources.set("ExtGState", graphics);
    let prefix = incremental
        .new_document
        .add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    contents.insert(0, prefix.into());
    let stream = incremental
        .new_document
        .add_object(Stream::new(dictionary! {}, content.into_bytes()));
    contents.push(stream.into());
    incremental.opt_clone_object_to_new_document(page)?;
    let page = incremental.new_document.get_dictionary_mut(page)?;
    page.set("Resources", resources);
    page.set("Contents", contents);
    Ok(())
}

fn point([x0, y0, x1, y1]: [f32; 4], rotation: i64, u: f32, v: f32) -> (f32, f32) {
    let w = x1 - x0;
    let h = y1 - y0;
    match rotation {
        90 => (x0 + v * w, y0 + u * h),
        180 => (x0 + (1. - u) * w, y0 + v * h),
        270 => (x0 + (1. - v) * w, y0 + (1. - u) * h),
        _ => (x0 + u * w, y0 + (1. - v) * h),
    }
}
