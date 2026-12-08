use super::*;
use crate::{authoring::TempoChange, catalog::SAMPLE_SOURCE};

fn point(view: Viewport, x: f32, y: f32) -> [f32; 2] {
    [x / view.width, y / view.height]
}

fn click(app: &mut App, rect: ui::Rect) {
    click_on_pane(app, Pane::Main, rect);
}

pub(crate) fn click_on_pane(app: &mut App, pane: Pane, rect: ui::Rect) -> Step {
    let point = point(
        app.views[pane as usize],
        rect.left() + rect.width() * 0.5,
        rect.top() + rect.height() * 0.5,
    );
    app.push_input(pane, Input::Press(point)).unwrap();
    app.push_input(pane, Input::Release(point)).unwrap();
    app.step(0.016).unwrap()
}

pub(crate) fn viewer_control(app: &App, control: Control) -> ui::Rect {
    pane_control(app, Pane::Main, control)
}

pub(crate) fn pane_control(app: &App, pane: Pane, control: Control) -> ui::Rect {
    app.layout(pane)
        .controls
        .into_iter()
        .find_map(|(candidate, rect)| (candidate == control).then_some(rect))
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

fn click_pane_control(app: &mut App, pane: Pane, control: Control) -> Step {
    click_on_pane(app, pane, pane_control(app, pane, control))
}

fn click_control(app: &mut App, control: Control) {
    if matches!(control, Control::OpenFolder | Control::Language)
        || (control == Control::Reset && app.page != Page::Adjustments)
    {
        click(app, viewer_control(app, Control::FileMenu));
        let rect = app
            .layout(Pane::Main)
            .menu_controls
            .into_iter()
            .find_map(|(candidate, rect)| (candidate == control).then_some(rect))
            .unwrap();
        click(app, rect);
    } else {
        click(app, viewer_control(app, control));
    }
}

const WORKSPACE_SIZES: [(f32, f32); 2] = [(960.0, 600.0), (1280.0, 720.0)];

pub(crate) fn tip_bounds(app: &App) -> Option<ui::Rect> {
    app.ui_mesh(Pane::Main)
        .unwrap()
        .vertices
        .as_chunks::<4>()
        .0
        .iter()
        .find_map(|quad| {
            if quad[0].color == ui::rgba(0x172838) && quad[0].kind == UI_PANEL {
                let [x, y] = quad[0].pos;
                let [u, v] = quad[0].uv;
                let [half_w, half_h] = quad[0].sdf_params;
                let panel = ui::Rect::new(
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

fn has_glyph(app: &mut App, rect: ui::Rect, character: char, size: f32) -> bool {
    pane_has_glyph(app, Pane::Main, rect, character, size)
}

fn pane_has_glyph(app: &mut App, pane: Pane, rect: ui::Rect, character: char, size: f32) -> bool {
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
                && (quad[2].pos[0] - quad[0].pos[0] - width).abs() < 0.0001
                && rect.contains(quad[0].pos)
        })
}

#[test]
fn retained_ui_has_valid_indices_catalog_clips_and_stable_atlas_pages() {
    let mut app = App::new().unwrap();
    assert!(matches!(
        app.ui_mesh(Pane::Main),
        Err(AppError::InvalidState)
    ));
    app.sync_catalog(r#"[{"id":"jp","name":"日本語の剣"}]"#.as_bytes())
        .unwrap();
    let step = app.step(0.0).unwrap();
    assert!(step.flags == 3);
    assert_eq!(step.atlas_pages, 1);
    let ui = app.ui_mesh(Pane::Main).unwrap();
    let layout = app.layout(Pane::Main);
    let mut offset = 0;
    for batch in &ui.batches {
        assert_eq!(batch.index_offset, offset);
        assert_eq!(batch.index_count % 6, 0);
        assert_eq!(batch.reserved, 0);
        offset += batch.index_count;
    }
    assert_eq!(offset as usize, ui.indices.len());
    assert!(
        ui.indices
            .iter()
            .all(|&index| (index as usize) < ui.vertices.len())
    );
    let row = layout.rows.row(5, 0.0).intersect(layout.rows.rect);
    assert!(
        ui.batches
            .iter()
            .filter(|batch| {
                let clip = ui::Rect(batch.clip_rect);
                batch.atlas_page == 0 && clip.intersect(row) == clip
            })
            .count()
            >= 2
    );
    assert!(ui.vertices.iter().any(|vertex| vertex.kind == UI_SDF));
    assert_eq!(app.atlas_page(0).unwrap().pixels.len(), ATLAS_SIZE.pow(2));
    let next = app.step(0.016).unwrap();
    assert_eq!(next.mesh_generations, step.mesh_generations);
    assert_eq!(next.atlas_generation, step.atlas_generation);
    assert!(next.flags == 0);
}

#[test]
fn workspace_controls_fit_in_both_languages_at_supported_sizes() {
    use crate::{
        editor::FONT_SIZE,
        screen::{SUBTITLE_SIZE, VALUE_SIZE, control_caption},
    };

    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"parameters","name":"Parameter Lab"}]"#)
        .unwrap();
    app.select_source("parameters").unwrap();
    app.register_catalog_source(
        "parameters",
        include_bytes!("../../examples/parameter-lab.scriptsaber"),
    )
    .unwrap();
    app.adjust_widget(&Widget::TrailColor, None);
    for (host, (width, height)) in [HostKind::Desktop, HostKind::Web]
        .into_iter()
        .flat_map(|host| WORKSPACE_SIZES.map(|size| (host, size)))
    {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
        app.set_host(host);
        for language in [Language::En, Language::Ja] {
            app.settings.language = language;
            for page in Page::ALL {
                click_control(&mut app, Control::Page(page));
                assert_eq!(app.page, page);
                let layout = app.layout(Pane::Main);
                let measure = |text: &str, size| app.atlas.measure(text, size);
                let fits = |text: &str, rect: ui::Rect, size, padding| {
                    assert!(
                        measure(text, size) + padding <= rect.width(),
                        "{text:?} is too wide for {rect:?} at {width}x{height}"
                    );
                };
                for &(control, rect) in &layout.controls {
                    fits(
                        control_caption(control, language, host),
                        rect,
                        FONT_SIZE,
                        6.0,
                    );
                    assert!(rect.height() >= 30.0);
                    assert_eq!(
                        layout.hit([rect.left() + rect.width() / 2.0, rect.top() + 1.0], 0.0, 0),
                        Some(control)
                    );
                }

                let mut regions = layout
                    .controls
                    .iter()
                    .map(|&(_, rect)| rect)
                    .collect::<Vec<_>>();
                regions.extend([
                    layout.preview,
                    layout.title,
                    layout.status,
                    layout.rows.rect,
                ]);
                let mut playing = Swing::Stopped;
                playing.change_tempo(TempoChange::Faster);
                let mut maximum = Swing::Stopped;
                maximum.set_tempo(f64::MAX).unwrap();
                for swing in [Swing::Stopped, playing, maximum] {
                    fits(&swing.tempo_label(), layout.tempo_label, VALUE_SIZE, 8.0);
                }
                fits(
                    language.text("Stop", "停止"),
                    viewer_control(&app, Control::SwingPlayback),
                    FONT_SIZE,
                    6.0,
                );
                regions.push(layout.tempo_label);
                for (i, &rect) in regions.iter().enumerate() {
                    assert_eq!(rect.intersect(layout.viewport), rect);
                    for &other in &regions[..i] {
                        let intersection = rect.intersect(other);
                        assert!(
                            intersection.width() * intersection.height() == 0.0,
                            "{rect:?} overlaps {other:?}"
                        );
                    }
                }

                fits(
                    "ScriptSaber · Parameter Lab",
                    layout.title,
                    SUBTITLE_SIZE,
                    6.0,
                );
                for message in [
                    language.text("Settings saved", "設定を保存しました"),
                    language.text("Could not save settings", "設定を保存できませんでした"),
                ] {
                    fits(message, layout.status, VALUE_SIZE, 6.0);
                }
                assert!(layout.preview.height() >= 300.0 && layout.preview.width() >= 400.0);
                assert!(layout.preview_panel.right() < layout.tabs_panel.left());
                assert_eq!(
                    layout.source_preview_controls.height() > 0.0,
                    page == Page::Source
                );
                assert_eq!(
                    app.preview_scene().mesh_count,
                    2 * app.active_saber(FrameHand::Right).mesh_count
                );
                assert_eq!(app.preview_scene().visible, 1);
                let preview = app.preview_scene();
                assert_eq!(preview.clip_rect, layout.preview.0);

                assert_widget_labels_fit(&app, &layout, fits);
                for (control, rect) in layout.menu_controls {
                    fits(
                        control_caption(control, language, host),
                        rect,
                        FONT_SIZE,
                        6.0,
                    );
                }
            }
        }
    }
}

fn assert_vr_layout_labels(app: &App, pane: Pane) {
    use crate::{
        editor::FONT_SIZE,
        screen::{SUBTITLE_SIZE, VALUE_SIZE, control_caption},
    };

    let layout = app.layout(pane);
    let lang = app.settings.language;
    let fits = |label: &str, rect: ui::Rect, size, padding| {
        assert!(
            app.atlas.measure(label, size) + padding <= rect.width(),
            "{label:?} does not fit {rect:?} on {pane:?}"
        );
    };
    assert!(layout.menu_controls.is_empty());
    let mut regions = vec![
        layout.title,
        layout.status,
        layout.preview,
        layout.tempo_label,
        layout.rows.rect,
        layout.source_preview_controls,
    ];
    for &(control, rect) in &layout.controls {
        assert_ne!(control, Control::FileMenu);
        fits(
            control_caption(control, lang, app.host),
            rect,
            FONT_SIZE,
            if control == Control::Enabled {
                29.0
            } else {
                6.0
            },
        );
        assert!(rect.height() >= 30.0);
        assert_eq!(
            layout.hit([rect.left() + rect.width() / 2.0, rect.top() + 1.0], 0.0, 0),
            Some(control)
        );
        regions.push(rect);
    }
    assert_disjoint_regions(layout.viewport, &regions);
    if layout.title.width() > 0.0 {
        fits("Parameter Lab", layout.title, SUBTITLE_SIZE, 6.0);
        let status = format!(
            "{} · {}",
            lang.text("Adjusted", "調整済み"),
            lang.text("Could not save settings", "設定を保存できませんでした")
        );
        fits(&status, layout.status, VALUE_SIZE, 6.0);
    }
    if layout.preview.width() > 0.0 {
        let mut swing = Swing::Stopped;
        fits(&swing.tempo_label(), layout.tempo_label, VALUE_SIZE, 8.0);
        swing.set_tempo(f64::MAX).unwrap();
        fits(&swing.tempo_label(), layout.tempo_label, VALUE_SIZE, 8.0);
        fits(
            lang.text("Stop", "停止"),
            pane_control(app, pane, Control::SwingPlayback),
            FONT_SIZE,
            6.0,
        );
    }
    if layout.has_rows {
        assert_widget_labels_fit(app, &layout, fits);
    }
}

fn assert_widget_labels_fit(app: &App, layout: &Layout, fits: impl Fn(&str, ui::Rect, f32, f32)) {
    use crate::{
        editor::FONT_SIZE,
        screen::{VALUE_SIZE, control_caption, display_value},
    };

    let language = app.settings.language;
    let host = app.host;
    let measure = |text: &str, size| app.atlas.measure(text, size);
    let widgets = app.widgets();
    let mut event_count = 0;
    for (index, row) in widgets.iter().enumerate() {
        let scroll = layout.rows.reveal(index, 0.0, widgets.len());
        let rect = layout.rows.row(index, scroll);
        assert_eq!(rect.intersect(layout.rows.rect), rect);
        assert!(rect.height() >= 30.0);
        assert_eq!(
            layout.hit([rect.left() + 1.0, rect.top() + 1.0], scroll, widgets.len()),
            Some(Control::Edit(index)),
        );
        let mut label_rect = rect;
        let padding = match row.widget {
            Widget::Caption => 10.0,
            Widget::Slider {
                adjustment,
                value,
                dimension,
                ..
            } => {
                let value = if matches!(adjustment, Adjustment::Color(_)) {
                    format!("{value:.0}")
                } else {
                    display_value(value, dimension)
                };
                measure(&value, VALUE_SIZE) + 20.0
            }
            Widget::TrailColor => 61.0,
            Widget::TrailVisible => 29.0,
            Widget::Event(event) => {
                assert_eq!(event, event_count);
                event_count += 1;
                let (toggle, trial) = layout.event_controls(rect);
                assert_disjoint_regions(rect, &[toggle, trial]);
                label_rect = toggle;
                fits(
                    control_caption(Control::Trial(event), language, host),
                    trial.inset(2.0),
                    FONT_SIZE,
                    6.0,
                );
                assert_eq!(
                    layout.hit(
                        [trial.left() + 1.0, trial.top() + 1.0],
                        scroll,
                        widgets.len()
                    ),
                    Some(Control::Trial(event))
                );
                29.0
            }
        };
        fits(&row.label, label_rect, FONT_SIZE, padding);
    }
    assert_eq!(event_count, if layout.page == Page::Events { 5 } else { 0 });
}

pub(crate) fn assert_disjoint_regions(viewport: ui::Rect, regions: &[ui::Rect]) {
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

fn select_parameter_lab(app: &mut App) {
    app.sync_catalog(br#"[{"id":"parameter-lab.scriptsaber","name":"Parameter Lab"}]"#)
        .unwrap();
    app.register_catalog_source(
        "parameter-lab.scriptsaber",
        include_bytes!("../../examples/parameter-lab.scriptsaber"),
    )
    .unwrap();
    app.select_source("parameter-lab.scriptsaber").unwrap();
    complete_action(app, ActionKind::SaveState);
    let (read, _) = action(app, ActionKind::ReadSource);
    app.complete_io(
        read,
        IoResult::Success,
        include_bytes!("../../examples/parameter-lab.scriptsaber"),
    )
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
                let clip = ui::Rect(batch.clip_rect);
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

        for page in Page::ALL {
            click_pane_control(&mut app, Pane::Right, Control::Page(page));
            assert_eq!(app.page, page);
            for pane in Pane::ALL {
                assert_vr_layout_labels(&app, pane);
            }
            let main = app.layout(Pane::Main);
            assert_eq!(
                main.source_preview_controls.height() > 0.0,
                page == Page::Source
            );
            assert_eq!(app.preview_scene().clip_rect, main.preview.0);
            assert_eq!(
                app.preview_scene().mesh_count,
                2 * app.active_saber(FrameHand::Right).mesh_count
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
        layout.title,
        first,
        screen::SUBTITLE_SIZE
    ));
    assert!(pane_has_glyph(
        app,
        pane,
        layout.status,
        adjusted,
        screen::VALUE_SIZE
    ));
}

#[test]
fn vr_left_controls_save_settings_reload_and_reset() {
    let mut app = vr_app();
    select_parameter_lab(&mut app);
    app.step(0.0).unwrap();
    let enabled = pane_control(&app, Pane::Left, Control::Enabled);
    let center = point(
        app.views[Pane::Left as usize],
        (enabled.left() + enabled.right()) / 2.0,
        (enabled.top() + enabled.bottom()) / 2.0,
    );
    app.push_input(Pane::Left, Input::Move(center)).unwrap();
    assert_eq!(app.step(0.0).unwrap().flags, Pane::Left.flag());
    click_on_pane(&mut app, Pane::Left, enabled);
    assert!(!app.settings.enabled);
    assert_eq!(app.active_saber(FrameHand::Right).enabled, 0);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["enabled"],
        false
    );

    click_pane_control(&mut app, Pane::Left, Control::Language);
    assert!(app.settings.language == Language::Ja);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["language"],
        "ja"
    );
    click_pane_control(&mut app, Pane::Left, Control::OpenFolder);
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

    click_pane_control(&mut app, Pane::Right, Control::Page(Page::Events));
    let layout = app.layout(Pane::Right);
    let (toggle, _) = layout.event_controls(layout.rows.row(0, 0.0));
    click_on_pane(&mut app, Pane::Right, toggle);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["events"][0],
        false
    );
    click_pane_control(&mut app, Pane::Left, Control::Reset);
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
            click_pane_control(&mut app, pane, Control::Page(page));
            let layout = app.layout(pane);
            assert_vr_layout_labels(&app, pane);
            assert_eq!(layout.page, page);
            assert_eq!(
                layout
                    .controls
                    .iter()
                    .filter(|(control, _)| matches!(control, Control::Page(_)))
                    .count(),
                3
            );
            assert!(layout.controls.iter().all(|(control, _)| !matches!(
                control,
                Control::Page(Page::Source) | Control::NewSource
            )));
            assert_eq!(layout.source_preview_controls, ui::Rect::default());
            assert!(layout.title.right() <= layout.status.left());
            assert!(layout.status.bottom() < layout.tabs_panel.top());
            assert!(layout.preview.right() < layout.tabs_panel.left());
            assert_eq!(app.preview_scene().clip_rect, layout.preview.0);
            assert_eq!(
                app.preview_scene().mesh_count,
                2 * app.active_saber(FrameHand::Right).mesh_count
            );
            assert_eq!(app.preview_scene().studio, 0);
            assert_eq!(app.preview_scene().visible, 1);
        }

        click_pane_control(&mut app, pane, Control::Enabled);
        assert_eq!(
            complete_action(&mut app, ActionKind::SaveState)["enabled"],
            false
        );
        click_pane_control(&mut app, pane, Control::Enabled);
        assert_eq!(
            complete_action(&mut app, ActionKind::SaveState)["enabled"],
            true
        );
        click_pane_control(&mut app, pane, Control::SwingPlayback);
        assert!(matches!(app.swing, Swing::Playing(_)));
        click_pane_control(&mut app, pane, Control::SwingPlayback);
        assert_eq!(app.swing, Swing::Stopped);
        click_pane_control(&mut app, pane, Control::Page(Page::Adjustments));
        let thickness = app.layout(pane).rows.row(1, 0.0);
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
        click_pane_control(&mut app, pane, Control::Reset);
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
        click_pane_control(&mut app, pane, Control::Page(Page::Events));
        let layout = app.layout(pane);
        let (toggle, trial) = layout.event_controls(layout.rows.row(0, 0.0));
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
fn viewer_tabs_keep_their_scroll_and_selection_and_only_hit_active_rows() {
    let mut app = App::new().unwrap();
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 960.0,
            height: 600.0,
            dpi_scale: 1.0,
        },
    )
    .unwrap();
    app.sync_catalog(br#"[{"id":"a","name":"A"},{"id":"b","name":"B"},{"id":"c","name":"C"},{"id":"d","name":"D"},{"id":"e","name":"E"},{"id":"f","name":"F"}]"#).unwrap();
    let scroll_list = |app: &mut App, delta_y| {
        let rect = app.layout(Pane::Main).rows.rect;
        app.push_input(
            Pane::Main,
            Input::Scroll {
                position: point(
                    app.views[Pane::Main as usize],
                    rect.left() + 10.0,
                    rect.top() + 10.0,
                ),
                delta_y,
            },
        )
        .unwrap();
        app.step(0.0).unwrap();
    };
    scroll_list(&mut app, 59.0);
    let list = app.layout(Pane::Main).rows;
    let layout = app.layout(Pane::Main);
    let p = [list.rect.left() + 1.0, list.rect.top() + 1.0];
    assert_eq!(layout.hit(p, 59.0, 6), Some(Control::Catalog(1)));
    assert_eq!(layout.hit([p[0], p[1] - 4.0], 59.0, 6), None);
    assert_eq!(layout.hit(p, 59.0, 1), None);
    let index = app.catalog.index("a").unwrap();
    click(&mut app, list.row(index, 59.0));
    app.register_catalog_source(
        "a",
        include_bytes!("../../examples/parameter-lab.scriptsaber"),
    )
    .unwrap();
    app.adjust_widget(&Widget::TrailColor, None);
    let selected = app.settings.selected.clone();
    let focus = app.catalog_focus;
    let adjusted = viewer(&app)["contentId"].clone();
    assert_eq!(focus, Some(index));

    click_control(&mut app, Control::Page(Page::Adjustments));
    scroll_list(&mut app, 1000.0);
    let adjustment_scroll = app.scroll[Page::Adjustments as usize];
    assert!(adjustment_scroll > 0.0);
    click_control(&mut app, Control::Page(Page::Events));
    let layout = app.layout(Pane::Main);
    click(&mut app, layout.rows.row(0, 0.0));
    assert_eq!(app.settings.events, [false, true, true, true, true]);
    assert_eq!(viewer(&app)["contentId"], adjusted);

    click_control(&mut app, Control::Page(Page::Sabers));
    assert_eq!(app.settings.selected, selected);
    assert_eq!(app.catalog_focus, focus);
    assert_eq!(app.scroll[Page::Sabers as usize], 59.0);
    click_control(&mut app, Control::Page(Page::Adjustments));
    assert_eq!(app.scroll[Page::Adjustments as usize], adjustment_scroll);
}

#[test]
fn file_menu_dismisses_and_routes_only_its_items() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.load_state(br#"{"enabled":false}"#).unwrap();
        let file = viewer_control(&app, Control::FileMenu);
        assert!(
            !app.layout(Pane::Main)
                .controls
                .iter()
                .any(|(control, _)| *control == Control::Enabled)
        );
        click(&mut app, file);
        assert!(app.file_menu_open);
        let layout = app.layout(Pane::Main);
        assert_eq!(layout.preview.intersect(layout.file_menu).height(), 0.0);
        let scene = app.preview_scene();
        assert_eq!(scene.visible, 1);
        assert_eq!(scene.clip_rect, layout.preview.0);
        click(&mut app, file);
        assert!(!app.file_menu_open);

        click(&mut app, file);
        let events = viewer_control(&app, Control::Page(Page::Events));
        click(&mut app, events);
        assert!(!app.file_menu_open);
        assert_eq!(app.page, Page::Sabers);
        assert!(app.next_action().is_none());

        click_control(&mut app, Control::OpenFolder);
        assert!(!app.file_menu_open);
        let (id, payload) = action(&mut app, ActionKind::ChooseFolder);
        assert!(payload.is_empty());
        app.complete_io(id, IoResult::Canceled, &[]).unwrap();
        click_control(&mut app, Control::Language);
        let settings = complete_action(&mut app, ActionKind::SaveState);
        assert_eq!(settings["language"], "ja");
        assert_eq!(settings["enabled"], false);
        assert!(!app.file_menu_open);
    }
}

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
        app.sync_catalog(br#"[{"id":"trial","name":"Trial"}]"#)
            .unwrap();
        app.register_catalog_source("trial", source.as_bytes())
            .unwrap();
        app.select_source("trial").unwrap();
        complete_action(&mut app, ActionKind::SaveState);
        let (id, _) = action(&mut app, ActionKind::ReadSource);
        app.complete_io(id, IoResult::Success, source.as_bytes())
            .unwrap();
        click_control(&mut app, Control::Page(Page::Events));
        let color = |app: &App| app.preview_mesh(1).unwrap().info.color;
        assert_eq!(color(&app), 0xff332211);
        let row = app.layout(Pane::Main).rows.row(index, 0.0);
        let (toggle, trial) = app.layout(Pane::Main).event_controls(row);
        click(&mut app, toggle);
        let saved = complete_action(&mut app, ActionKind::SaveState);
        assert_eq!(saved["events"][index], false);
        assert_eq!(
            app.active_saber(FrameHand::Right).event_mask,
            31 & !(1 << index)
        );
        click(&mut app, trial);
        assert_eq!(color(&app), 0xff0000ff);
        assert!(app.next_action().is_none());
        assert_eq!(app.song_time(), 0.0);
        assert_eq!(
            app.evaluate(FrameHand::Right, 0.0, 0.0).unwrap()[0]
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
        assert_eq!(app.active_saber(FrameHand::Right).event_mask, 31);
    }
}

