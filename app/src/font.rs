mod opentype;
mod outline;

use std::{collections::HashMap, sync::OnceLock};

use opentype::Face;
use outline::Outline;

const FONT: &[u8] = include_bytes!("../assets/NotoSansMonoCJKjp-Regular.otf");
pub const ATLAS_SIZE: usize = 1024;
pub const SDF_RANGE: f32 = 5.0;
pub(crate) const GLYPH_EM: f32 = 40.0;
const BORDER: i32 = SDF_RANGE as i32 + 1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct GlyphImage {
    pub bounds: [f32; 4],
    pub uv: [f32; 4],
    pub page: u32,
}

pub struct AtlasPage {
    pub pixels: Vec<u8>,
    pub generation: u32,
    cursor: [usize; 2],
    row_height: usize,
}

impl AtlasPage {
    fn new() -> Self {
        Self {
            pixels: vec![0; ATLAS_SIZE * ATLAS_SIZE],
            generation: 0,
            cursor: [0, 0],
            row_height: 0,
        }
    }

    fn place(&mut self, [width, height]: [usize; 2], pixels: &[u8]) -> Option<[usize; 2]> {
        let [mut x, mut y] = self.cursor;
        let mut row_height = self.row_height;
        if x + width > ATLAS_SIZE {
            x = 0;
            y += row_height;
            row_height = 0;
        }
        if y + height > ATLAS_SIZE {
            return None;
        }
        for (line, row) in pixels.chunks_exact(width).enumerate() {
            let start = (y + line) * ATLAS_SIZE + x;
            self.pixels[start..start + width].copy_from_slice(row);
        }
        self.cursor = [x + width, y];
        self.row_height = row_height.max(height);
        self.generation += 1;
        Some([x, y])
    }
}

pub(crate) struct Atlas {
    face: &'static Face<'static>,
    images: HashMap<usize, Option<GlyphImage>>,
    pub pages: Vec<AtlasPage>,
    pub generation: u32,
}

impl Atlas {
    pub fn new() -> Option<Self> {
        static FACE: OnceLock<Option<Face<'static>>> = OnceLock::new();
        Some(Self {
            face: FACE.get_or_init(|| Face::parse(FONT)).as_ref()?,
            images: HashMap::new(),
            pages: Vec::new(),
            generation: 0,
        })
    }

    fn glyph(&self, character: char) -> Option<usize> {
        self.face
            .glyph(character)
            .or_else(|| self.face.glyph('\u{fffd}'))
    }

    pub fn advance(&self, character: char) -> f32 {
        self.glyph(character)
            .and_then(|glyph| self.face.advance(glyph))
            .unwrap_or(0.0)
    }

    pub fn measure(&self, text: &str, size: f32) -> f32 {
        text.chars()
            .map(|character| self.advance(character) * size)
            .sum()
    }

    pub fn image(&mut self, character: char) -> Option<GlyphImage> {
        let glyph = self.glyph(character)?;
        if let Some(image) = self.images.get(&glyph) {
            return *image;
        }
        let image = self.rasterize(glyph);
        self.images.insert(glyph, image);
        image
    }

    fn rasterize(&mut self, glyph: usize) -> Option<GlyphImage> {
        let outline = self.face.outline(glyph, GLYPH_EM)?;
        let (bounds, size, pixels) = rasterize(&outline)?;
        let index = self.pages.len().saturating_sub(1);
        let (page, [left, top]) = match self
            .pages
            .last_mut()
            .and_then(|page| page.place(size, &pixels))
        {
            Some(position) => (index, position),
            None => {
                let mut page = AtlasPage::new();
                let position = page.place(size, &pixels)?;
                let index = self.pages.len();
                self.pages.push(page);
                (index, position)
            }
        };
        self.generation += 1;
        let [width, height] = size;
        Some(GlyphImage {
            bounds: bounds.map(|v| v as f32 / GLYPH_EM),
            uv: [left, top, left + width, top + height].map(|v| v as f32 / ATLAS_SIZE as f32),
            page: page as u32,
        })
    }
}

