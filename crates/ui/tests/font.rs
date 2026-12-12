use scriptsaber_abi::ATLAS_SIZE;
use scriptsaber_ui::font::Atlas;

#[test]
fn bundled_font_produces_distinct_japanese_and_latin_distance_fields_on_demand() {
    let mut atlas = Atlas::new().unwrap();
    assert!(atlas.pages().is_empty());
    assert_eq!(atlas.advance('W'), 0.5);
    assert_eq!(atlas.advance('i'), 0.5);
    assert_eq!(atlas.advance('語'), 1.0);
    assert!(atlas.image(' ').is_none());
    assert_eq!(atlas.generation(), 0);

    let mut signatures = Vec::new();
    for c in [
        'A', 'O', 'i', 'W', '日', '本', '語', '剣', 'あ', 'ア', '、', '𠮷',
    ] {
        let glyph = atlas
            .image(c)
            .unwrap_or_else(|| panic!("Missing outline for {c}"));
        let [left, top, right, bottom] = glyph.uv.map(|v| (v * ATLAS_SIZE as f32) as usize);
        let page = &atlas.pages()[glyph.page as usize];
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
    assert_eq!(atlas.generation(), 12);
    assert!(atlas.image('語').is_some());
    assert_eq!(atlas.generation(), 12);
}