#[test]
fn extreme_viewports_keep_meshes_and_scene_finite() {
    for host in [
        HostKind::Desktop,
        HostKind::Web,
        HostKind::Vr,
        HostKind::VrSolo,
    ] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        for (width, height) in [(200.0, 120.0), (120.0, 200.0), (1.0, 1.0)] {
            for pane in Pane::ALL
                .into_iter()
                .filter(|&pane| pane == Pane::Main || host == HostKind::Vr)
            {
                app.set_viewport(
                    pane,
                    Viewport {
                        width,
                        height,
                        ..Viewport::default()
                    },
                )
                .unwrap();
            }
            for page in Page::ALL {
                app.set_page(page);
                app.step(0.0).unwrap();
                for pane in Pane::ALL.into_iter().filter(|&pane| app.has_pane(pane)) {
                    let ui = app.ui_mesh(pane).unwrap();
                    assert!(
                        ui.vertices
                            .iter()
                            .all(|vertex| vertex.pos.iter().all(|v| v.is_finite()))
                    );
                    for batch in &ui.batches {
                        let [x0, y0, x1, y1] = batch.clip_rect;
                        assert!((0.0..=x1).contains(&x0) && x1 <= width);
                        assert!((0.0..=y1).contains(&y0) && y1 <= height);
                    }
                }
                let scene = app.preview_scene();
                let [x0, y0, x1, y1] = scene.clip_rect;
                assert!(x1 >= x0 && y1 >= y0);
                assert!(
                    scene
                        .eye
                        .into_iter()
                        .chain(scene.center_m)
                        .chain(scene.clip_rect)
                        .all(f32::is_finite)
                );
            }
        }
    }
}

