#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadingTheme {
    #[default]
    Default,
    Invert,
    Oled,
    Sepia,
    Nord,
    Matrix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadingFilter {
    pub theme: ReadingTheme,
    pub brightness: u16,
    pub contrast: u16,
    pub grayscale: u16,
}

impl Default for ReadingFilter {
    fn default() -> Self {
        Self {
            theme: ReadingTheme::Default,
            brightness: 100,
            contrast: 100,
            grayscale: 0,
        }
    }
}

enum Operation {
    Invert(f32),
    Brightness(f32),
    Contrast(f32),
    Matrix([[f32; 3]; 3]),
}

pub fn apply_reading_filter(pixels: &mut [u8], filter: ReadingFilter) -> Result<(), String> {
    if !pixels.len().is_multiple_of(4)
        || !(50..=150).contains(&filter.brightness)
        || !(50..=150).contains(&filter.contrast)
        || filter.grayscale > 100
    {
        return Err("Invalid BGRA pixels or reading filter settings.".into());
    }
    if filter == ReadingFilter::default() {
        return Ok(());
    }
    let mut operations = match filter.theme {
        ReadingTheme::Default => Vec::new(),
        ReadingTheme::Invert => vec![
            Operation::Invert(0.92),
            hue_rotate(180.),
            Operation::Contrast(0.95),
            Operation::Brightness(0.95),
        ],
        ReadingTheme::Oled => vec![
            Operation::Invert(1.),
            Operation::Contrast(1.15),
            Operation::Brightness(0.88),
        ],
        ReadingTheme::Sepia => vec![
            sepia(0.55),
            Operation::Contrast(0.92),
            Operation::Brightness(0.96),
            hue_rotate(-15.),
        ],
        ReadingTheme::Nord => vec![
            Operation::Invert(0.9),
            hue_rotate(190.),
            Operation::Contrast(0.9),
            Operation::Brightness(0.85),
            saturate(1.2),
        ],
        ReadingTheme::Matrix => vec![
            Operation::Invert(0.95),
            hue_rotate(90.),
            Operation::Contrast(1.1),
            Operation::Brightness(0.85),
            saturate(1.4),
        ],
    };
    if filter.brightness != 100 {
        operations.push(Operation::Brightness(f32::from(filter.brightness) / 100.));
    }
    if filter.contrast != 100 {
        operations.push(Operation::Contrast(f32::from(filter.contrast) / 100.));
    }
    if filter.grayscale != 0 {
        operations.push(grayscale(f32::from(filter.grayscale) / 100.));
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let mut color = [
            f32::from(pixel[2]) / 255.,
            f32::from(pixel[1]) / 255.,
            f32::from(pixel[0]) / 255.,
        ];
        for operation in &operations {
            color = match operation {
                Operation::Invert(amount) => {
                    color.map(|channel| amount + (1. - 2. * amount) * channel)
                }
                Operation::Brightness(amount) => color.map(|channel| channel * amount),
                Operation::Contrast(amount) => color.map(|channel| (channel - 0.5) * amount + 0.5),
                Operation::Matrix(matrix) => {
                    matrix.map(|row| row[0] * color[0] + row[1] * color[1] + row[2] * color[2])
                }
            }
            .map(|channel| channel.clamp(0., 1.));
        }
        pixel[0] = (color[2] * 255.).round() as u8;
        pixel[1] = (color[1] * 255.).round() as u8;
        pixel[2] = (color[0] * 255.).round() as u8;
    }
    Ok(())
}

fn hue_rotate(degrees: f32) -> Operation {
    let (s, c) = degrees.to_radians().sin_cos();
    Operation::Matrix([
        [
            0.213 + c * 0.787 - s * 0.213,
            0.715 - c * 0.715 - s * 0.715,
            0.072 - c * 0.072 + s * 0.928,
        ],
        [
            0.213 - c * 0.213 + s * 0.143,
            0.715 + c * 0.285 + s * 0.140,
            0.072 - c * 0.072 - s * 0.283,
        ],
        [
            0.213 - c * 0.213 - s * 0.787,
            0.715 - c * 0.715 + s * 0.715,
            0.072 + c * 0.928 + s * 0.072,
        ],
    ])
}

