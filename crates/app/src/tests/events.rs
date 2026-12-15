use super::super::*;
use super::support::{
    WORKSPACE_SIZES, action, assert_disjoint_regions, assert_resolved_ui, click, click_control,
    complete_action, vr_app,
};
use scriptsaber_model::FrameHand;

#[test]
fn event_switches_persist_and_trial_fire_is_isolated_from_gameplay() {
    let event_names = [
        "noteCut",
        "wrongDirection",
        "wrongHand",
        "bombCut",
        "fullCombo",
    ];
    for (index, name) in event_names.into_iter().enumerate() {
        let source = format!(
            "blade {{
                let body = box(10mm, 10mm, 800mm).onFrame {{
                    self.color(if events.{name}.elapsed < 200ms {{ #FF0000 }} else {{ #112233 }})
                }}
            }}
            grip {{}}
            trail {{}}"
        );
        let mut app = App::new().unwrap();
        let hidden = (index + 1) % event_names.len();
        app.settings.events[hidden] = false;
        let initial_mask = app.settings.mask();
        app.sync_catalog(br#"[{"id":"trial","name":"Trial"}]"#)
            .unwrap();
        app.register_catalog_source("trial", source.as_bytes())
            .unwrap();
        app.select_source("trial").unwrap();
        complete_action(&mut app, ActionKind::SaveState);
        let (id, _) = action(&mut app, ActionKind::ReadSource);
        app.complete_io(id, IoResult::Success, source.as_bytes())
            .unwrap();
        click_control(&mut app, UiAction::Page(Page::Events));
        let color = |app: &App| app.preview_mesh(1).unwrap().info.color;
        assert_eq!(color(&app), 0xff332211);
        let layout = app.layout(Pane::Main);
        assert!(
            matches!(app.widgets().as_slice(), [row] if matches!(row.widget, Widget::Event(kind) if kind == index))
        );
        assert!(layout.action_rect(UiAction::Edit(1)).is_none());
        assert!(layout.action_rect(UiAction::Trial(hidden)).is_none());
        let toggle = layout.action_rect(UiAction::Edit(0)).unwrap();
        let trial = layout.action_rect(UiAction::Trial(index)).unwrap();
        click(&mut app, toggle);
        let saved = complete_action(&mut app, ActionKind::SaveState);
        assert_eq!(saved["events"][index], false);
        assert_eq!(saved["events"][hidden], false);
        assert_eq!(
            app.saber(crate::ContentKind::Active, FrameHand::Right)
                .event_mask,
            initial_mask & !(1 << index)
        );
        click(&mut app, trial);
        assert_eq!(color(&app), 0xff0000ff);
        assert!(app.next_action().is_none());
        assert_eq!(app.song_time(), 0.0);
        assert_eq!(
            app.evaluate(
                crate::ContentKind::Active,
                FrameHand::Right,
                0.0,
                0.0,
                usize::MAX
            )
            .unwrap()
            .next()
            .unwrap()
            .paint
            .stops[0]
                .color,
            0xff332211
        );
        app.step(0.25).unwrap();
        assert_eq!(color(&app), 0xff332211);

        click(&mut app, toggle);
        assert_eq!(
            complete_action(&mut app, ActionKind::SaveState)["events"][index],
            true
        );
        assert_eq!(
            app.saber(crate::ContentKind::Active, FrameHand::Right)
                .event_mask,
            initial_mask
        );
    }
}

#[test]
fn event_tab_shows_the_localized_empty_state_in_each_host() {
    for host in [
        HostKind::Desktop,
        HostKind::Web,
        HostKind::Vr,
        HostKind::VrSolo,
    ] {
        let mut app = if host == HostKind::Vr {
            vr_app()
        } else {
            App::new().unwrap()
        };
        app.set_host(host);
        let pane = if host == HostKind::Vr {
            Pane::Right
        } else {
            Pane::Main
        };
        for (language, message) in [
            (Language::En, "This saber has no event effects"),
            (Language::Ja, "このセイバーにはイベントの演出がありません"),
        ] {
            app.settings.language = language;
            app.page = Page::Events;
            let layout = app.layout(pane);
            assert_resolved_ui(&app, &layout);
            assert!(layout.labels().any(|(text, ..)| text == message));
            assert!(layout.action_rect(UiAction::Edit(0)).is_none());
            assert!(layout.action_rect(UiAction::Trial(0)).is_none());
            for delta in [0, -10, -1, 1, 10, 100] {
                assert!(layout.action_rect(UiAction::TrialCombo(delta)).is_none());
            }
        }
    }
}

fn hundred_combo_source() -> &'static str {
    r#"blade {
    event hundredCombo = when events.combo > 0 && events.combo % 100 == 0
    let body = box(40mm, 12mm, 700mm).move(z = 350mm)
        .onFrame {
            let fade = (hundredCombo.elapsed / 300ms).clamp(0, 1)
            self.color(mix(#FFFFFF, #2863AD, fade))
        }
}
grip {}
trail {
    event hundredCombo = when events.combo > 0 && events.combo % 100 == 0
    let ribbon = plane(bottom = 0mm, top = 700mm)
        .onFrame {
            let fade = (hundredCombo.elapsed / 800ms).clamp(0, 1)
            self.color(mix(#FFFFFF, #2863AD, fade))
        }
}"#
}

#[test]
fn failed_trial_reports_the_error_and_preserves_history() {
    let tiny = format!("0.{}1", "0".repeat(308));
    let source = format!(
        "blade {{
        event edge = when events.combo > 0
        event safe = when events.combo == 0 || events.combo / {tiny} == 0
        let body = box(1mm, 1mm, 1mm).onFrame {{
            self.color(if edge.count == 1 && safe.count == 1 {{ #FFFFFF }} else {{ #000000 }})
        }}
    }} grip {{}} trail {{}}"
    );
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"trial","name":"Trial"}]"#)
        .unwrap();
    app.register_catalog_source("trial", source.as_bytes())
        .unwrap();
    app.load_state(br#"{"selected":"trial"}"#).unwrap();
    click_control(&mut app, UiAction::Page(Page::Events));
    click_control(&mut app, UiAction::TrialCombo(1));
    assert!(
        app.status.contains("Trial evaluation failed"),
        "{}",
        app.status
    );
    assert_eq!(app.assembly.trial_combo(), 0);
    app.step(0.5).unwrap();
    assert_eq!(app.assembly.trial_time(), 0.0);
}

#[test]
fn combo_trial_lights_blade_and_trail_and_keeps_the_studio_and_song_separate() {
    let mut app = App::new().unwrap();
    let source = hundred_combo_source().as_bytes();
    app.sync_catalog(br#"[{"id":"trial","name":"Trial"},{"id":"alias","name":"Alias"}]"#)
        .unwrap();
    app.register_catalog_source("trial", source).unwrap();
    app.register_catalog_source("alias", source).unwrap();
    app.select_source("trial").unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    let (id, _) = action(&mut app, ActionKind::ReadSource);
    app.complete_io(id, IoResult::Success, source).unwrap();

    let events = UiAction::Page(Page::Events);
    let combo = UiAction::TrialCombo;
    let blade = |app: &App| app.preview_mesh(1).unwrap().info.color;
    let trail = |app: &App| app.preview_trail(0).unwrap().vertices[0].color & 0xffffff;
    let colors = |app: &App| (blade(app), trail(app));
    click_control(&mut app, events);
    assert!(app.studio.is_none());
    click_control(&mut app, UiAction::SwingPlayback);
    let base = colors(&app);
    assert_eq!(base, (0xffad6328, 0xad6328));
    click_control(&mut app, combo(-10));
    assert_eq!(app.assembly.trial_combo(), 0);
    assert_eq!(colors(&app), base);

    app.assembly.set_trial_combo(99).unwrap();
    click_control(&mut app, combo(1));
    assert_eq!(app.assembly.trial_combo(), 100);
    let flash = (0xffffffff, 0xffffff);
    assert_eq!(colors(&app), flash);
    app.step(0.4).unwrap();
    assert_eq!(blade(&app), base.0);
    let fading = trail(&app);
    assert_ne!(fading, base.1);
    assert_ne!(fading, flash.1);
    app.assembly.set_trial_combo(100).unwrap();
    app.scene_dirty = true;
    app.step(0.0).unwrap();
    assert_eq!(colors(&app), (base.0, fading));
    app.step(0.41).unwrap();
    assert_eq!(colors(&app), base);

    click_control(&mut app, UiAction::Page(Page::Source));
    let studio_status = |app: &App| app.studio.as_ref().unwrap().status();
    assert_eq!(studio_status(&app)["combo"], 0);
    click_control(&mut app, events);
    let studio_before = studio_status(&app);
    assert_eq!(app.assembly.trial_combo(), 100);
    click_control(&mut app, combo(0));
    assert_eq!(app.assembly.trial_combo(), 0);
    click_control(&mut app, combo(100));
    assert_eq!(colors(&app), flash);
    assert_eq!(studio_status(&app)["combo"], studio_before["combo"]);
    assert_eq!(
        studio_status(&app)["previewTime"],
        studio_before["previewTime"]
    );
    assert_eq!(app.song_time(), 0.0);
    let game = app
        .evaluate(
            crate::ContentKind::Active,
            FrameHand::Right,
            0.0,
            0.0,
            usize::MAX,
        )
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(game.paint.stops[0].color, base.0);
    assert!(app.next_action().is_none());

    click_control(&mut app, UiAction::SwingPlayback);
    app.step(0.31).unwrap();
    assert_eq!(blade(&app), base.0);
    app.assembly.set_trial_combo(u32::MAX - 1).unwrap();
    click_control(&mut app, combo(10));
    assert_eq!(app.assembly.trial_combo(), u32::MAX);
    click_control(&mut app, combo(-1));
    assert_eq!(app.assembly.trial_combo(), u32::MAX - 1);
    click_control(&mut app, UiAction::Reset);
    assert_eq!(app.assembly.trial_combo(), 0);

    click_control(&mut app, combo(100));
    assert_eq!(blade(&app), flash.0);
    app.reset_song().unwrap();
    app.step(0.0).unwrap();
    assert_eq!(app.assembly.trial_combo(), 0);
    assert_eq!(blade(&app), base.0);

    click_control(&mut app, combo(100));
    app.select_source("alias").unwrap();
    app.step(0.0).unwrap();
    assert_eq!(app.assembly.trial_combo(), 0);
    assert_eq!(blade(&app), base.0);
}

#[test]
fn combo_controls_and_built_in_events_fit_each_host_in_both_languages() {
    let source = hundred_combo_source();
    let mixed = source.replace(
        "grip {}",
        "grip {
            event cuts = when events.noteCut.count > 0 || events.wrongDirection.count > 0
                || events.wrongHand.count > 0 || events.bombCut.count > 0
                || events.fullCombo.count > 0
        }",
    );
    for (host, sizes) in [
        (HostKind::Desktop, WORKSPACE_SIZES.as_slice()),
        (HostKind::Web, WORKSPACE_SIZES.as_slice()),
        (HostKind::Vr, &[(560.0, 520.0), (680.0, 600.0)]),
        (HostKind::VrSolo, &[(840.0, 480.0)]),
    ] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        let pane = app.catalog_pane();
        app.sync_catalog(br#"[{"id":"trial","name":"Trial"}]"#)
            .unwrap();
        app.select_source("trial").unwrap();
        app.page = Page::Events;
        for (source, event_count) in [(source, 0), (mixed.as_str(), 5)] {
            app.register_catalog_source("trial", source.as_bytes())
                .unwrap();
            for &(width, height) in sizes {
                app.set_viewport(
                    pane,
                    Viewport {
                        width,
                        height,
                        dpi_scale: 1.0,
                    },
                )
                .unwrap();
                for (language, caption) in [(Language::En, "Combo: 0"), (Language::Ja, "コンボ: 0")]
                {
                    app.settings.language = language;
                    let layout = app.layout(pane);
                    assert_resolved_ui(&app, &layout);
                    let title = layout
                        .labels()
                        .find(|(text, ..)| *text == caption)
                        .unwrap()
                        .1;
                    let mut regions = vec![title];
                    for delta in [0, -10, -1, 1, 10, 100] {
                        regions.push(layout.action_rect(UiAction::TrialCombo(delta)).unwrap());
                    }
                    let list = layout.list(SlotId::RowsList);
                    assert_eq!(list.count, event_count);
                    for index in 0..event_count {
                        regions.push(layout.action_rect(UiAction::Edit(index)).unwrap());
                        regions.push(layout.action_rect(UiAction::Trial(index)).unwrap());
                        assert_eq!(
                            list.row(index, 0.0).intersect(list.rect),
                            list.row(index, 0.0)
                        );
                    }
                    assert_disjoint_regions(layout.slot(SlotId::TabsPanel), &regions);
                }
            }
        }
    }
}
