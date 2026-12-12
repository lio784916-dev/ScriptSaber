use crate::texture::{NORMAL_CELLS, TexturePreview};
use scriptsaber_ui::font::Atlas;

use super::support::etched_textures;
use scriptsaber_abi::UI_SOLID;
use scriptsaber_ui::painter::{Painter, Rect, UiMesh};

#[test]
fn texture_quads_fit_the_panel_and_share_a_vertex_budget() {
    let [_, _, normal, stripes] = etched_textures();
    let mut atlas = Atlas::new().unwrap();
    let mut preview = TexturePreview::default();
    let mut draw = |value, clip| {
        let mut painter = Painter {
            mesh: UiMesh::default(),
            atlas: &mut atlas,
            clip,
        };
        preview.draw(&mut painter, clip, ("texture", value));
        painter
            .mesh
            .vertices
            .iter()
            .filter(|vertex| vertex.kind == UI_SOLID)
            .count()
    };
    let large = Rect::new(0.0, 0.0, 1000.0, 800.0);
    assert_eq!(draw(stripes, large), 4 * 96 * 96);
    let both = draw(normal, large);
    assert!(both > 4 * NORMAL_CELLS * NORMAL_CELLS);
    assert!(both <= 4 * 96 * 96);
    let small = draw(stripes, Rect::new(0.0, 0.0, 100.0, 800.0));
    assert_eq!(small, 4 * 28 * 28);
}