#[test]
fn viewer_long_catalog_labels_have_a_scrollable_tooltip_outside_the_preview() {
    let mut app = App::new().unwrap();
    let title = "長い作品名と作者の詳細".repeat(14);
    app.catalog.entries[1].title = title.clone();
    app.catalog.entries[1].author = title;
    for (width, height) in WORKSPACE_SIZES {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.25,
            },
        )
        .unwrap();
        let layout = app.layout(Pane::Main);
        let row = layout.rows.row(1, 0.0);
        let pointer = point(
            app.views[Pane::Main as usize],
            row.left() + 12.0,
            row.top() + 10.0,
        );
        app.push_input(Pane::Main, Input::Move(pointer)).unwrap();
        app.step(0.0).unwrap();
        assert!(has_glyph(&mut app, row, '長', 22.5));
        assert!(has_glyph(&mut app, row, '長', 16.5));
        assert!(has_glyph(&mut app, row, '…', 22.5));
        let popup = tip_bounds(&app).unwrap();
        let overlap = popup.intersect(layout.preview);
        assert_eq!(overlap.width() * overlap.height(), 0.0);
        click(&mut app, row);
        app.push_input(Pane::Main, Input::Move([-1.0; 2])).unwrap();
        app.step(0.0).unwrap();
        assert_eq!(tip_bounds(&app), Some(popup));
        assert_eq!(app.catalog_focus, Some(1));
        let previous = app.ui_mesh(Pane::Main).unwrap().vertices.clone();
        app.push_input(
            Pane::Main,
            Input::Scroll {
                position: point(
                    app.views[Pane::Main as usize],
                    popup.left() + 3.0,
                    popup.top() + 3.0,
                ),
                delta_y: 32.0,
            },
        )
        .unwrap();
        app.step(0.0).unwrap();
        assert_ne!(app.ui_mesh(Pane::Main).unwrap().vertices, previous);
        app.push_input(Pane::Main, Input::FocusLost).unwrap();
        app.step(0.0).unwrap();
        assert!(tip_bounds(&app).is_none());
    }
}