fn saturate(amount: f32) -> Operation {
    Operation::Matrix([
        [
            0.213 + 0.787 * amount,
            0.715 - 0.715 * amount,
            0.072 - 0.072 * amount,
        ],
        [
            0.213 - 0.213 * amount,
            0.715 + 0.285 * amount,
            0.072 - 0.072 * amount,
        ],
        [
            0.213 - 0.213 * amount,
            0.715 - 0.715 * amount,
            0.072 + 0.928 * amount,
        ],
    ])
}

fn grayscale(amount: f32) -> Operation {
    Operation::Matrix([
        [1. - 0.7874 * amount, 0.7152 * amount, 0.0722 * amount],
        [0.2126 * amount, 1. - 0.2848 * amount, 0.0722 * amount],
        [0.2126 * amount, 0.7152 * amount, 1. - 0.9278 * amount],
    ])
}

fn sepia(amount: f32) -> Operation {
    Operation::Matrix([
        [1. - 0.607 * amount, 0.769 * amount, 0.189 * amount],
        [0.349 * amount, 1. - 0.314 * amount, 0.168 * amount],
        [0.272 * amount, 0.534 * amount, 1. - 0.869 * amount],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_filter_is_identity_and_all_filters_preserve_alpha() {
        let original = [10, 20, 200, 37, 255, 255, 255, 255];
        let mut pixels = original;
        apply_reading_filter(&mut pixels, ReadingFilter::default()).unwrap();
        assert_eq!(pixels, original);
        for theme in [
            ReadingTheme::Default,
            ReadingTheme::Invert,
            ReadingTheme::Oled,
            ReadingTheme::Sepia,
            ReadingTheme::Nord,
            ReadingTheme::Matrix,
        ] {
            let mut pixels = original;
            apply_reading_filter(
                &mut pixels,
                ReadingFilter {
                    theme,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(pixels[3], 37);
            assert_eq!(pixels[7], 255);
        }
    }

    #[test]
    fn inverted_theme_paper_and_ink_match_css_presets() {
        for (theme, paper, ink) in [
            (ReadingTheme::Invert, 24, 218),
            (ReadingTheme::Oled, 0, 224),
            (ReadingTheme::Nord, 30, 186),
            (ReadingTheme::Matrix, 1, 216),
        ] {
            let mut pixels = [255, 255, 255, 255, 0, 0, 0, 255];
            apply_reading_filter(
                &mut pixels,
                ReadingFilter {
                    theme,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(&pixels[..3], &[paper; 3], "paper for {theme:?}");
            assert_eq!(&pixels[4..7], &[ink; 3], "ink for {theme:?}");
        }
    }

    #[test]
    fn custom_adjustments_follow_theme_and_keep_bgra_channel_order() {
        let mut pixels = [0, 0, 255, 255];
        apply_reading_filter(
            &mut pixels,
            ReadingFilter {
                grayscale: 100,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(pixels, [54, 54, 54, 255]);
        let mut pixels = [100, 100, 100, 255];
        apply_reading_filter(
            &mut pixels,
            ReadingFilter {
                brightness: 50,
                contrast: 150,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(pixels, [11, 11, 11, 255]);
    }

    #[test]
    fn malformed_pixels_and_settings_fail_without_mutation() {
        let mut invalid = [1, 2, 3];
        assert!(apply_reading_filter(&mut invalid, ReadingFilter::default()).is_err());
        assert_eq!(invalid, [1, 2, 3]);
        let mut pixel = [1, 2, 3, 255];
        assert!(
            apply_reading_filter(
                &mut pixel,
                ReadingFilter {
                    brightness: 0,
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(pixel, [1, 2, 3, 255]);
    }
}
