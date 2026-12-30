//! A small image as text, the form an agent reads and writes: a palette, a
//! `---` line, then one character per pixel, `.` being transparent.
//!
//! ```text
//! # a comment
//! o = #2a1d2e  outline
//! r = #c2304a  ruby
//! ---
//! .oo.
//! orro
//! .oo.
//! ```
//!
//! The format comes from <https://github.com/junyudev/pixel-art> (MIT).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use crate::error::{Context as _, Error, Result};

const TRANSPARENT: [u8; 4] = [0; 4];
/// The line between the palette and the grid.
const SEPARATOR: &str = "---";
/// The keys given to colors when an image becomes text, in order.
const KEYS: &str =
    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!$%&*+/:;<>?@^_~|(){}[]";
/// The longest side of an enlarged image, for an image that is smaller.
const ENLARGED: u32 = 384;
const PAD: u32 = 8;

/// An image, its pixels in RGBA, row by row. A pixel of alpha 0 is
/// [`TRANSPARENT`], whatever color the file gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprite {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
}

impl Sprite {
    fn filled(width: u32, height: u32, color: [u8; 4]) -> Self {
        Self {
            width,
            height,
            pixels: vec![color; width as usize * height as usize],
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn get(&self, x: u32, y: u32) -> [u8; 4] {
        self.pixels[y as usize * self.width as usize + x as usize]
    }

    /// The sprite in the bytes of a file, a PNG or a sprite text.
    pub fn read(bytes: &[u8], file: &str) -> Result<Self> {
        if bytes.starts_with(b"\x89PNG") {
            return Self::from_png(bytes, file);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| {
            Error::usage(
                format!("{file} is neither a PNG nor a sprite text"),
                "give a PNG, or a text with a palette, a `---` line and one character per pixel",
            )
        })?;
        Self::from_text(text, file)
    }

    /// Reads a PNG of any color type. `file` names it in errors.
    pub fn from_png(bytes: &[u8], file: &str) -> Result<Self> {
        let reading = || format!("reading the PNG {file}");
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().context(reading())?;
        let size = reader.output_buffer_size().ok_or_else(|| {
            Error::usage(
                format!("{file} is too large"),
                "give a PNG of the texture's size",
            )
        })?;
        let mut data = vec![0; size];
        let info = reader.next_frame(&mut data).context(reading())?;
        let pixels = data[..info.buffer_size()]
            .chunks_exact(info.color_type.samples())
            .map(|p| match *p {
                [v] => [v, v, v, 255],
                [v, a] => [v, v, v, a],
                [r, g, b] => [r, g, b, 255],
                [r, g, b, a] => [r, g, b, a],
                _ => TRANSPARENT,
            })
            .map(|p| if p[3] == 0 { TRANSPARENT } else { p })
            .collect();
        Ok(Self {
            width: info.width,
            height: info.height,
            pixels,
        })
    }

    pub fn to_png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().context("writing a PNG")?;
        writer
            .write_image_data(self.pixels.as_flattened())
            .context("writing a PNG")?;
        writer.finish().context("writing a PNG")?;
        Ok(out)
    }

    /// Parses a sprite text. `file` names it in errors.
    pub fn from_text(text: &str, file: &str) -> Result<Self> {
        let at = |line: usize| format!("{file}, line {}", line + 1);
        let mut lines = text.lines().map(str::trim_end).enumerate();
        let mut palette = BTreeMap::new();
        loop {
            let Some((n, line)) = lines.next() else {
                return Err(Error::usage(
                    format!("{file} has no `{SEPARATOR}` line"),
                    "put the palette above a `---` line and the pixels below it",
                ));
            };
            if line == SEPARATOR {
                break;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, color) = palette_line(line).ok_or_else(|| {
                Error::usage(
                    format!("{}: `{line}` is not a palette line", at(n)),
                    "write `r = #c2304a  note`: one character, `=`, a color; `.` and `#` are not keys",
                )
            })?;
            if palette.insert(key, color).is_some() {
                return Err(Error::usage(
                    format!("{}: `{key}` is defined twice", at(n)),
                    "give each color its own key",
                ));
            }
        }
        let mut rows: Vec<(usize, &str)> = lines.collect();
        while rows.last().is_some_and(|(_, row)| row.is_empty()) {
            rows.pop();
        }
        let Some(&(first, row)) = rows.first() else {
            return Err(Error::usage(
                format!("{file} has no pixels below its `{SEPARATOR}` line"),
                "write one line per row of pixels, one character per pixel",
            ));
        };
        let width = row.chars().count();
        let mut pixels = Vec::with_capacity(width * rows.len());
        for &(n, row) in &rows {
            let count = row.chars().count();
            if count != width {
                return Err(Error::usage(
                    format!(
                        "{}: the row has {count} pixels, the first row (line {}) has {width}",
                        at(n),
                        first + 1
                    ),
                    "give every row the same number of characters, `.` for a transparent pixel",
                ));
            }
            for (x, key) in row.chars().enumerate() {
                pixels.push(match key {
                    '.' => TRANSPARENT,
                    _ => *palette.get(&key).ok_or_else(|| {
                        Error::usage(
                            format!(
                                "{}: `{key}`, character {}, is not in the palette",
                                at(n),
                                x + 1
                            ),
                            format!("add `{key} = #rrggbb` above the `{SEPARATOR}` line, or use another key"),
                        )
                    })?,
                });
            }
        }
        Ok(Self {
            width: width as u32,
            height: rows.len() as u32,
            pixels,
        })
    }

    /// The sprite as text, its palette from dark to light; `None` when it
    /// has more colors than there are keys.
    pub fn to_text(&self) -> Option<String> {
        let mut colors: Vec<_> = self.colors().into_iter().collect();
        colors.sort_by_key(|c| (c[..3].iter().map(|&v| u32::from(v)).sum::<u32>(), *c));
        if colors.len() > KEYS.len() {
            return None;
        }
        let keys: BTreeMap<_, _> = colors.iter().copied().zip(KEYS.chars()).collect();
        let mut out = String::new();
        for color in &colors {
            let [r, g, b, a] = *color;
            out.push_str(&format!("{} = #{r:02x}{g:02x}{b:02x}", keys[color]));
            if a != 255 {
                out.push_str(&format!("{a:02x}"));
            }
            out.push('\n');
        }
        out.push_str(SEPARATOR);
        out.push('\n');
        for row in self.pixels.chunks(self.width as usize) {
            out.extend(row.iter().map(|p| keys.get(p).copied().unwrap_or('.')));
            out.push('\n');
        }
        Some(out)
    }

    /// The colors of the pixels that are not transparent.
    pub fn colors(&self) -> BTreeSet<[u8; 4]> {
        self.pixels.iter().copied().filter(|p| p[3] != 0).collect()
    }

    /// How many pixels are neither opaque nor transparent, and where the
    /// first one is, `None` when there are none.
    pub fn semi_transparent(&self) -> Option<String> {
        let soft = |p: &[u8; 4]| p[3] != 0 && p[3] != 255;
        let first = self.pixels.iter().position(soft)?;
        let count = self.pixels.iter().filter(|p| soft(p)).count();
        let width = self.width as usize;
        Some(format!(
            "{count} semi-transparent pixel(s), the first at x={}, y={} (from 0, top left)",
            first % width,
            first / width
        ))
    }

    /// An image to look at. On top, the sprite enlarged on a checkerboard,
    /// one square per pixel, and when `tiled` a 3x3 tiling at its right.
    /// Below, the sprite at its size and twice it, on light and on dark, then
    /// its silhouette when it has transparent pixels.
    pub fn enlarged(&self, tiled: bool) -> Sprite {
        const GROUND: [u8; 4] = [40, 38, 46, 255];
        const LIGHT: [u8; 4] = [232, 224, 208, 255];
        const DARK: [u8; 4] = [26, 24, 30, 255];
        const CHECK: [[u8; 4]; 2] = [[70, 66, 78, 255], [58, 54, 66, 255]];

        let (w, h) = self.size();
        // A multiple of 3, so that the tiling is as high as the sprite.
        let scale = (ENLARGED / w.max(h)).max(3) / 3 * 3;
        let mut board = Sprite::filled(w, h, CHECK[0]);
        for (i, pixel) in board.pixels.iter_mut().enumerate() {
            let i = i as u32;
            *pixel = CHECK[((i % w + i / w) % 2) as usize];
        }
        let mut silhouette = self.clone();
        for pixel in silhouette.pixels.iter_mut().filter(|p| p[3] != 0) {
            *pixel = DARK;
        }
        let light = Sprite::filled(w, h, LIGHT);
        let dark = Sprite::filled(w, h, DARK);
        // Each sprite over its ground, at a scale.
        let mut small = vec![
            (self, &light, 1),
            (self, &dark, 1),
            (self, &light, 2),
            (self, &dark, 2),
        ];
        if self.pixels.contains(&TRANSPARENT) {
            small.push((&silhouette, &light, 2));
        }

        let big = w * scale;
        let top = PAD + big + if tiled { PAD + big } else { 0 } + PAD;
        let bottom = PAD + small.iter().map(|(_, _, s)| w * s + PAD).sum::<u32>();
        let mut out = Sprite::filled(top.max(bottom), h * scale + 2 * h + 3 * PAD, GROUND);
        out.paint(&board, PAD, PAD, scale);
        out.paint(self, PAD, PAD, scale);
        if tiled {
            let (left, step) = (2 * PAD + big, scale / 3);
            for i in 0..9 {
                let (x, y) = (left + i % 3 * w * step, PAD + i / 3 * h * step);
                out.paint(self, x, y, step);
            }
        }
        let (mut x, y) = (PAD, h * scale + 2 * PAD);
        for (sprite, ground, scale) in small {
            out.paint(ground, x, y, scale);
            out.paint(sprite, x, y, scale);
            x += w * scale + PAD;
        }
        out
    }

    /// Paints `sprite`, each pixel a square of `scale`, its top left corner
    /// at `left`, `top`.
    fn paint(&mut self, sprite: &Sprite, left: u32, top: u32, scale: u32) {
        for y in 0..sprite.height * scale {
            for x in 0..sprite.width * scale {
                let [r, g, b, a] = sprite.get(x / scale, y / scale);
                let at = (top + y) as usize * self.width as usize + (left + x) as usize;
                let under = &mut self.pixels[at];
                for (under, over) in under.iter_mut().zip([r, g, b]) {
                    let mixed =
                        u32::from(over) * u32::from(a) + u32::from(*under) * (255 - u32::from(a));
                    *under = (mixed / 255) as u8;
                }
            }
        }
    }
}

/// The key and the color of `r = #c2304a  note`, or `None` for another line.
fn palette_line(line: &str) -> Option<(char, [u8; 4])> {
    let mut chars = line.trim_start().chars();
    let key = chars.next().filter(|&k| k != '.')?;
    let rest = chars.as_str().trim_start().strip_prefix('=')?.trim_start();
    let hex = rest.split_whitespace().next()?.strip_prefix('#')?;
    if !hex.is_ascii() || !(hex.len() == 6 || hex.len() == 8) {
        return None;
    }
    let mut color = [255; 4];
    for (i, channel) in color.iter_mut().take(hex.len() / 2).enumerate() {
        *channel = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some((key, if color[3] == 0 { TRANSPARENT } else { color }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    const RUBY: &str =
        "# a ruby\no = #2a1d2e  outline, not black\nr = #c2304a\n---\n.oo.\norro\n.oo.\n";

    #[test]
    fn text_and_png_carry_the_same_pixels() {
        let ruby = Sprite::from_text(RUBY, "ruby.txt").unwrap();
        assert_eq!(ruby.size(), (4, 3));
        assert_eq!(ruby.get(0, 0), TRANSPARENT);
        assert_eq!(ruby.get(1, 1), [0xc2, 0x30, 0x4a, 255]);
        let png = ruby.to_png().unwrap();
        assert_eq!(Sprite::read(&png, "ruby.png").unwrap(), ruby);
        let text = ruby.to_text().unwrap();
        assert_eq!(text, "a = #2a1d2e\nb = #c2304a\n---\n.aa.\nabba\n.aa.\n");
        assert_eq!(Sprite::read(text.as_bytes(), "ruby.txt").unwrap(), ruby);
    }

    /// The vanilla textures use every color type.
    #[test]
    fn a_png_of_any_color_type_is_read() {
        let encode = |color, depth, palette: Option<&[u8]>, trns: Option<&[u8]>, data: &[u8]| {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, 2, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if let Some(palette) = palette {
                encoder.set_palette(palette.to_vec());
            }
            if let Some(trns) = trns {
                encoder.set_trns(trns.to_vec());
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
            writer.finish().unwrap();
            Sprite::from_png(&out, "t.png").unwrap().pixels
        };
        use png::{BitDepth, ColorType};
        assert_eq!(
            encode(
                ColorType::Indexed,
                BitDepth::Four,
                Some(&[1, 2, 3, 4, 5, 6]),
                Some(&[0]),
                &[0x01]
            ),
            [TRANSPARENT, [4, 5, 6, 255]]
        );
        assert_eq!(
            encode(ColorType::Grayscale, BitDepth::One, None, None, &[0x40]),
            [[0, 0, 0, 255], [255, 255, 255, 255]]
        );
        assert_eq!(
            encode(
                ColorType::GrayscaleAlpha,
                BitDepth::Eight,
                None,
                None,
                &[9, 0, 9, 128]
            ),
            [TRANSPARENT, [9, 9, 9, 128]]
        );
        assert_eq!(
            encode(
                ColorType::Rgb,
                BitDepth::Eight,
                None,
                None,
                &[1, 2, 3, 4, 5, 6]
            ),
            [[1, 2, 3, 255], [4, 5, 6, 255]]
        );
    }

    #[test]
    fn a_faulty_text_is_refused_with_its_place() {
        for (text, message) in [
            ("a = #000000\n", "t.txt has no `---` line"),
            ("a = #000000\n---\n\n", "t.txt has no pixels"),
            ("a #000000\n---\na\n", "t.txt, line 1: `a #000000` is not"),
            ("a = #0000\n---\na\n", "t.txt, line 1: "),
            (". = #000000\n---\n.\n", "t.txt, line 1: "),
            (
                "a = #000000\na = #ffffff\n---\na\n",
                "t.txt, line 2: `a` is defined twice",
            ),
            (
                "a = #000000\n---\naa\naaa\n",
                "t.txt, line 4: the row has 3 pixels, the first row (line 3) has 2",
            ),
            (
                "a = #000000\n---\naa\n\naa\n",
                "t.txt, line 4: the row has 0 pixels",
            ),
            (
                "a = #000000\n---\naa\nab\n",
                "t.txt, line 4: `b`, character 2, is not in the palette",
            ),
        ] {
            let err = Sprite::from_text(text, "t.txt").unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Usage, "{text}");
            assert!(err.to_string().contains(message), "{text}: {err}");
        }
        let err = Sprite::read(&[0xff, 0xfe], "t.bin").unwrap_err();
        assert!(err.to_string().contains("neither a PNG nor"), "{err}");
    }

    #[test]
    fn semi_transparent_pixels_are_counted_and_placed() {
        assert_eq!(
            Sprite::from_text(RUBY, "t").unwrap().semi_transparent(),
            None
        );
        let glass = "g = #ffffff80\nz = #12345600\n---\nz..\n.gg\n";
        let found = Sprite::from_text(glass, "t").unwrap().semi_transparent();
        assert_eq!(
            found.as_deref(),
            Some("2 semi-transparent pixel(s), the first at x=1, y=1 (from 0, top left)")
        );
    }

    #[test]
    fn an_image_of_too_many_colors_has_no_text() {
        let mut sprite = Sprite::filled(KEYS.len() as u32 + 1, 1, [0, 0, 0, 255]);
        for (i, p) in sprite.pixels.iter_mut().enumerate() {
            p[0] = i as u8;
        }
        assert_eq!(sprite.to_text(), None);
        sprite.pixels[0] = TRANSPARENT;
        let text = sprite.to_text().unwrap();
        assert_eq!(Sprite::from_text(&text, "t").unwrap(), sprite);
    }

    #[test]
    fn the_enlarged_image_shows_each_pixel_and_the_tiling() {
        let mut block = Sprite::filled(16, 16, [10, 20, 30, 255]);
        block.pixels[0] = [200, 0, 0, 255];
        let plain = block.enlarged(false);
        assert_eq!(plain.size(), (384 + 2 * PAD, 384 + 32 + 3 * PAD));
        let tiled = block.enlarged(true);
        assert_eq!(tiled.size(), (2 * 384 + 3 * PAD, 384 + 32 + 3 * PAD));
        // The first pixel, 24 wide enlarged and 8 wide in each tile.
        let red = [200, 0, 0, 255];
        assert_eq!(tiled.get(PAD + 23, PAD + 23), red);
        assert_eq!(tiled.get(PAD + 24, PAD), [10, 20, 30, 255]);
        for (x, y) in [(0, 0), (1, 0), (2, 2)] {
            let left = 2 * PAD + 384 + x * 128;
            assert_eq!(tiled.get(left, PAD + y * 128), red);
            assert_eq!(tiled.get(left + 8, PAD + y * 128), [10, 20, 30, 255]);
        }
        // Wider than the enlarged size: still enlarged, still in bounds.
        let wide = Sprite::filled(512, 2, red).enlarged(true);
        assert_eq!(wide.get(PAD + 512 * 3 - 1, PAD + 5), red);
    }
}
