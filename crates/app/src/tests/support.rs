use super::super::*;
use scriptsaber_abi::{UI_PANEL, UI_SDF};
use scriptsaber_ui::painter::rgba;
use scriptsaber_ui::theme::THEME;

pub(super) const PRISM: &[u8] =
    include_bytes!("../../../lang/tests/fixtures/compact-prism.scriptsaber");

pub(super) fn point(view: Viewport, x: f32, y: f32) -> [f32; 2] {
    [x / view.width, y / view.height]
}

pub(super) fn click(app: &mut App, rect: Rect) {
    click_on_pane(app, Pane::Main, rect);
}

pub(crate) fn click_on_pane(app: &mut App, pane: Pane, rect: Rect) -> Step {
    let point = point(
        app.views[pane as usize],
        rect.left() + rect.width() * 0.5,
        rect.top() + rect.height() * 0.5,
    );
    app.push_input(pane, Input::Press(point)).unwrap();
    app.push_input(pane, Input::Release(point)).unwrap();
    app.step(0.016).unwrap()
}

pub(crate) fn viewer_control(app: &App, control: UiAction) -> Rect {
    pane_control(app, Pane::Main, control)
}

pub(crate) fn pane_control(app: &App, pane: Pane, control: UiAction) -> Rect {
    app.layout(pane)
        .action_rect(control)
        .expect("control on the active workspace tab")
}

