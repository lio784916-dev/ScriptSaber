use scriptsaber_abi::{NO_ATLAS_PAGE, UI_PANEL, UiVertex};
use scriptsaber_ui::{font::Atlas, painter::*};

#[test]
fn panel_keeps_local_uvs_and_emits_visible_slant_overhang() {
    let mut atlas = Atlas::new().unwrap();
    let clip = Rect::new(16.0, 18.0, 22.0, 41.0);
    let mut painter = Painter {
        mesh: UiMesh::default(),
        atlas: &mut atlas,
        clip,
    };
    let rect = Rect::new(10.0, 20.0, 14.0, 40.0);
    let fill = rgba(0x112233);
    let border = rgba(0xaabbcc);
    painter.panel(rect.inset(2.0), fill, border, 8.0, 1.0, 0.5);
    painter.panel(rect, fill, border, 8.0, 1.0, 0.0);
    assert!(painter.mesh.vertices.is_empty());
    painter.panel(rect, fill, border, 8.0, 1.0, 0.5);

    let vertices = &painter.mesh.vertices;
    assert_eq!(vertices.len(), 4);
    assert_eq!(painter.mesh.indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!(painter.mesh.batches[0].atlas_page, NO_ATLAS_PAGE);
    assert_eq!(painter.mesh.batches[0].clip_rect, clip.0);
    for (vertex, (pos, uv)) in vertices.iter().zip([
        ([14.25, 18.5], [-3.5, -11.5]),
        ([21.25, 18.5], [3.5, -11.5]),
        ([9.75, 41.5], [3.5, 11.5]),
        ([2.75, 41.5], [-3.5, 11.5]),
    ]) {
        assert_eq!(
            *vertex,
            UiVertex {
                pos,
                uv,
                color: fill,
                kind: UI_PANEL,
                sdf_params: [2.0, 10.0],
                border_color: border,
                corner_radius: 2.0,
                border_width: 1.0,
                reserved: 0,
            }
        );
    }
}

#[test]
fn slanted_text_shears_around_baseline_and_survives_overhang_clipping() {
    let mut atlas = Atlas::new().unwrap();
    let clip = Rect::new(0.0, 0.0, 100.0, 100.0);
    let mut painter = Painter {
        mesh: UiMesh::default(),
        atlas: &mut atlas,
        clip,
    };
    let origin = [20.0, 50.0];
    let color = rgba(0xffffff);
    painter.text("W", origin, 20.0, color, clip);
    let straight = std::mem::take(&mut painter.mesh).vertices;
    let right = straight[1].pos[0];
    let overhang = Rect::new(right + 1.0, 0.0, 100.0, 100.0);
    painter.text("W", origin, 20.0, color, overhang);
    assert!(painter.mesh.vertices.is_empty());
    painter.text_slanted("W", origin, 20.0, color, overhang, 0.5);
    assert_eq!(painter.mesh.batches[0].clip_rect, overhang.0);
    assert_eq!(painter.mesh.vertices.len(), 4);
    for (slanted, mut expected) in painter.mesh.vertices.iter().zip(straight) {
        expected.pos[0] -= (expected.pos[1] - origin[1]) * 0.5;
        assert_eq!(*slanted, expected);
    }
}

#[test]
fn slanted_hit_test_inverts_shear_and_preserves_exclusive_edges() {
    let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
    assert!(rect.contains_slanted([34.0, 20.0], 0.5));
    assert!(!rect.contains_slanted([14.0, 20.0], 0.5));
    assert!(!rect.contains_slanted([35.0, 20.0], 0.5));
    assert!(!rect.contains_slanted([15.0, 40.0], 0.5));
    assert!(rect.contains_slanted([5.0, 20.0], -0.5));
}
