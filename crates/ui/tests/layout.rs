use scriptsaber_abi::UI_PANEL;
use scriptsaber_ui::{
    engine::{Node, PointerState, ResolvedLayout, button, column, field, row, stack},
    font::Atlas,
    painter::{Painter, Rect, UiMesh},
    theme::THEME,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Body,
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Edit,
    Menu,
    Selected,
    Pressed,
    Hovered,
}

#[test]
fn overlay_reserves_space_and_hits_take_precedence() {
    let viewport = Rect::new(0.0, 0.0, 200.0, 100.0);
    let base = stack([
        field(Slot::Body, THEME.palette.field)
            .below(Slot::Overlay)
            .hit_full_rect()
            .action(Action::Edit),
        button("Base").action(Action::Hovered).height(30.0),
    ]);
    let overlay = column([button("Menu")
        .slot(Slot::Overlay)
        .action(Action::Menu)
        .height(30.0)
        .width(90.0)]);
    let layout = ResolvedLayout::new(base, Some(overlay), viewport, |_| PointerState::Idle);
    let body = Rect::new(0.0, 30.0 + THEME.space.xs, 200.0, 100.0);
    assert_eq!(layout.slot(Slot::Body), body);
    assert_eq!(layout.action_rect(Action::Edit), Some(body));
    assert_eq!(layout.hit([10.0, 15.0]), Some(Action::Menu));
    assert_eq!(layout.hit_overlay([10.0, 15.0]), Some(Action::Menu));
    assert_eq!(layout.hit([150.0, 15.0]), Some(Action::Hovered));
    assert_eq!(layout.hit_overlay([150.0, 15.0]), None);
    assert_eq!(layout.hit([0.0, 50.0]), Some(Action::Edit));
    assert_eq!(layout.hit_overlay([0.0, 50.0]), None);
}

#[test]
fn button_mesh_preserves_pressed_selected_and_hovered_precedence() {
    let viewport = Rect::new(0.0, 0.0, 300.0, 40.0);
    let base: Node<Slot, Action> = row([
        button("Selected").action(Action::Selected).selected(true),
        button("Pressed").action(Action::Pressed).selected(true),
        button("Hovered").action(Action::Hovered),
    ]);
    let layout = ResolvedLayout::new(base, None, viewport, |action| match action {
        Action::Pressed => PointerState::Pressed,
        _ => PointerState::Hovered,
    });
    let mut atlas = Atlas::new().unwrap();
    let mut painter = Painter {
        mesh: UiMesh::default(),
        atlas: &mut atlas,
        clip: viewport,
    };
    layout.paint_base(&mut painter, None);
    let colors: Vec<_> = painter
        .mesh
        .vertices
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|quad| quad[0].kind == UI_PANEL)
        .map(|quad| quad[0].color)
        .collect();
    let p = &THEME.palette;
    assert_eq!(colors, [p.active, p.pressed, p.hover]);
}
