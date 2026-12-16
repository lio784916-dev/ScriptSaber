use super::super::*;
use super::support::{
    action, assert_disjoint_regions, click, click_control, complete_action, pane_control, point,
    tip_bounds, viewer, viewer_control,
};
use crate::widgets::{Adjustment, Widget};
use scriptsaber_model::FrameHand;

#[test]
fn complete_adjusted_scan_distinguishes_deletion_from_read_failure_and_preserves_drafts() {
    use super::studio_support::{input, open_source, session};

    let mut app = App::new().unwrap();
    let catalog = br#"[{"id":"a","name":"A"}]"#;
    app.sync_catalog(catalog).unwrap();
    app.register_catalog_source(
        "a",
        include_bytes!("../../../authoring/tests/fixtures/adjustments.scriptsaber"),
    )
    .unwrap();
    let parent = app.known_work("a").unwrap();
    let cid = &parent.content_id;
    let mut values = parent.definition.adjustments();
    values.length = 1.5;
    let derived = adjusted::source(&parent, &parent, values, &[0.04, 0.2])
        .unwrap()
        .unwrap();
    let before = app.step(0.0).unwrap().mesh_generations[0];
    app.register_adjusted_source(cid, derived.as_bytes())
        .unwrap();
    assert_ne!(app.step(0.0).unwrap().mesh_generations[0], before);
    app.load_state(br#"{"selected":"a"}"#).unwrap();
    assert!(app.sync_adjusted(br#"["invalid"]"#).is_err());
    app.sync_adjusted(serde_json::to_string(&[cid]).unwrap().as_bytes())
        .unwrap();
    assert!(app.register_adjusted_source(cid, b"").is_err());
    assert_eq!(viewer(&app)["adjusted"], true);

    open_source(&mut app);
    let draft = "blade { // draft";
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(draft.into())],
    );
    app.sync_catalog(catalog).unwrap();
    assert_eq!(viewer(&app)["adjusted"], true);
    app.sync_adjusted(b"[]").unwrap();
    assert_eq!(viewer(&app)["adjusted"], false);
    assert_eq!(viewer(&app)["contentId"], *cid);
    app.step(0.0).unwrap();
    assert_eq!(session(&app).current(), draft);
    assert!(app.next_action().is_none());
}

#[test]
fn derived_source_round_trips_by_normalized_parent_content() {
    let source = include_str!("../../../authoring/tests/fixtures/adjustments.scriptsaber");
    let copied = format!("\u{feff}{}\r\n", source.replace('\n', "\r\n"));
    let catalog = br#"[{"id":"a","name":"A"},{"id":"alias","name":"Alias"}]"#;
    let mut app = App::new().unwrap();
    app.sync_catalog(catalog).unwrap();
    app.register_catalog_source("a", source.as_bytes()).unwrap();
    let parent = app.known_work("a").unwrap();
    let cid = &parent.content_id;
    app.load_state(br#"{"selected":"a","enabled":false}"#)
        .unwrap();
    let mut values = parent.definition.adjustments();
    values.length = 1.5;
    values.trail_length = 2.0;
    values.trail_opacity = 1.5;
    values.trail_color = Some([0x01, 0xab, 0xff]);
    values.show_trail = false;
    let text = adjusted::source(&parent, &parent, values, &[0.04, 0.2])
        .unwrap()
        .unwrap();
    app.commit_adjustment(app.settings.clone(), Some(text.clone()))
        .unwrap();
    let payload = complete_action(&mut app, ActionKind::SaveAdjusted);
    assert_eq!(payload["parentContentId"], *cid);
    assert_eq!(payload["source"], text);
    assert_eq!(viewer(&app)["adjusted"], true);
    assert_ne!(viewer(&app)["contentId"], *cid);
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .enabled,
        0
    );
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .stock_trail,
        0
    );
    for index in [0, 1] {
        let trail = app.saber_trail(crate::ContentKind::Active, index).unwrap();
        assert_eq!(
            (
                trail.length_scale,
                trail.duration_scale,
                trail.opacity_scale
            ),
            (1.5, 2.0, 1.5)
        );
        assert_eq!((trail.visible, trail.has_color_override), (0, 1));
    }
    let ribbon = app.saber_trail(crate::ContentKind::Active, 1).unwrap();
    assert!((ribbon.top_m - 0.9).abs() < 1e-6);
    assert_eq!((ribbon.duration_s, ribbon.opacity), (0.4, 1.0));
    assert!(
        app.evaluate(
            crate::ContentKind::Active,
            FrameHand::Right,
            0.0,
            0.0,
            usize::MAX
        )
        .unwrap()
        .next()
        .is_none()
    );

    let mut restored = App::new().unwrap();
    restored
        .register_adjusted_source(cid, text.as_bytes())
        .unwrap();
    assert_eq!(
        restored.register_adjusted_source(&"0".repeat(64), text.as_bytes()),
        Err(AppError::InvalidSource)
    );
    restored.sync_catalog(catalog).unwrap();
    restored.load_state(br#"{"selected":"alias"}"#).unwrap();
    let read = action(&mut restored, ActionKind::ReadSource).0;
    restored
        .complete_io(read, IoResult::Success, copied.as_bytes())
        .unwrap();
    assert_eq!(viewer(&restored)["contentId"], viewer(&app)["contentId"]);
    assert_eq!(viewer(&restored)["adjusted"], true);
    assert!(restored.next_action().is_none());
    click_control(&mut restored, UiAction::Reset);
    let payload = complete_action(&mut restored, ActionKind::SaveAdjusted);
    assert_eq!(
        payload,
        serde_json::json!({"parentContentId": cid, "source": ""})
    );
    assert_eq!(viewer(&restored)["contentId"], *cid);
    assert_eq!(viewer(&restored)["adjusted"], false);
    assert_eq!(
        restored
            .saber(crate::ContentKind::Active, FrameHand::Right)
            .stock_trail,
        1
    );
}

#[test]
fn row_reset_preserves_other_adjustments_and_saves_through_the_host() {
    for color in ["", "trailColor = #01ABFF"] {
        check_row_resets(color);
    }
}

fn thickness_row(app: &App) -> usize {
    app.widgets()
        .iter()
        .position(|row| {
            matches!(
                row.widget,
                Widget::Slider {
                    adjustment: Adjustment::Scale(
                        scriptsaber_model::catalog::AdjustmentScale::Thickness
                    ),
                    ..
                }
            )
        })
        .unwrap()
}

fn check_row_resets(color: &str) {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"a","name":"A"}]"#).unwrap();
    let source = r#"
