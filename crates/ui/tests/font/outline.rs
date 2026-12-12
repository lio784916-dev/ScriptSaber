use super::*;

#[test]
fn bundled_font_outlines_all_mapped_glyphs() {
    let atlas = Atlas::new().unwrap();
    let mut decoded = std::collections::HashSet::new();
    let scale = GLYPH_EM / f32::from(atlas.face.units_per_em());
    for subtable in atlas.face.tables().cmap.unwrap().subtables {
        if !subtable.is_unicode() {
            continue;
        }
        subtable.codepoints(|codepoint| {
            if let Some(glyph) = subtable.glyph_index(codepoint)
                && decoded.insert(glyph)
            {
                let mut builder = GlyphOutline::new(scale);
                let bounds = atlas.face.outline_glyph(glyph, &mut builder);
                // Blank glyphs may have no edges or bounds.
                assert!(
                    builder.edges.is_empty() || bounds.is_some(),
                    "U+{codepoint:04X}"
                );
            }
        });
    }
    assert!(decoded.len() > 10_000);
}

#[test]
fn quadratic_outline_rasterizes_a_closed_shape() {
    let mut builder = GlyphOutline::new(0.5);
    builder.move_to(0.0, 0.0);
    builder.quad_to(20.0, 40.0, 40.0, 0.0);
    builder.close();

    assert!(builder.edges.len() > 2);
    assert_eq!(builder.edges.last(), Some(&[[20.0, 0.0], [0.0, 0.0]]));
    let ([left, top, _, _], [width, _], pixels) = rasterize(&builder.edges).unwrap();
    let sample = |x: i32, y: i32| pixels[(y - top) as usize * width + (x - left) as usize];
    assert!(sample(10, -5) > 127);
    assert!(sample(10, 2) < 127);
    assert!(sample(10, -12) < 127);
}
