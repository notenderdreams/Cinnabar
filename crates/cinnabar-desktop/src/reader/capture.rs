use super::*;
use std::io::Cursor;

fn encode_png(frame: image::Frame, region: Option<SelectionBounds>) -> Result<Vec<u8>, String> {
    let mut pixels = frame.into_buffer();
    if let Some(rect) = region {
        if ![rect.x, rect.y, rect.width, rect.height]
            .into_iter()
            .all(f32::is_finite)
            || rect.width <= 0.
            || rect.height <= 0.
        {
            return Err("The selected region is invalid.".into());
        }
        let width = pixels.width() as f32;
        let height = pixels.height() as f32;
        let left = (rect.x.clamp(0., 1.) * width).floor() as u32;
        let top = (rect.y.clamp(0., 1.) * height).floor() as u32;
        let right = ((rect.x + rect.width).clamp(0., 1.) * width).ceil() as u32;
        let bottom = ((rect.y + rect.height).clamp(0., 1.) * height).ceil() as u32;
        if right <= left || bottom <= top {
            return Err("The selected region is outside the page.".into());
        }
        pixels =
            image::imageops::crop_imm(&pixels, left, top, right - left, bottom - top).to_image();
    }
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let mut output = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(pixels)
        .write_to(&mut output, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(output.into_inner())
}

impl Reader {
    pub(super) fn copy_snip(
        &mut self,
        page: usize,
        region: SelectionBounds,
        cx: &mut Context<Self>,
    ) {
        match self.capture_region(page, region, cx) {
            Ok(work) => self.finish_image_copy(work, "snip", cx),
            Err(error) => {
                self.error = Some(format!("Could not copy snip: {error}"));
                cx.notify();
            }
        }
    }

    pub(super) fn capture_region(
        &self,
        page: usize,
        region: SelectionBounds,
        cx: &Context<Self>,
    ) -> Result<Task<Result<Vec<u8>, String>>, String> {
        let Some(base) = self
            .renders
            .get(&page)
            .and_then(|render| render.image.clone())
        else {
            return Err("The page image is not ready.".into());
        };
        let mut highlights = self.highlights.get(&page).cloned().unwrap_or_default();
        if let Some(preview) = self.pending_area.filter(|preview| preview.page == page) {
            highlights.push((vec![preview.rect], preview.color));
        }
        let mut strokes = self.strokes.get(&page).cloned().unwrap_or_default();
        strokes.extend(
            self.pending_strokes
                .iter()
                .filter(|stroke| stroke.page as usize == page)
                .map(drawing::page_stroke),
        );
        let page_width = self.dimensions[page - 1].0;
        let inverted = matches!(
            self.reading_filter.theme,
            pdf::ReadingTheme::Invert
                | pdf::ReadingTheme::Oled
                | pdf::ReadingTheme::Nord
                | pdf::ReadingTheme::Matrix
        );
        Ok(cx.background_executor().spawn(async move {
            let bytes = base.as_bytes(0).ok_or("The page image is unavailable.")?;
            let size = base.size(0);
            let blend = if inverted {
                pdf::screen_highlights
            } else {
                pdf::multiply_highlights
            };
            let frame = blend(
                bytes.to_vec(),
                size.width.into(),
                size.height.into(),
                &highlights,
            )
            .ok_or("The page image could not be composited.")?;
            let frame = if strokes.is_empty() {
                frame
            } else {
                pdf::composite_strokes(
                    frame.into_buffer().into_raw(),
                    size.width.into(),
                    size.height.into(),
                    page_width,
                    &strokes,
                    inverted,
                )
                .ok_or("The drawing strokes could not be composited.")?
            };
            encode_png(frame, Some(region))
        }))
    }

    pub(super) fn copy_page_image(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let page = self.page;
        let work = cx
            .background_executor()
            .spawn(async move { encode_png(Document::render_file(&path, page, 1600)?, None) });
        self.finish_image_copy(work, "page image", cx);
    }

    fn finish_image_copy(
        &mut self,
        work: Task<Result<Vec<u8>, String>>,
        description: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.copy_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.copy_task = None;
                match result {
                    Ok(bytes) => cx.write_to_clipboard(ClipboardItem::new_image(
                        &Image::from_bytes(ImageFormat::Png, bytes),
                    )),
                    Err(error) => {
                        this.error = Some(format!("Could not copy {description}: {error}"))
                    }
                }
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::encode_png;
    use cinnabar_pdf::SelectionBounds;

    #[test]
    fn crops_clips_and_converts_bgra_to_rgba_without_changing_the_source() {
        let pixels =
            image::RgbaImage::from_fn(4, 3, |x, y| image::Rgba([x as u8, y as u8, 200, 255]));
        let frame = image::Frame::new(pixels);
        let bytes = encode_png(
            frame.clone(),
            Some(SelectionBounds {
                x: 0.5,
                y: 0.5,
                width: 1.,
                height: 1.,
            }),
        )
        .unwrap();
        let crop = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(crop.dimensions(), (2, 2));
        assert_eq!(crop.get_pixel(0, 0).0, [200, 1, 2, 255]);
        assert_eq!(crop.get_pixel(1, 1).0, [200, 2, 3, 255]);
        assert_eq!(frame.buffer().get_pixel(2, 1).0, [2, 1, 200, 255]);
        let full = image::load_from_memory(&encode_png(frame, None).unwrap()).unwrap();
        assert_eq!((full.width(), full.height()), (4, 3));
    }

    #[test]
    fn rejects_empty_nonfinite_and_off_page_regions() {
        for (x, width) in [
            (0., 0.),
            (0., -1.),
            (f32::NAN, 1.),
            (0., f32::INFINITY),
            (2., 1.),
        ] {
            assert!(
                encode_png(
                    image::Frame::new(image::RgbaImage::new(2, 2)),
                    Some(SelectionBounds {
                        x,
                        y: 0.,
                        width,
                        height: 1.,
                    })
                )
                .is_err()
            );
        }
    }
}