fn rasterize(outline: &Outline) -> Option<([i32; 4], [usize; 2], Vec<u8>)> {
    let &[first, _] = outline.first()?;
    let mut bounds = [first[0], first[1], first[0], first[1]];
    for &[x, y] in outline.iter().flatten() {
        bounds[0] = bounds[0].min(x);
        bounds[1] = bounds[1].min(y);
        bounds[2] = bounds[2].max(x);
        bounds[3] = bounds[3].max(y);
    }
    let [left, top, right, bottom] = [
        bounds[0].floor() as i32 - BORDER,
        bounds[1].floor() as i32 - BORDER,
        bounds[2].ceil() as i32 + BORDER,
        bounds[3].ceil() as i32 + BORDER,
    ];
    let width = usize::try_from(right - left).ok()?;
    let height = usize::try_from(bottom - top).ok()?;
    if width > ATLAS_SIZE || height > ATLAS_SIZE {
        return None;
    }

    let mut distances = vec![SDF_RANGE * SDF_RANGE; width * height];
    let mut crossings = vec![0_i16; width * height];
    let origin = [left as f32 + 0.5, top as f32 + 0.5];

    for &[[x0, y0], [x1, y1]] in outline {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let squared = dx * dx + dy * dy;
        let [x0, x1] = [x0 - origin[0], x1 - origin[0]];
        let [y0, y1] = [y0 - origin[1], y1 - origin[1]];

        // Mark crossings in half-open scanline intervals so shared endpoints count once.
        if dy != 0.0 {
            let sign = if dy > 0.0 { 1 } else { -1 };
            for y in bounded(y0.min(y1).ceil(), y0.max(y1).ceil(), height) {
                let x = (dx * (y as f32 - y0) / dy + x0).ceil() as usize;
                if x < width {
                    crossings[y * width + x] += sign;
                }
            }
        }

        // Outside this box the sample's distance is already saturated.
        let xs = bounded(
            (x0.min(x1) - SDF_RANGE).ceil(),
            (x0.max(x1) + SDF_RANGE).floor() + 1.0,
            width,
        );
        for y in bounded(
            (y0.min(y1) - SDF_RANGE).ceil(),
            (y0.max(y1) + SDF_RANGE).floor() + 1.0,
            height,
        ) {
            let py = y as f32 - y0;
            for x in xs.clone() {
                let px = x as f32 - x0;
                let t = ((px * dx + py * dy) / squared).clamp(0.0, 1.0);
                let distance = (px - dx * t).powi(2) + (py - dy * t).powi(2);
                let cell = &mut distances[y * width + x];
                *cell = cell.min(distance);
            }
        }
    }

    let mut pixels = Vec::with_capacity(width * height);
    for (row, distance) in crossings
        .chunks_exact(width)
        .zip(distances.chunks_exact(width))
    {
        let mut winding = 0;
        for (&crossing, &distance) in row.iter().zip(distance) {
            winding += crossing;
            let sign = if winding == 0 { -1.0 } else { 1.0 };
            let encoded = 0.5 + sign * distance.sqrt() / (2.0 * SDF_RANGE);
            pixels.push((encoded * 255.0).round() as u8);
        }
    }
    Some(([left, top, right, bottom], [width, height], pixels))
}

fn bounded(start: f32, end: f32, limit: usize) -> std::ops::Range<usize> {
    (start as usize).min(limit)..(end as usize).min(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_font_produces_distinct_japanese_and_latin_distance_fields_on_demand() {
        let mut atlas = Atlas::new().unwrap();
        assert!(atlas.pages.is_empty());
        assert_eq!(atlas.advance('W'), 0.5);
        assert_eq!(atlas.advance('i'), 0.5);
        assert_eq!(atlas.advance('語'), 1.0);
        assert!(atlas.image(' ').is_none());
        assert_eq!(atlas.generation, 0);

        let mut signatures = Vec::new();
        for c in [
            'A', 'O', 'i', 'W', '日', '本', '語', '剣', 'あ', 'ア', '、', '𠮷',
        ] {
            let glyph = atlas
                .image(c)
                .unwrap_or_else(|| panic!("Missing outline for {c}"));
            let [left, top, right, bottom] = glyph.uv.map(|v| (v * ATLAS_SIZE as f32) as usize);
            let page = &atlas.pages[glyph.page as usize];
            let pixels: Vec<_> = (top..bottom)
                .flat_map(|y| &page.pixels[y * ATLAS_SIZE + left..y * ATLAS_SIZE + right])
                .copied()
                .collect();
            assert!(pixels.contains(&0), "{c}");
            assert!(pixels.iter().any(|&pixel| pixel > 127), "{c}");
            assert!(pixels.iter().any(|&pixel| (1..127).contains(&pixel)), "{c}");
            if c == 'O' {
                let width = right - left;
                assert!(pixels[((bottom - top) / 2) * width + width / 2] < 127);
            }
            assert!(!signatures.contains(&pixels), "{c}");
            signatures.push(pixels);
        }
        assert_eq!(atlas.generation, 12);
        assert!(atlas.image('語').is_some());
        assert_eq!(atlas.generation, 12);
    }

    #[test]
    fn embedded_charstrings_decode_for_all_mapped_glyphs() {
        let atlas = Atlas::new().unwrap();
        let mut decoded = std::collections::HashSet::new();
        for range in atlas.face.cmap_ranges() {
            for codepoint in range {
                let character = char::from_u32(codepoint).unwrap();
                let glyph = atlas.face.glyph(character).unwrap();
                if decoded.insert(glyph) {
                    assert!(
                        atlas.face.outline(glyph, GLYPH_EM).is_some(),
                        "U+{codepoint:04X}"
                    );
                }
            }
        }
    }
}