param width = 23mm range(10mm, 50mm) step(10mm)
param life = 150ms range(50ms, 300ms) step(50ms)
blade { let body = box(width, 30mm, 600mm).move(z = 300mm) }
grip {}
trail { let original = stock }
adjust {
    thickness = 1.004 length = 1.5 trailLength = 1.8 trailOpacity = 0.8 trailEmission = 1.4
    showTrail = false COLOR param.width = 40mm param.life = 200ms
}
"#
    .replace("COLOR", color);
    app.register_catalog_source("a", source.as_bytes()).unwrap();
    app.load_state(br#"{"selected":"a","events":[false,true,true,true,true]}"#)
        .unwrap();
    let parent = app.parent.clone().unwrap();
    click_control(&mut app, UiAction::Page(Page::Adjustments));

    let rows_with_reset: Vec<_> = app
        .widgets()
        .iter()
        .enumerate()
        .filter_map(|(index, row)| match row.widget {
            Widget::Slider {
                adjustment: Adjustment::Color(_),
                ..
            } => None,
            Widget::Slider { adjustment, .. } => Some((index, adjustment)),
            _ => None,
        })
        .collect();
    assert_eq!(rows_with_reset.len(), 7);
    for host in [
        HostKind::Desktop,
        HostKind::Web,
        HostKind::Vr,
        HostKind::VrSolo,
    ] {
        app.set_host(host);
        let pane = app.catalog_pane();
        let list = app.layout(pane).list(SlotId::RowsList);
        for index in 0..app.widgets().len() {
            app.scroll[Page::Adjustments as usize] = list.reveal(index, 0.0);
            let layout = app.layout(pane);
            let reset = UiAction::ResetRow(index);
            let expected = rows_with_reset.iter().any(|(row, _)| *row == index);
            assert_eq!(layout.tip(reset).is_some(), expected);
            if expected {
                let button = layout.action_rect(reset).unwrap();
                let slider = pane_control(&app, pane, UiAction::Edit(index));
                assert!(button.right() < slider.left());
                assert_disjoint_regions(list.rect, &[button, slider]);
            }
        }
    }
    app.set_host(HostKind::Desktop);
    app.scroll[Page::Adjustments as usize] = 0.0;
    let reset = viewer_control(&app, UiAction::ResetRow(thickness_row(&app)));
    let hover = point(
        app.views[0],
        reset.left() + reset.width() * 0.5,
        reset.center_y(),
    );
    app.push_input(Pane::Main, Input::Move(hover)).unwrap();
    app.step(0.0).unwrap();
    assert!(tip_bounds(&app).is_some());

    let defaults = scriptsaber_model::SaberAdjustments::default();
    let mut values = parent.definition.adjustments();
    let mut parameters = parent.definition.parameter_values().to_vec();
    let settings = app.settings.clone();
    for (index, adjustment) in rows_with_reset {
        let list = app.layout(Pane::Main).list(SlotId::RowsList);
        app.scroll[Page::Adjustments as usize] = list.reveal(index, 0.0);
        let action = UiAction::ResetRow(index);
        let button = viewer_control(&app, action);
        click(&mut app, button);
        match adjustment {
            Adjustment::Scale(key) => *key.field(&mut values) = key.value(defaults),
            Adjustment::Parameter(slot) => {
                parameters[slot] = parent.definition.parameters()[slot].default
            }
            Adjustment::Color(_) => unreachable!(),
        }
        let payload = complete_action(&mut app, ActionKind::SaveAdjusted);
        assert_eq!(payload["parentContentId"], parent.content_id);
        let persisted = Work::read(payload["source"].as_str().unwrap().as_bytes()).unwrap();
        let active = &app.assembly.work.as_ref().unwrap().definition;
        for definition in [active, &persisted.definition] {
            assert_eq!(definition.adjustments(), values);
            assert_eq!(definition.parameter_values(), parameters);
        }
        assert_eq!(app.settings.events, settings.events);
        assert!(app.layout(Pane::Main).action_rect(action).is_none());
        click(&mut app, button);
        assert!(app.next_action().is_none());
    }
}