#[test]
fn load_state_rejects_legacy_and_unknown_settings() {
    let mut app = App::new().unwrap();
    for json in [
        br#"{"version":1,"scale":100}"#.as_slice(),
        br#"{"version":1,"adjustments":{}}"#,
        br#"{"version":1,"parts":[]}"#,
        br#"{"version":1,"label":"legacy"}"#,
        br#"{"version":2}"#,
    ] {
        assert!(matches!(
            app.load_state(json),
            Err(AppError::InvalidArgument)
        ));
    }
}

fn action(app: &mut App, kind: ActionKind) -> (u32, Vec<u8>) {
    let action = app.next_action().expect("pending action");
    assert_eq!(action.kind, kind);
    let output = (action.id, action.payload.clone());
    app.take_action();
    output
}

fn complete_action(app: &mut App, kind: ActionKind) -> serde_json::Value {
    let (id, payload) = action(app, kind);
    app.complete_io(id, IoResult::Success, b"").unwrap();
    serde_json::from_slice(&payload).unwrap()
}

fn viewer(app: &App) -> serde_json::Value {
    serde_json::from_slice(&app.viewer_json().unwrap()).unwrap()
}

#[test]
fn settings_are_saved_only_on_confirmed_changes() {
    let mut app = App::new().unwrap();
    assert!(app.next_action().is_none());
    app.load_state(br#"{"enabled":false}"#).unwrap();
    assert_eq!(
        viewer(&app)["settings"],
        serde_json::json!({
            "enabled": false, "language": "en", "version": 1,
            "selected": catalog::DEFAULT_SOURCE, "events": [true, true, true, true, true],
        })
    );
    assert_eq!(app.active_saber(FrameHand::Right).enabled, 0);
    app.set_enabled(false).unwrap();
    app.select_source(catalog::DEFAULT_SOURCE).unwrap();
    assert!(app.next_action().is_none());

    app.set_host(HostKind::VrSolo);
    click_control(&mut app, Control::Enabled);
    let id = action(&mut app, ActionKind::SaveState).0;
    app.complete_io(id, IoResult::Failed, b"").unwrap();
    assert_eq!(app.status, "Could not save settings");
    let bounds = app.layout(Pane::Main).status;
    app.step(0.0).unwrap();
    assert!(has_glyph(&mut app, bounds, 'C', screen::VALUE_SIZE));
    assert_eq!(app.active_saber(FrameHand::Right).enabled, 1);

    app.set_host(HostKind::Desktop);
    click_control(&mut app, Control::Language);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["language"],
        "ja"
    );
    app.select_source("builtin/etched-blade").unwrap();
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["selected"],
        "builtin/etched-blade"
    );

    click_control(&mut app, Control::Page(Page::Events));
    let event = app.layout(Pane::Main).rows.row(0, 0.0);
    click(&mut app, event);
    let saved = complete_action(&mut app, ActionKind::SaveState);
    assert_eq!(
        saved["events"],
        serde_json::json!([false, true, true, true, true])
    );
    assert_eq!(saved["enabled"], true);
    assert!(app.next_action().is_none());
}

