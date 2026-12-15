use super::super::*;
use super::support::{
    action, assert_folder_tabs, assert_resolved_ui, assert_widget_rows, click, click_on_pane,
    complete_action, pane_control, pane_has_glyph, point, viewer, vr_app,
};
use scriptsaber_abi::UI_SDF;
use scriptsaber_model::FrameHand;
use scriptsaber_ui::theme::THEME;

fn click_pane_control(app: &mut App, pane: Pane, control: UiAction) -> Step {
    click_on_pane(app, pane, pane_control(app, pane, control))
}

fn assert_vr_layout_labels(app: &App, pane: Pane) {
    let layout = app.layout(pane);
    assert!(!layout.slot(SlotId::FileMenu).has_area());
    assert!(layout.action_rect(UiAction::FileMenu).is_none());
    assert_resolved_ui(app, &layout);
}

fn select_parameter_lab(app: &mut App) {
    let source = include_str!("../../../lang/tests/fixtures/parameter-lab.scriptsaber").replace(
        "blade {",
        "blade {\n    event hit = when events.noteCut.count > 0",
    );
    app.sync_catalog(br#"[{"id":"parameter-lab.scriptsaber","name":"Parameter Lab"}]"#)
        .unwrap();
    app.register_catalog_source("parameter-lab.scriptsaber", source.as_bytes())
        .unwrap();
    app.select_source("parameter-lab.scriptsaber").unwrap();
    complete_action(app, ActionKind::SaveState);
    let (read, _) = action(app, ActionKind::ReadSource);
    app.complete_io(read, IoResult::Success, source.as_bytes())
        .unwrap();
    app.adjust_widget(&Widget::TrailColor, None);
    complete_action(app, ActionKind::SaveAdjusted);
}

#[test]
fn vr_layout_fits_both_languages_and_publishes_each_pane_separately() {
    for language in [Language::En, Language::Ja] {
        let mut app = vr_app();
        app.settings.language = language;
        select_parameter_lab(&mut app);
        let first = app.step(0.0).unwrap();
        assert_eq!(first.flags, 15);
        assert_eq!(first.mesh_generations, [1; 3]);
        assert_vr_status_glyphs(&mut app, Pane::Left);
        let mut generations = first.mesh_generations;
        for pane in Pane::ALL {
            let layout = app.layout(pane);
            let mesh = app.ui_mesh(pane).unwrap();
            assert!(mesh.vertices.iter().any(|vertex| vertex.kind == UI_SDF));
            assert!(
                mesh.indices
                    .iter()
                    .all(|&index| (index as usize) < mesh.vertices.len())
            );
            assert!(mesh.batches.iter().all(|batch| {
                let clip = Rect(batch.clip_rect);
                clip.intersect(layout.viewport) == clip
            }));
            let mut view = app.views[pane as usize];
            view.width += 8.0;
            app.set_viewport(pane, view).unwrap();
            generations[pane as usize] += 1;
            let step = app.step(0.0).unwrap();
            assert_eq!(
                step.flags,
                pane.flag() | if pane == Pane::Main { 2 } else { 0 }
            );
            assert_eq!(step.mesh_generations, generations);
            view.width -= 8.0;
            app.set_viewport(pane, view).unwrap();
            app.step(0.0).unwrap();
            generations[pane as usize] += 1;
        }
        assert_eq!(app.step(0.0).unwrap().flags, 0);

        let pages = [Page::Sabers, Page::Adjustments, Page::Events, Page::Source];
        for page in pages {
            click_pane_control(&mut app, Pane::Right, UiAction::Page(page));
            assert_eq!(app.page, page);
            for pane in Pane::ALL {
                assert_vr_layout_labels(&app, pane);
                if pane == Pane::Right {
                    assert_folder_tabs(&app.layout(pane), &pages);
                    assert_widget_rows(&mut app, pane);
                }
            }
            let main = app.layout(Pane::Main);
            assert_eq!(
                main.slot(SlotId::SourcePreviewControls).height() > 0.0,
                page == Page::Source
            );
            let clip_slot = if page == Page::Source {
                SlotId::SourcePreviewContent
            } else {
                SlotId::Preview
            };
            assert_eq!(app.preview_scene().clip_rect, main.slot(clip_slot).0);
            assert_eq!(
                app.preview_scene().mesh_count,
                2 * app
                    .saber(crate::ContentKind::Active, FrameHand::Right)
                    .mesh_count
            );
            assert_eq!(app.preview_scene().visible, 1);
        }
    }
}

fn assert_vr_status_glyphs(app: &mut App, pane: Pane) {
    let layout = app.layout(pane);
    let entry = &app.catalog.entries[app.catalog.index(&app.settings.selected).unwrap()];
    let first = entry.title().chars().next().unwrap();
    let adjusted = app
        .settings
        .language
        .text("A", "調")
        .chars()
        .next()
        .unwrap();
    assert!(pane_has_glyph(
        app,
        pane,
        layout.slot(SlotId::Title),
        first,
        THEME.text.title
    ));
    assert!(pane_has_glyph(
        app,
        pane,
        layout.slot(SlotId::Status),
        adjusted,
        THEME.text.small
    ));
}

#[test]
fn vr_left_controls_save_settings_reload_and_reset() {
    let mut app = vr_app();
    select_parameter_lab(&mut app);
    app.step(0.0).unwrap();
    let enabled = pane_control(&app, Pane::Left, UiAction::Enabled);
    let center = point(
        app.views[Pane::Left as usize],
        (enabled.left() + enabled.right()) / 2.0,
        (enabled.top() + enabled.bottom()) / 2.0,
    );
    app.push_input(Pane::Left, Input::Move(center)).unwrap();
    assert_eq!(app.step(0.0).unwrap().flags, Pane::Left.flag());
    click_on_pane(&mut app, Pane::Left, enabled);
    assert!(!app.settings.enabled);
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .enabled,
        0
    );
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["enabled"],
        false
    );

    click_pane_control(&mut app, Pane::Left, UiAction::Language);
    assert!(app.settings.language == Language::Ja);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["language"],
        "ja"
    );
    click_pane_control(&mut app, Pane::Left, UiAction::OpenFolder);
    let (reload, payload) = action(&mut app, ActionKind::ChooseFolder);
    assert!(payload.is_empty());
    app.complete_io(
        reload,
        IoResult::Failed,
        "一覧を読み込めませんでした".as_bytes(),
    )
    .unwrap();
    assert_eq!(app.step(0.0).unwrap().flags, Pane::Left.flag());
    assert_eq!(viewer(&app)["status"], "一覧を読み込めませんでした");

    click_pane_control(&mut app, Pane::Right, UiAction::Page(Page::Events));
    let layout = app.layout(Pane::Right);
    let toggle = layout.action_rect(UiAction::Edit(0)).unwrap();
    click_on_pane(&mut app, Pane::Right, toggle);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["events"][0],
        false
    );
    click_pane_control(&mut app, Pane::Left, UiAction::Reset);
    assert_eq!(app.settings.events, [true; 5]);
    assert!(app.adjusted.is_empty());
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["events"],
        serde_json::json!([true, true, true, true, true])
    );
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveAdjusted)["source"],
        ""
    );
}

