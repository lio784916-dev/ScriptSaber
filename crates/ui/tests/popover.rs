use scriptsaber_ui::{
    Key,
    font::Atlas,
    painter::Rect,
    popover::{Action, Kind, Popover},
};

#[test]
fn color_controls_and_reset_fit_a_narrow_editor() {
    let atlas = Atlas::new().unwrap();
    let code = Rect::new(0., 0., 190., 180.);
    let mut ui = Popover::new(Kind::Color([255, 0, 0]), "#ff0000", [180., 5.], false);
    assert_eq!(
        ui.press(code, [170., 81.], &atlas),
        Some(Action::Preview("#00FFFF".into()))
    );
    ui.release();
    assert_eq!(
        ui.press(code, [5., 55.], &atlas),
        Some(Action::Preview("#FFFFFF".into()))
    );
    ui.release();
    assert_eq!(
        ui.press(code, [95., 125.], &atlas),
        Some(Action::Preview("#ff0000".into()))
    );
    assert_eq!(ui.text("#abc"), Action::None);
    assert_eq!(ui.key(Key::Enter), Action::None);
    assert_eq!(ui.text("DEF"), Action::Preview("#abcDEF".into()));
}

#[test]
fn constraints_and_pointer_threshold_are_local_to_the_value() {
    let atlas = Atlas::new().unwrap();
    let code = Rect::new(0., 0., 240., 180.);
    let mut ui = Popover::new(
        Kind::Number {
            unit: "",
            integer: true,
        },
        "03",
        [0., 0.],
        true,
    );
    assert_eq!(ui.motion(code, [3., 0.], false), Action::None);
    assert_eq!(
        ui.motion(code, [16., 0.], false),
        Action::Preview("5".into())
    );
    assert_eq!(
        ui.motion(code, [0., 0.], false),
        Action::Preview("03".into())
    );
    ui.release();
    assert_eq!(ui.text("1.5"), Action::None);
    assert_eq!(ui.key(Key::Enter), Action::None);
    let mut ui = Popover::new(Kind::Choices(&["u", "v"]), "u", [0., 0.], false);
    assert_eq!(ui.text("invalid"), Action::None);
    assert_eq!(
        ui.press(code, [190., 30.], &atlas),
        Some(Action::Preview("v".into()))
    );
}