#[test]
fn source_reads_only_apply_to_the_current_selection() {
    let mut app = App::new().unwrap();
    app.sync_catalog(r#"[{"id":"a","name":"日本語の剣"},{"id":"b","name":"B"}]"#.as_bytes())
        .unwrap();
    click_control(&mut app, Control::OpenFolder);
    action(&mut app, ActionKind::ChooseFolder);
    app.select_source("a").unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    let (old, payload) = action(&mut app, ActionKind::ReadSource);
    assert_eq!(payload, b"a");
    app.select_source("b").unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    let new = action(&mut app, ActionKind::ReadSource).0;
    assert_eq!(
        app.complete_io(new, IoResult::Success, b"broken"),
        Err(AppError::InvalidSource)
    );
    app.complete_io(old, IoResult::Success, SAMPLE_SOURCE)
        .unwrap();
    app.step(0.0).unwrap();
    assert_eq!(app.preview_scene().mesh_count, 0);

    app.select_source("b").unwrap();
    let retry = action(&mut app, ActionKind::ReadSource).0;
    app.complete_io(retry, IoResult::Success, SAMPLE_SOURCE)
        .unwrap();
    app.step(0.0).unwrap();
    assert!(app.preview_scene().mesh_count > 0);
}

#[test]
fn viewer_swing_uses_both_hands_and_keeps_gameplay_history_separate() {
    use crate::authoring::TempoChange::{Faster, Slower};
    let body = br#"
blade {
    let body = box(35mm, 24mm, 600mm).move(z = 300mm).onFrame {
        self.color(if events.combo > 0 { #FF0000 } else {
            if saber.speed > (1m / 1s) { #FFFFFF } else { #223344 }
        })
    }
}
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 400mm, color = context.playerColor) }
adjust { length = 1.5 }
"#;
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"body","name":"Body"}]"#)
        .unwrap();
    app.select_source("body").unwrap();
    app.register_catalog_source("body", body).unwrap();
    app.set_preview_player_colors([125, 20, 30], [5, 105, 205]);
    let right = FrameHand::Right;
    let active = app.active_mesh(right, 0).unwrap().vertices.clone();
    let geometry = |app: &App| app.preview_mesh(1).unwrap().vertices.clone();
    let color = |app: &App| app.preview_mesh(1).unwrap().info.color;
    click_control(&mut app, Control::Page(Page::Adjustments));
    app.notify(1.0, FrameNotification::Combo(10)).unwrap();
    app.step(0.0).unwrap();
    let rest = geometry(&app);
    assert_eq!(app.preview_scene().mesh_count, 2);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_eq!(app.preview_scene().trail_count, 0);
    assert_eq!(color(&app), 0xff443322);

    click_control(&mut app, Control::Tempo(Faster));
    let speed = app.preview_scene().speed_mps;
    let expected = 0.9 * 60_f32.to_radians() * std::f32::consts::TAU / 4.0;
    assert!((speed - expected).abs() < 1e-5);
    assert_eq!(color(&app), 0xffff_ffff);
    assert_eq!(app.preview_scene().trail_count, 2);
    let mut trail_colors: Vec<_> = (0..2)
        .map(|i| app.preview_trail(i).unwrap().vertices[0].color & 0xffffff)
        .collect();
    trail_colors.sort_unstable();
    assert_eq!(trail_colors, [0x1e147d, 0xcd6905]);
    app.step(1.0).unwrap();
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_ne!(geometry(&app), rest);
    assert_eq!(app.active_mesh(right, 0).unwrap().vertices, active);
    assert_eq!(app.trail_pose_count(right, 0), Some(0));
    assert_eq!(app.song_time(), 1.0);
    let paints = app.evaluate(right, 1.0, 0.0).unwrap();
    assert_eq!(paints[0].paint.stops[0].color, 0xff0000ff);

    app.step(0.125).unwrap();
    click_control(&mut app, Control::Tempo(Slower));
    assert_eq!(app.swing, Swing::Stopped);
    assert_eq!(geometry(&app), rest);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_eq!(app.preview_scene().trail_count, 0);
    assert_eq!(color(&app), 0xff443322);
    assert!(app.step(1.0).unwrap().flags & 2 == 0);

    app.adjust_widget(&Widget::TrailVisible, None);
    click_control(&mut app, Control::Tempo(Faster));
    app.step(0.05).unwrap();
    assert_ne!(geometry(&app), rest);
    assert_eq!(app.preview_scene().trail_count, 0);
}