#[test]
fn row_reset_keeps_dsl_defaults_when_the_parent_has_an_adjustment() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"a","name":"A"}]"#).unwrap();
    app.register_catalog_source(
        "a",
        br#"
blade { let body = box(30mm, 30mm, 600mm).move(z = 300mm) }
grip {}
trail { let original = stock }
adjust { thickness = 1.2 }
"#,
    )
    .unwrap();
    app.load_state(br#"{"selected":"a"}"#).unwrap();
    click_control(&mut app, UiAction::Page(Page::Adjustments));
    let row = thickness_row(&app);
    click_control(&mut app, UiAction::ResetRow(row));
    let saved = complete_action(&mut app, ActionKind::SaveAdjusted);
    let source = saved["source"].as_str().unwrap();
    assert!(source.ends_with("adjust {\n}\n"));
    assert_eq!(
        app.assembly
            .work
            .as_ref()
            .unwrap()
            .definition
            .adjustments()
            .thickness,
        1.0
    );
    click_control(&mut app, UiAction::Reset);
    let deleted = complete_action(&mut app, ActionKind::SaveAdjusted);
    assert_eq!(deleted["source"], "");
    assert_eq!(
        app.assembly
            .work
            .as_ref()
            .unwrap()
            .definition
            .adjustments()
            .thickness,
        1.2
    );
}

#[test]
fn last_default_adjustment_deletes_the_derived_source() {
    let mut app = App::new().unwrap();
    let parent = app.parent.clone().unwrap();
    click_control(&mut app, UiAction::Page(Page::Adjustments));
    let row = thickness_row(&app);
    let widget = app.widgets()[row].widget;
    app.apply_widget_adjustment(&widget, Some(125.0));
    let saved = complete_action(&mut app, ActionKind::SaveAdjusted);
    assert_eq!(saved["parentContentId"], parent.content_id);
    assert!(
        saved["source"]
            .as_str()
            .unwrap()
            .ends_with("adjust {\n    thickness = 1.25\n}\n")
    );
    click_control(&mut app, UiAction::ResetRow(row));
    let deleted = complete_action(&mut app, ActionKind::SaveAdjusted);
    assert_eq!(deleted["source"], "");
    assert!(app.adjusted.is_empty());
    assert_eq!(viewer(&app)["contentId"], parent.content_id);
}

#[test]
fn wide_adjustment_sliders_round_trip_each_percent() {
    use scriptsaber_model::catalog::AdjustmentScale;

    for scale in [AdjustmentScale::Thickness, AdjustmentScale::TrailLength] {
        let adjustment = Adjustment::Scale(scale);
        let range = [0.0, 500.0];
        assert_eq!(adjustment.slider_amount(100.0, range), 0.35);
        assert_eq!(adjustment.slider_amount(200.0, range), 0.7);
        for percent in 0..=500 {
            let percent = f64::from(percent);
            let amount = adjustment.slider_amount(percent, range) as f32;
            assert_eq!(
                adjustment.wide_slider_value(f64::from(amount), range),
                Some(percent)
            );
        }
    }
}