#[test]
fn vr_solo_fits_three_tabs_and_uses_quick_controls_in_both_languages() {
    const TRIAL_SOURCE: &str = r#"blade {
        let body = box(10mm, 10mm, 800mm).onFrame {
            self.color(if events.noteCut.elapsed < 200ms { #FF0000 } else { #112233 })
        }
    }
    grip {}
    trail {}"#;
    for language in [Language::En, Language::Ja] {
        let mut app = App::new().unwrap();
        app.set_host(HostKind::VrSolo);
        let pane = Pane::Main;
        let view = app.views[pane as usize];
        assert_eq!((view.width, view.height), (840.0, 480.0));
        app.settings.language = language;
        select_parameter_lab(&mut app);
        app.page = Page::Source; // A carried-over page must fall back to the saber list.
        let step = app.step(0.0).unwrap();
        assert_eq!(step.mesh_generations, [1, 0, 0]);
        assert_vr_status_glyphs(&mut app, pane);
        assert!(matches!(app.ui_mesh(Pane::Left), Err(AppError::NotFound)));
        assert!(matches!(app.ui_mesh(Pane::Right), Err(AppError::NotFound)));
        assert_eq!(viewer(&app)["page"], "sabers");
        for page in [Page::Sabers, Page::Adjustments, Page::Events] {
            click_pane_control(&mut app, pane, UiAction::Page(page));
            let layout = app.layout(pane);
            assert_vr_layout_labels(&app, pane);
            assert_folder_tabs(&layout, &[Page::Sabers, Page::Adjustments, Page::Events]);
            assert_widget_rows(&mut app, pane);
            assert_eq!(layout.page, page);
            assert_eq!(
                layout
                    .hits()
                    .iter()
                    .filter(|hit| matches!(hit.action, UiAction::Page(_)))
                    .count(),
                3
            );
            assert!(layout.hits().iter().all(|hit| !matches!(
                hit.action,
                UiAction::Page(Page::Source | Page::Ai) | UiAction::NewSource
            )));
            assert_eq!(layout.slot(SlotId::SourcePreviewControls), Rect::default());
            assert!(layout.slot(SlotId::Title).right() <= layout.slot(SlotId::Status).left());
            assert!(layout.slot(SlotId::Status).bottom() < layout.slot(SlotId::TabsPanel).top());
            assert!(layout.slot(SlotId::Preview).right() < layout.slot(SlotId::TabsPanel).left());
            assert_eq!(
                app.preview_scene().clip_rect,
                layout.slot(SlotId::Preview).0
            );
            assert_eq!(
                app.preview_scene().mesh_count,
                2 * app
                    .saber(crate::ContentKind::Active, FrameHand::Right)
                    .mesh_count
            );
            assert_eq!(app.preview_scene().studio, 0);
            assert_eq!(app.preview_scene().visible, 1);
        }

        click_pane_control(&mut app, pane, UiAction::Enabled);
        assert_eq!(
            complete_action(&mut app, ActionKind::SaveState)["enabled"],
            false
        );
        click_pane_control(&mut app, pane, UiAction::Enabled);
        assert_eq!(
            complete_action(&mut app, ActionKind::SaveState)["enabled"],
            true
        );
        click_pane_control(&mut app, pane, UiAction::SwingPlayback);
        assert!(matches!(app.swing, Swing::Playing(_)));
        click_pane_control(&mut app, pane, UiAction::SwingPlayback);
        assert_eq!(app.swing, Swing::Stopped);
        click_pane_control(&mut app, pane, UiAction::Page(Page::Adjustments));
        let thickness = app.layout(pane).list(SlotId::RowsList).row(1, 0.0);
        click(&mut app, thickness);
        assert_ne!(
            app.assembly
                .work
                .as_ref()
                .unwrap()
                .definition
                .adjustments()
                .thickness,
            1.0
        );
        assert!(
            complete_action(&mut app, ActionKind::SaveAdjusted)["source"]
                .as_str()
                .unwrap()
                .contains("thickness")
        );
        click_pane_control(&mut app, pane, UiAction::Reset);
        assert_eq!(
            complete_action(&mut app, ActionKind::SaveAdjusted)["source"],
            ""
        );

        app.sync_catalog(br#"[{"id":"trial.scriptsaber","name":"Trial"}]"#)
            .unwrap();
        app.select_source("trial.scriptsaber").unwrap();
        complete_action(&mut app, ActionKind::SaveState);
        let (read, _) = action(&mut app, ActionKind::ReadSource);
        app.complete_io(read, IoResult::Success, TRIAL_SOURCE.as_bytes())
            .unwrap();
        click_pane_control(&mut app, pane, UiAction::Page(Page::Events));
        let layout = app.layout(pane);
        let toggle = layout.action_rect(UiAction::Edit(0)).unwrap();
        let trial = layout.action_rect(UiAction::Trial(0)).unwrap();
        click(&mut app, toggle);
        assert_eq!(
            complete_action(&mut app, ActionKind::SaveState)["events"][0],
            false
        );
        click(&mut app, trial);
        assert_eq!(app.preview_mesh(1).unwrap().info.color, 0xff0000ff);
        assert_eq!(app.song_time(), 0.0);
        assert!(app.next_action().is_none());
        app.step(0.25).unwrap();
        assert_eq!(app.preview_mesh(1).unwrap().info.color, 0xff332211);
    }
}

#[test]
fn handheld_controls_use_the_dedicated_vr_session_and_current_preview_clock() {
    let mut app = vr_app();
    for (pane, width) in [(Pane::Main, 960.0), (Pane::Right, 680.0)] {
        app.set_viewport(
            pane,
            Viewport {
                width,
                height: 600.0,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
    }
    let source = include_bytes!("../../../../tools/TestHarness/fixtures/menu-handheld.scriptsaber");
    app.sync_catalog(br#"[{"id":"body","name":"Body"}]"#)
        .unwrap();
    app.select_source("body").unwrap();
    app.register_catalog_source("body", source).unwrap();
    let original = app.step(0.0).unwrap();
    assert!(original.preview_handheld);
    let initial_settings = viewer(&app)["settings"].clone();
    let layout = app.layout(Pane::Main);
    assert_eq!(
        layout.hit([80.0, 524.0]),
        Some(UiAction::PreviewHandheld(true))
    );
    assert_eq!(
        layout.hit([196.0, 524.0]),
        Some(UiAction::PreviewHandheld(false))
    );
    let pointer = click_pane_control(&mut app, Pane::Main, UiAction::PreviewHandheld(false));
    assert!(!pointer.preview_handheld);
    assert_eq!(
        pointer.preview_content_generation,
        original.preview_content_generation
    );
    assert_eq!(viewer(&app)["settings"], initial_settings);

    click_pane_control(&mut app, Pane::Right, UiAction::Page(Page::Events));
    assert_eq!(
        app.layout(Pane::Right).hit([604.0, 79.0]),
        Some(UiAction::Trial(0))
    );
    click_pane_control(&mut app, Pane::Right, UiAction::Trial(0));
    let trial = app.step(0.125).unwrap();
    assert_eq!(trial.preview_time_s, 0.125);
    let mut color = |content, hand| {
        app.evaluate(content, hand, trial.preview_time_s, 0.0, usize::MAX)
            .unwrap()
            .next()
            .unwrap()
            .paint
            .stops[0]
            .color
    };
    assert_eq!(color(ContentKind::Preview, FrameHand::Right), 0xFF18FF18);
    assert_eq!(color(ContentKind::Active, FrameHand::Right), 0xFF1818FF);
    assert_eq!(color(ContentKind::Preview, FrameHand::Left), 0xFF1818FF);

    let etched = include_str!("../../../lang/tests/fixtures/etched-saber.scriptsaber");
    app.studio_command("open", etched, |reply| reply["ok"] == true);
    for (step, mode) in [("1", "texture"), ("17", "section")] {
        app.studio_command(&format!("step {step}"), "", |reply| reply["ok"] == true);
        app.step(0.0).unwrap();
        assert_eq!(viewer(&app)["source"]["displayMode"], mode);
        assert!(
            click_pane_control(&mut app, Pane::Main, UiAction::PreviewHandheld(true))
                .preview_handheld
        );
        assert!(
            !click_pane_control(&mut app, Pane::Main, UiAction::PreviewHandheld(false))
                .preview_handheld
        );
    }

    for host in [HostKind::VrSolo, HostKind::Desktop, HostKind::Web] {
        app.set_host(host);
        assert!(!app.step(0.0).unwrap().preview_handheld);
        assert!(
            app.layout(Pane::Main)
                .action_rect(UiAction::PreviewHandheld(true))
                .is_none()
        );
    }
}