pub(crate) fn vr_app() -> App {
    let mut app = App::new().unwrap();
    app.set_host(HostKind::Vr);
    for (pane, width, height) in [
        (Pane::Left, 320.0, 420.0),
        (Pane::Main, 720.0, 560.0),
        (Pane::Right, 560.0, 520.0),
    ] {
        app.set_viewport(
            pane,
            Viewport {
                width,
                height,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
    }
    app
}

pub(super) fn click_control(app: &mut App, control: UiAction) {
    if matches!(control, UiAction::OpenFolder | UiAction::Language)
        || (control == UiAction::Reset && app.page != Page::Adjustments)
    {
        click(app, viewer_control(app, UiAction::FileMenu));
        let rect = viewer_control(app, control);
        click(app, rect);
    } else {
        click(app, viewer_control(app, control));
    }
}

pub(super) const WORKSPACE_SIZES: [(f32, f32); 2] = [(960.0, 600.0), (1280.0, 720.0)];

pub(crate) fn tip_bounds(app: &App) -> Option<Rect> {
    app.ui_mesh(Pane::Main)
        .unwrap()
        .vertices
        .as_chunks::<4>()
        .0
        .iter()
        .find_map(|quad| {
            if quad[0].color == rgba(0x172838) && quad[0].kind == UI_PANEL {
                let [x, y] = quad[0].pos;
                let [u, v] = quad[0].uv;
                let [half_w, half_h] = quad[0].sdf_params;
                let panel = Rect::new(
                    x - u - half_w,
                    y - v - half_h,
                    x - u + half_w,
                    y - v + half_h,
                );
                Some(panel.inset(quad[0].border_width))
            } else {
                None
            }
        })
}

pub(super) fn has_glyph(app: &mut App, rect: Rect, character: char, size: f32) -> bool {
    pane_has_glyph(app, Pane::Main, rect, character, size)
}

pub(crate) fn pane_has_glyph(
    app: &mut App,
    pane: Pane,
    rect: Rect,
    character: char,
    size: f32,
) -> bool {
    let glyph = app.atlas.image(character).unwrap();
    let width = (glyph.bounds[2] - glyph.bounds[0]) * size;
    app.ui_mesh(pane)
        .unwrap()
        .vertices
        .as_chunks::<4>()
        .0
        .iter()
        .any(|quad| {
            quad[0].kind == UI_SDF
                && quad[0].uv == [glyph.uv[0], glyph.uv[1]]
                && [0.0, THEME.slant.ui].into_iter().any(|slant| {
                    let measured =
                        quad[2].pos[0] - quad[0].pos[0] + (quad[2].pos[1] - quad[0].pos[1]) * slant;
                    (measured - width).abs() < 0.0002
                })
                && rect.contains(quad[0].pos)
        })
}

pub(crate) fn assert_resolved_ui(app: &App, layout: &Layout) {
    for (text, bounds, size, slant, padding) in layout.labels() {
        let required = app.atlas.measure(text, size) + 2.0 * (padding + size * slant.abs());
        assert!(
            required <= bounds.width(),
            "{text:?} needs {required} px in {bounds:?} on {:?}",
            layout.pane
        );
    }
    let menu = layout.slot(SlotId::FileMenu);
    for (layer, hits) in layout.hit_layers().into_iter().enumerate() {
        let regions = hits
            .iter()
            .filter(|region| region.action != UiAction::MenuBackground)
            .map(|region| {
                let rect = region.rect.intersect(region.clip);
                let point = [(rect.left() + rect.right()) / 2.0, rect.center_y()];
                if layer == 0 && menu.contains(point) {
                    assert_ne!(layout.hit(point), Some(region.action));
                } else {
                    assert_eq!(layout.hit(point), Some(region.action));
                }
                rect
            })
            .collect::<Vec<_>>();
        assert_disjoint_regions(layout.viewport, &regions);
    }
}

pub(super) fn assert_folder_tabs(layout: &Layout, pages: &[Page]) {
    for page in Page::ALL {
        assert_eq!(
            layout.action_rect(UiAction::Page(page)).is_some(),
            pages.contains(&page),
            "{page:?}"
        );
    }
    let panel = layout.slot(SlotId::TabsPanel);
    let mut right = panel.left();
    for &page in pages {
        let action = UiAction::Page(page);
        let tab = layout.action_rect(action).unwrap();
        assert_eq!(tab.height(), 36.0);
        assert!(right < tab.left() && tab.right() < panel.right());
        assert_slanted_hit(layout, action);
        let seam = [(tab.left() + tab.right()) * 0.5, tab.bottom()];
        assert_ne!(layout.hit(seam), Some(action));
        right = tab.right();
    }
}

pub(super) fn assert_widget_rows(app: &mut App, pane: Pane) {
    let previous = app.scroll[app.page as usize];
    let list = app.layout(pane).list(SlotId::RowsList);
    for (index, row) in app.widgets().iter().enumerate() {
        app.scroll[app.page as usize] = list.reveal(index, 0.0);
        let layout = app.layout(pane);
        assert_resolved_ui(app, &layout);
        let edit = layout.action_rect(UiAction::Edit(index));
        match row.widget {
            Widget::Caption => assert!(edit.is_none()),
            Widget::Event(event) => {
                let trial = layout.action_rect(UiAction::Trial(event)).unwrap();
                assert_disjoint_regions(list.rect, &[edit.unwrap(), trial]);
                assert!((95.0..=104.0).contains(&trial.width()));
            }
            Widget::Slider { .. } => {
                let edit = edit.unwrap();
                assert_eq!(layout.amount(UiAction::Edit(index), edit.left()), Some(0.0));
                assert_eq!(
                    layout.amount(UiAction::Edit(index), edit.right()),
                    Some(1.0)
                );
            }
            _ => assert!(edit.is_some()),
        }
    }
    app.scroll[app.page as usize] = previous;
}

pub(super) fn assert_disjoint_regions(viewport: Rect, regions: &[Rect]) {
    let regions: Vec<_> = regions
        .iter()
        .filter(|rect| rect.width() > 0.0 && rect.height() > 0.0)
        .collect();
    for (index, &&rect) in regions.iter().enumerate() {
        assert_eq!(rect.intersect(viewport), rect);
        for &&other in &regions[..index] {
            let overlap = rect.intersect(other);
            assert_eq!(
                overlap.width() * overlap.height(),
                0.0,
                "{rect:?} overlaps {other:?}"
            );
        }
    }
}

pub(super) fn action(app: &mut App, kind: ActionKind) -> (u32, Vec<u8>) {
    let action = app.next_action().expect("pending action");
    assert_eq!(action.kind, kind);
    let output = (action.id, action.payload.clone());
    app.take_action();
    output
}

pub(super) fn complete_action(app: &mut App, kind: ActionKind) -> serde_json::Value {
    let (id, payload) = action(app, kind);
    app.complete_io(id, IoResult::Success, b"").unwrap();
    serde_json::from_slice(&payload).unwrap()
}

pub(super) fn viewer(app: &App) -> serde_json::Value {
    serde_json::from_slice(&app.viewer_json().unwrap()).unwrap()
}

pub(crate) fn assert_preview_fits(app: &App) {
    let scene = app.preview_scene();
    assert_eq!(scene.up, [0.0, 0.0, 1.0]);
    assert!(scene.eye_m[0] < 0.0);
    assert_eq!(scene.eye_m[1..], scene.target_m[1..]);
    let clip = Rect(scene.clip_rect);
    let tangent = (scene.fov_y_radians * 0.5).tan();
    let aspect = clip.width() / clip.height();
    let points = (0..scene.mesh_count)
        .flat_map(|i| &app.preview_mesh(i).unwrap().vertices)
        .map(|vertex| vertex.position)
        .chain(
            (0..scene.trail_count)
                .flat_map(|i| &app.preview_trail(i).unwrap().vertices)
                .map(|vertex| vertex.position),
        );
    let mut coverage: f32 = 0.0;
    for point in points {
        let [_, y, z] = std::array::from_fn(|axis| point[axis] - scene.target_m[axis]);
        let depth = point[0] - scene.eye_m[0];
        assert!((scene.near_m..=scene.far_m).contains(&depth));
        let ndc = ((y / aspect).abs().max(z.abs())) / (depth * tangent);
        assert!(ndc <= 0.84001, "{ndc} at {point:?} with {scene:?}");
        coverage = coverage.max(ndc);
    }
    assert!(
        coverage > 0.25,
        "only {coverage} of the available half span"
    );
}

pub(crate) fn framing(app: &App) -> ([f32; 3], [f32; 3], f32) {
    let scene = app.preview_scene();
    (scene.eye_m, scene.fit_center_m, scene.model_scale)
}

pub(crate) fn preview_point(app: &App, u: f32, v: f32) -> [f32; 2] {
    let rect = Rect(app.preview_scene().clip_rect);
    point(
        app.views[Pane::Main as usize],
        rect.left() + u * rect.width(),
        rect.top() + v * rect.height(),
    )
}

pub(super) fn camera_distance(scene: PreviewScene) -> f32 {
    scene
        .eye_m
        .into_iter()
        .zip(scene.target_m)
        .map(|(eye, target)| (eye - target).powi(2))
        .sum::<f32>()
        .sqrt()
}

pub(super) fn assert_slanted_hit(layout: &Layout, action: UiAction) {
    let region = layout
        .hits()
        .iter()
        .find(|region| region.action == action)
        .unwrap();
    let y = region.rect.top() + 4.0;
    let shift = (region.rect.center_y() - y) * region.slant;
    let inside = [region.rect.right() + shift * 0.5, y];
    let outside = [region.rect.left() + shift * 0.5, y];
    assert!(!region.rect.contains(inside));
    assert!(region.rect.contains(outside));
    assert_eq!(layout.hit(inside), Some(action));
    assert_ne!(layout.hit(outside), Some(action));
}