#[test]
fn derived_source_round_trips_by_normalized_parent_content() {
    let source = r#"// adjust { comments must survive }
adjust { thickness = 1.2 param.width = 30mm }
meta {"title":"Pulse } adjust {","author":"Test","largeNumber":1e999}
param width = 20mm range(10mm, 50mm) step(10mm)
param life = 150ms range(50ms, 300ms) step(50ms)
blade { let body = box(width, 30mm, 600mm).move(z = 300mm) }
grip {}
trail {
    let original = stock
    let ribbon = plane(bottom = 0mm, top = 600mm, duration = life, opacity = 0.8).onFrame {
        self.color(#00FF00)
    }
}
"#;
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
    let text = adjusted::source(&parent, cid, values, &[0.04, 0.2])
        .unwrap()
        .unwrap();
    app.commit_adjustment(app.settings.clone(), Some(text.clone()))
        .unwrap();
    let payload = complete_action(&mut app, ActionKind::SaveAdjusted);
    assert_eq!(payload["parentContentId"], *cid);
    assert_eq!(payload["source"], text);
    assert!(text.contains("// adjust { comments must survive }"));
    assert!(text.contains(r#""title":"Pulse } adjust {""#));
    assert!(text.contains(r#""largeNumber":1e999"#));
    assert!(text.ends_with(concat!(
        "adjust {\n",
        "    thickness = 1.2\n    length = 1.5\n    trailLength = 2\n    trailOpacity = 1.5\n",
        "    trailColor = #01ABFF\n    showTrail = false\n    param.width = 0.04m\n    param.life = 0.2s\n}\n",
    )));
    assert_eq!(viewer(&app)["adjusted"], true);
    assert_ne!(viewer(&app)["contentId"], *cid);
    assert_eq!(app.active_saber(FrameHand::Right).enabled, 0);
    assert_eq!(app.active_saber(FrameHand::Right).stock_trail, 0);
    for index in [0, 1] {
        let trail = app.active_trail(index).unwrap();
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
    let ribbon = app.active_trail(1).unwrap();
    assert!((ribbon.top_m - 0.9).abs() < 1e-6);
    assert_eq!((ribbon.duration_s, ribbon.opacity), (0.4, 1.0));
    assert!(app.evaluate(FrameHand::Right, 0.0, 0.0).unwrap().is_empty());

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
    click_control(&mut restored, Control::Reset);
    let payload = complete_action(&mut restored, ActionKind::SaveAdjusted);
    assert_eq!(
        payload,
        serde_json::json!({"parentContentId": cid, "source": ""})
    );
    assert_eq!(viewer(&restored)["contentId"], *cid);
    assert_eq!(viewer(&restored)["adjusted"], false);
    assert_eq!(restored.active_saber(FrameHand::Right).stock_trail, 1);
}

#[test]
fn last_default_adjustment_deletes_the_derived_source() {
    let mut app = App::new().unwrap();
    let parent = app.parent.clone().unwrap();
    click_control(&mut app, Control::Page(Page::Adjustments));
    let thickness = app.widgets().remove(1).widget;
    app.adjust_widget(&thickness, Some(0.5));
    let saved = complete_action(&mut app, ActionKind::SaveAdjusted);
    assert_eq!(saved["parentContentId"], parent.content_id);
    assert!(
        saved["source"]
            .as_str()
            .unwrap()
            .ends_with("adjust {\n    thickness = 1.25\n}\n")
    );
    app.adjust_widget(&thickness, Some(1.0 / 3.0));
    let deleted = complete_action(&mut app, ActionKind::SaveAdjusted);
    assert_eq!(deleted["source"], "");
    assert!(app.adjusted.is_empty());
    assert_eq!(viewer(&app)["contentId"], parent.content_id);
}

#[test]
fn catalog_lists_file_names_without_the_scriptsaber_extension() {
    let mut app = App::new().unwrap();
    app.sync_catalog(
        r#"[{"id":"a","name":"halo.scriptsaber"},{"id":"b","name":"LOUD.ScriptSaber"},{"id":"c","name":"plain"},{"id":"d","name":".scriptsaber"},{"id":"e","name":"halo.scriptsaber"}]"#
            .as_bytes(),
    )
    .unwrap();
    let names = |id: &str| {
        let entry = app
            .catalog
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .unwrap();
        (entry.display_name().to_owned(), entry.title().to_owned())
    };
    assert_eq!(names("a"), ("halo".into(), "halo".into()));
    assert_eq!(names("b"), ("LOUD".into(), "LOUD".into()));
    assert_eq!(names("c"), ("plain".into(), "plain".into()));
    assert_eq!(names("d"), (".scriptsaber".into(), ".scriptsaber".into()));
    assert_eq!(names("e").0, names("a").0);
    let titled = app
        .catalog
        .entries
        .iter_mut()
        .find(|entry| entry.id == "a")
        .unwrap();
    titled.title = "Halo".into();
    assert_eq!(titled.title(), "Halo");
    assert_eq!(titled.display_name(), "halo");
}

pub(crate) fn assert_preview_fits(app: &App) {
    let scene = app.preview_scene();
    assert_eq!(scene.up, [0.0, 0.0, 1.0]);
    assert!(scene.eye[0] < 0.0);
    assert_eq!(scene.eye[1..], [0.0; 2]);
    let clip = ui::Rect(scene.clip_rect);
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
        let [x, y, z] = std::array::from_fn(|axis| {
            (point[axis] - scene.center_m[axis]) * scene.scale_from_meters
        });
        let depth = x - scene.eye[0];
        assert!((scene.near..=scene.far).contains(&depth));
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
    (scene.eye, scene.center_m, scene.scale_from_meters)
}

pub(crate) fn preview_point(app: &App, u: f32, v: f32) -> [f32; 2] {
    let rect = ui::Rect(app.preview_scene().clip_rect);
    point(
        app.views[Pane::Main as usize],
        rect.left() + u * rect.width(),
        rect.top() + v * rect.height(),
    )
}

#[test]
fn viewer_fits_adjusted_bodies_and_visible_trails_in_different_viewports() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"fit","name":"Fit"}]"#).unwrap();
    app.select_source("fit").unwrap();
    for (length, grip) in [(1300, 24), (240, 200)] {
        let source = format!(
            "blade {{ let body = box(25mm, 15mm, {length}mm).move(z = {}mm) }}
grip {{ let hilt = box({grip}mm, 20mm, 100mm).move(z = -50mm) }}
trail {{
let ribbon = plane(bottom = 0mm, top = 1.5m, duration = 150ms)
let edge = line(z = 1.6m, width = 60mm, duration = 150ms)
}}",
            length / 2
        );
        app.register_catalog_source("fit", source.as_bytes())
            .unwrap();
        let with_trails = matches!(length, 1300);
        if !with_trails {
            app.adjust_widget(&Widget::TrailVisible, None);
        }
        app.swing = Swing::Stopped;
        let mut previous = None;
        for (width, height) in WORKSPACE_SIZES {
            app.set_viewport(
                Pane::Main,
                Viewport {
                    width,
                    height,
                    ..Viewport::default()
                },
            )
            .unwrap();
            app.step(0.0).unwrap();
            assert_preview_fits(&app);
            let rest = framing(&app);
            if let Some(fit) = previous {
                assert_ne!(rest, fit);
            }
            previous = Some(rest);

            click_control(&mut app, Control::Page(Page::Adjustments));
            click_control(&mut app, Control::Tempo(TempoChange::Faster));
            assert_eq!(
                app.preview_scene().trail_count,
                if with_trails { 4 } else { 0 }
            );
            let playing = framing(&app);
            assert_eq!(rest == playing, !with_trails);
            let start = preview_point(&app, 0.2, 0.5);
            let end = preview_point(&app, 0.45, 0.5);
            app.push_input(Pane::Main, Input::Press(start)).unwrap();
            app.push_input(Pane::Main, Input::Release(end)).unwrap();
            for dt in [0.0, 0.5, 0.5, 2.0] {
                app.step(dt).unwrap();
                assert_eq!(framing(&app), playing);
                assert_preview_fits(&app);
            }
            click_control(&mut app, Control::Tempo(TempoChange::Slower));
            assert_eq!(framing(&app), rest);
        }
    }
}

#[test]
fn viewer_drag_captures_the_preview_and_reset_and_selection_clear_the_rotation() {
    let mut app = App::new().unwrap();
    let vertex = |app: &App| app.preview_mesh(0).unwrap().vertices[0].position;
    let rest = vertex(&app);
    let a = preview_point(&app, 0.125, 0.5);
    let b = preview_point(&app, 0.375, 0.5);
    let out = preview_point(&app, 0.125, 1.1);
    let send = |app: &mut App, inputs: &[fn([f32; 2]) -> Input], points: &[[f32; 2]]| {
        for (input, point) in inputs.iter().zip(points) {
            app.push_input(Pane::Main, input(*point)).unwrap();
        }
        app.step(0.0).unwrap();
    };
    send(
        &mut app,
        &[Input::Press, Input::Move, Input::Release],
        &[out, a, b],
    );
    assert_eq!(vertex(&app), rest);
    send(
        &mut app,
        &[Input::Press, Input::Move, Input::Release, Input::Move],
        &[a, b, [-1.0; 2], a],
    );
    let [x, y, z] = vertex(&app);
    assert!(
        (x + (rest[1] - 0.12)).abs() < 1e-6 && ((y - 0.12) - rest[0]).abs() < 1e-6 && z == rest[2]
    );
    let rotated = vertex(&app);
    for event in [Input::Press(b), Input::FocusLost, Input::Move(a)] {
        app.push_input(Pane::Main, event).unwrap();
    }
    assert!(app.step(0.0).unwrap().flags & 2 == 0);
    assert_eq!(vertex(&app), rotated);

    click_control(&mut app, Control::Page(Page::Adjustments));
    click_control(&mut app, Control::Tempo(TempoChange::Faster));
    app.step(0.33).unwrap();
    click_control(&mut app, Control::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rotated);

    let key = app.parent.as_ref().unwrap().content_id.clone();
    let row = app.layout(Pane::Main).rows.row(1, 0.0);
    click(&mut app, row);
    assert_ne!(app.adjusted[&key].definition.adjustments().thickness, 1.0);
    click_control(&mut app, Control::Page(Page::Events));
    let event = app.layout(Pane::Main).rows.row(4, 0.0);
    click(&mut app, event);
    assert!(!app.settings.events[4]);
    click_control(&mut app, Control::Page(Page::Adjustments));
    click_control(&mut app, Control::Tempo(TempoChange::Faster));
    click_control(&mut app, Control::Page(Page::Events));
    let playing = app.swing.json();
    click_control(&mut app, Control::Reset);
    assert_eq!(app.page, Page::Events);
    assert_eq!(app.swing.json()["bpm"], playing["bpm"]);
    assert_eq!(app.settings.events, [true; 5]);
    assert!(!app.adjusted.contains_key(&key));
    click_control(&mut app, Control::Page(Page::Adjustments));
    click_control(&mut app, Control::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rest);

    send(&mut app, &[Input::Press, Input::Release], &[a, b]);
    app.select_source("builtin/etched-blade").unwrap();
    app.select_source(catalog::DEFAULT_SOURCE).unwrap();
    app.step(0.0).unwrap();
    assert_eq!(vertex(&app), rest);
}

#[test]
fn rotation_axis_is_analog_and_only_applies_for_the_current_panel_sample() {
    let mut app = App::new().unwrap();
    app.set_host(HostKind::Vr);
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 960.0,
            height: 600.0,
            dpi_scale: 1.0,
        },
    )
    .unwrap();
    app.step(0.0).unwrap();
    let inside = |axis| Input::RotationAxis {
        position: [0.1, 0.1],
        axis,
    };
    let outside = || Input::RotationAxis {
        position: [1.0, 0.1],
        axis: 1.0,
    };

    for studio in [false, true] {
        if studio {
            app.set_page(Page::Source);
            app.step(0.0).unwrap();
        }
        for pane in [Pane::Left, Pane::Right] {
            app.push_input(pane, inside(1.0)).unwrap();
            assert_eq!(app.step(1.0).unwrap().flags, 0);
        }
        assert_eq!(app.preview_scene().studio != 0, studio);
        let index = app
            .preview_mesh(0)
            .unwrap()
            .vertices
            .iter()
            .position(|vertex| vertex.normal[0].hypot(vertex.normal[1]) > 0.5)
            .unwrap();
        let normal = |app: &App| app.preview_mesh(0).unwrap().vertices[index].normal;
        let rest = normal(&app);

        for inputs in [
            vec![inside(-0.2)],
            vec![inside(1.0), outside()],
            vec![inside(1.0), Input::FocusLost],
        ] {
            for input in inputs {
                app.push_input(Pane::Main, input).unwrap();
            }
            assert!(app.step(1.0).unwrap().flags & 2 == 0);
            assert_eq!(normal(&app), rest);
        }
        app.push_input(Pane::Main, inside(1.0)).unwrap();
        assert!(app.step(0.0).unwrap().flags & 2 == 0);

        for _ in 0..2 {
            app.push_input(Pane::Main, inside(0.6)).unwrap();
        }
        let step = app.step(1.0).unwrap();
        assert!(step.flags == 2);
        let [x, y, z] = normal(&app);
        assert!((x + rest[1]).abs() < 1e-6 && (y - rest[0]).abs() < 1e-6 && z == rest[2]);
        assert!(app.step(1.0).unwrap().flags & 2 == 0);
        assert_eq!(normal(&app), [x, y, z]);
        app.push_input(Pane::Main, inside(-1.0)).unwrap();
        app.step(0.5).unwrap();
        for (actual, expected) in normal(&app).into_iter().zip(rest) {
            assert!((actual - expected).abs() < 1e-6);
        }
    }
}
