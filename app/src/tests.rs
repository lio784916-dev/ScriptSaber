use super::*;
use crate::{authoring::TempoChange, catalog::SAMPLE_SOURCE, settings::Adjustments};

fn point(view: Viewport, x: f32, y: f32) -> [f32; 2] {
    [x / view.width, y / view.height]
}

fn click(app: &mut App, rect: ui::Rect) {
    let point = point(
        app.view,
        rect.left() + rect.width() * 0.5,
        rect.top() + rect.height() * 0.5,
    );
    app.push_input(Input::Press(point)).unwrap();
    app.push_input(Input::Release(point)).unwrap();
    app.step(0.016).unwrap();
}

pub(crate) fn viewer_control(app: &App, control: Control) -> ui::Rect {
    app.layout()
        .controls
        .into_iter()
        .find_map(|(candidate, rect)| (candidate == control).then_some(rect))
        .expect("control on the active Viewer tab")
}

fn click_control(app: &mut App, control: Control) {
    click(app, viewer_control(app, control));
}

const VIEWER_SIZES: [(f32, f32, HostKind); 4] = [
    (1280.0, 720.0, HostKind::Desktop),
    (390.0, 844.0, HostKind::Web),
    (960.0, 600.0, HostKind::Vr),
    (840.0, 480.0, HostKind::Vr),
];

pub(crate) fn tip_bounds(app: &App) -> Option<ui::Rect> {
    app.ui()
        .unwrap()
        .vertices
        .as_chunks::<4>()
        .0
        .iter()
        .find_map(|quad| {
            if quad[0].color == ui::rgba(0x172838) && quad[0].kind == UI_SOLID {
                let [left, top] = quad[0].pos;
                let [right, bottom] = quad[2].pos;
                Some(ui::Rect::new(left, top, right, bottom))
            } else {
                None
            }
        })
}

fn has_glyph(app: &mut App, rect: ui::Rect, character: char, size: f32) -> bool {
    let glyph = app.atlas.image(character).unwrap();
    let width = (glyph.bounds[2] - glyph.bounds[0]) * size;
    app.ui()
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
    assert!(matches!(app.ui(), Err(AppError::InvalidState)));
    app.sync_catalog(r#"[{"id":"jp","name":"日本語の剣"}]"#.as_bytes())
        .unwrap();
    let step = app.step(0.0).unwrap();
    assert!(step.ui_changed && step.scene_changed);
    assert_eq!(step.atlas_pages, 1);
    let ui = app.ui().unwrap();
    let layout = app.layout();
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
    let row = layout.rows.row(6, 0.0).intersect(layout.rows.rect);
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
    assert_eq!(next.mesh_generation, step.mesh_generation);
    assert_eq!(next.atlas_generation, step.atlas_generation);
    assert!(!next.ui_changed && !next.scene_changed);
}

#[test]
fn viewer_controls_fit_in_both_languages_and_all_supported_viewports() {
    use crate::{
        editor::{FIELD_PADDING, FONT_SIZE, TEXT_ROW},
        screen::{SUBTITLE_SIZE, VALUE_SIZE, control_caption, display_value},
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
    let key = app.adjustment_key().unwrap().to_owned();
    app.settings.adjustments.entry(key).or_default().trail_color = Some([1, 2, 3]);
    for (width, height, host) in VIEWER_SIZES {
        app.set_viewport(Viewport {
            width,
            height,
            dpi_scale: 1.0,
        })
        .unwrap();
        app.set_host(host);
        for language in [Language::En, Language::Ja] {
            app.settings.language = language;
            for page in [Page::Sabers, Page::Adjustments, Page::Events] {
                click_control(&mut app, Control::Page(page));
                assert_eq!(app.page, page);
                let layout = app.layout();
                let measure = |text: &str, size| app.atlas.measure(text, size);
                let fits = |text: &str, rect: ui::Rect, size, padding| {
                    assert!(
                        measure(text, size) + padding <= rect.width(),
                        "{text:?} is too wide for {rect:?} at {width}x{height}"
                    );
                };
                for &(control, rect) in &layout.controls {
                    let padding = if control == Control::Label {
                        2.0 * FIELD_PADDING
                    } else {
                        6.0
                    };
                    fits(
                        control_caption(control, language, host),
                        rect,
                        FONT_SIZE,
                        padding,
                    );
                    assert!(rect.height() >= TEXT_ROW);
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
                if page == Page::Adjustments {
                    let mut playing = Swing::Stopped;
                    playing.change_tempo(TempoChange::Faster);
                    let mut maximum = Swing::Stopped;
                    maximum.set_tempo(f64::MAX).unwrap();
                    for swing in [Swing::Stopped, playing, maximum] {
                        fits(
                            &swing.tempo_label(language),
                            layout.tempo_label,
                            VALUE_SIZE,
                            8.0,
                        );
                    }
                    regions.push(layout.tempo_label);
                }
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

                fits("ScriptSaber", layout.title, FONT_SIZE, 10.0);
                for message in [
                    language.text("Settings saved", "設定を保存しました"),
                    language.text("Could not save settings", "設定を保存できませんでした"),
                ] {
                    fits(message, layout.status, SUBTITLE_SIZE, 8.0);
                }
                assert!(layout.preview.height() >= 200.0);
                assert!(layout.preview.width() * layout.preview.height() >= 400.0 * 200.0);
                if width < height {
                    assert!(layout.preview_panel.bottom() < layout.tabs_panel.top());
                } else {
                    assert!(layout.preview.width() >= 400.0);
                    assert!(layout.tabs_panel.right() < layout.preview_panel.left());
                }
                assert_eq!(app.preview_scene().visible, 1);
                let preview = app.preview_scene();
                assert_eq!(preview.clip_rect, layout.preview.0);

                let widgets = app.widgets();
                let mut event_count = 0;
                for (index, row) in widgets.iter().enumerate() {
                    let scroll = layout.rows.reveal(index, 0.0, widgets.len());
                    let rect = layout.rows.row(index, scroll);
                    assert_eq!(rect.intersect(layout.rows.rect), rect);
                    assert!(rect.height() >= TEXT_ROW);
                    assert_eq!(
                        layout.hit([rect.left() + 1.0, rect.top() + 1.0], scroll, widgets.len()),
                        Some(Control::Edit(index)),
                    );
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
                            29.0
                        }
                    };
                    fits(&row.label, rect, FONT_SIZE, padding);
                }
                assert_eq!(event_count, if page == Page::Events { 5 } else { 0 });
            }
        }
    }
}

#[test]
fn viewer_tabs_keep_their_scroll_and_selection_and_only_hit_active_rows() {
    let mut app = App::new().unwrap();
    app.set_viewport(Viewport {
        width: 390.0,
        height: 844.0,
        dpi_scale: 1.0,
    })
    .unwrap();
    let scroll_list = |app: &mut App, delta_y| {
        let rect = app.layout().rows.rect;
        app.push_input(Input::Scroll {
            position: point(app.view, rect.left() + 10.0, rect.top() + 10.0),
            delta_y,
        })
        .unwrap();
        app.step(0.0).unwrap();
    };
    scroll_list(&mut app, 59.0);
    let list = app.layout().rows;
    let layout = app.layout();
    let p = [list.rect.left() + 1.0, list.rect.top() + 1.0];
    assert_eq!(layout.hit(p, 59.0, 6), Some(Control::Catalog(1)));
    assert_eq!(layout.hit([p[0], p[1] - 4.0], 59.0, 6), None);
    assert_eq!(layout.hit(p, 59.0, 1), None);
    click_control(&mut app, Control::Target(3));
    click(&mut app, list.row(2, 59.0));
    let selected = app.settings.parts.clone();
    let focus = app.catalog_focus;
    assert_eq!(focus, Some(2));
    assert_eq!(app.target, 3);

    click_control(&mut app, Control::Page(Page::Adjustments));
    scroll_list(&mut app, 1000.0);
    let adjustment_scroll = app.scroll[Page::Adjustments as usize];
    assert!(adjustment_scroll > 0.0);
    click_control(&mut app, Control::Page(Page::Events));
    let layout = app.layout();
    click(&mut app, layout.rows.row(0, 0.0));
    assert_eq!(app.settings.events, [false, true, true, true, true]);
    assert!(app.settings.adjustments.is_empty());

    click_control(&mut app, Control::Page(Page::Sabers));
    assert_eq!(app.settings.parts, selected);
    assert_eq!(app.target, 3);
    assert_eq!(app.catalog_focus, focus);
    assert_eq!(app.scroll[Page::Sabers as usize], 59.0);
    click_control(&mut app, Control::Page(Page::Adjustments));
    assert_eq!(app.scroll[Page::Adjustments as usize], adjustment_scroll);
}

#[test]
fn viewer_long_catalog_labels_have_a_scrollable_tooltip_outside_the_preview() {
    let mut app = App::new().unwrap();
    let title = "長い作品名と作者の詳細".repeat(14);
    app.catalog.entries[1].title = title.clone();
    app.catalog.entries[1].author = title;
    for (width, height, _) in VIEWER_SIZES {
        app.set_viewport(Viewport {
            width,
            height,
            dpi_scale: 1.25,
        })
        .unwrap();
        let layout = app.layout();
        let row = layout.rows.row(1, 0.0);
        let pointer = point(app.view, row.left() + 12.0, row.top() + 10.0);
        app.push_input(Input::Move(pointer)).unwrap();
        app.step(0.0).unwrap();
        assert!(has_glyph(&mut app, row, '長', 22.5));
        assert!(has_glyph(&mut app, row, '長', 16.5));
        assert!(has_glyph(&mut app, row, '…', 22.5));
        let popup = tip_bounds(&app).unwrap();
        let overlap = popup.intersect(layout.preview);
        assert_eq!(overlap.width() * overlap.height(), 0.0);
        click(&mut app, row);
        app.push_input(Input::Move([-1.0; 2])).unwrap();
        app.step(0.0).unwrap();
        assert_eq!(tip_bounds(&app), Some(popup));
        assert_eq!(app.catalog_focus, Some(1));
        let previous = app.ui().unwrap().vertices.clone();
        app.push_input(Input::Scroll {
            position: point(app.view, popup.left() + 3.0, popup.top() + 3.0),
            delta_y: 32.0,
        })
        .unwrap();
        app.step(0.0).unwrap();
        assert_ne!(app.ui().unwrap().vertices, previous);
        app.push_input(Input::FocusLost).unwrap();
        app.step(0.0).unwrap();
        assert!(tip_bounds(&app).is_none());
    }
}

#[test]
fn load_state_rejects_unknown_settings_and_adjustment_fields() {
    let mut app = App::new().unwrap();
    for json in [
        br#"{"version":1,"scale":100}"#.as_slice(),
        br#"{"version":1,"adjustments":{"builtin/stock":{"showSaber":false}}}"#,
    ] {
        assert!(matches!(
            app.load_state(json),
            Err(AppError::InvalidArgument)
        ));
    }
}

#[test]
fn load_state_fills_omitted_settings_and_adjustment_fields() {
    let mut app = App::new().unwrap();
    app.load_state(br#"{"version":1,"adjustments":{"builtin/stock":{"length":125}}}"#)
        .unwrap();

    let mut expected = Settings::default();
    expected.adjustments.insert(
        STOCK.to_owned(),
        Adjustments {
            length: 125,
            ..Adjustments::default()
        },
    );
    assert_eq!(
        serde_json::to_value(&app.settings).unwrap(),
        serde_json::to_value(expected).unwrap(),
    );
}

#[test]
fn viewer_save_persists_utf8_text_and_reports_success_and_failure_in_the_header() {
    let mut app = App::new().unwrap();
    app.sync_catalog(r#"[{"id":"jp","name":"日本語の剣"}]"#.as_bytes())
        .unwrap();
    click_control(&mut app, Control::OpenFolder);
    assert_eq!(app.next_action().unwrap().kind, ActionKind::ChooseFolder);
    app.take_action();
    let external = app.layout().rows.row(6, 0.0);
    click(&mut app, external);
    let action = app.next_action().unwrap();
    assert_eq!(
        (action.kind, action.payload.as_slice()),
        (ActionKind::ReadSource, b"jp".as_slice())
    );
    let id = action.id;
    app.take_action();
    app.complete_io(id, IoResult::Success, SAMPLE_SOURCE)
        .unwrap();
    assert_eq!(app.preview_scene().visible, 1);

    click_control(&mut app, Control::Label);
    app.push_input(Input::Preedit("にほん".into())).unwrap();
    assert!(app.step(0.02).unwrap().text_focused);
    assert_eq!(app.editor.preedit, "にほん");
    app.push_input(Input::Text("日本A".into())).unwrap();
    app.push_input(Input::Key(Key::Left)).unwrap();
    app.push_input(Input::Key(Key::Backspace)).unwrap();
    app.step(0.02).unwrap();
    assert_eq!(app.editor.text, "日A");
    assert!(app.editor.preedit.is_empty());

    let bounds = app.layout().status;
    for (result, expected) in [
        (IoResult::Failed, "Could not save settings"),
        (IoResult::Success, "Settings saved"),
    ] {
        click_control(&mut app, Control::Save);
        let action = app.next_action().unwrap();
        assert_eq!(action.kind, ActionKind::SaveState);
        let saved: serde_json::Value = serde_json::from_slice(&action.payload).unwrap();
        assert_eq!(saved["label"], "日A");
        assert!(saved.get("scale").is_none());
        assert!(saved.get("visible").is_none());
        assert!(saved.get("page").is_none());
        let id = action.id;
        app.take_action();
        app.complete_io(id, result, b"").unwrap();
        assert!(app.step(0.0).unwrap().ui_changed);
        assert_eq!(app.status, expected);
        assert!(has_glyph(
            &mut app,
            bounds,
            expected.chars().next().unwrap(),
            screen::SUBTITLE_SIZE
        ));
    }
}

#[test]
fn only_latest_source_and_clipboard_results_are_applied() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"a","name":"A"},{"id":"b","name":"B"}]"#)
        .unwrap();
    app.select_source("a").unwrap();
    let old = app.next_action().unwrap().id;
    app.take_action();
    app.select_source("b").unwrap();
    let new = app.next_action().unwrap().id;
    app.take_action();
    assert_eq!(
        app.complete_io(new, IoResult::Success, b"broken"),
        Err(AppError::InvalidSource)
    );
    app.complete_io(old, IoResult::Success, SAMPLE_SOURCE)
        .unwrap();
    assert_eq!(app.preview_scene().mesh_count, 0);

    click_control(&mut app, Control::Label);
    for _ in 0..2 {
        app.push_input(Input::Key(Key::Paste)).unwrap();
    }
    app.step(0.0).unwrap();
    let old = app.next_action().unwrap().id;
    app.take_action();
    let new = app.next_action().unwrap().id;
    app.take_action();
    app.complete_io(old, IoResult::Success, b"old").unwrap();
    app.complete_io(new, IoResult::Success, b"new").unwrap();
    assert_eq!(app.editor.text, "new");
}

#[test]
fn viewer_swing_uses_adjusted_parts_and_keeps_gameplay_history_separate() {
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
trail {}
"#;
    let trail = br#"
blade { let body = box(20mm, 20mm, 400mm).move(z = 200mm) }
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 400mm, color = context.playerColor) }
"#;
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"body","name":"Body"},{"id":"trail","name":"Trail"}]"#)
        .unwrap();
    app.select_source("body").unwrap();
    app.select_part(3, "trail").unwrap();
    app.register_catalog_source("body", body).unwrap();
    app.register_catalog_source("trail", trail).unwrap();
    let mut settings = app.settings.clone();
    let adjustment = settings
        .adjustments
        .entry(app.works[0].as_ref().unwrap().content_id.clone())
        .or_default();
    adjustment.length = 150;
    app.commit_settings(settings, app.works.clone()).unwrap();
    app.set_preview_player_color([5, 105, 205]);
    let right = FrameHand::Right;
    let rest = app.active_mesh(right, 0).unwrap().vertices.clone();
    let geometry = |app: &App| app.preview_mesh(0).unwrap().vertices.clone();
    let color = |app: &App| app.preview_mesh(0).unwrap().info.color;
    click_control(&mut app, Control::Page(Page::Adjustments));
    app.notify(1.0, FrameNotification::Combo(10)).unwrap();
    app.step(0.0).unwrap();
    assert_eq!(geometry(&app), rest);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_eq!(app.preview_scene().trail_count, 0);
    assert_eq!(color(&app), 0xff443322);

    click_control(&mut app, Control::Tempo(Faster));
    let speed = app.preview_scene().speed_mps;
    let expected = 0.9 * 60_f32.to_radians() * std::f32::consts::TAU / 4.0;
    assert!((speed - expected).abs() < 1e-5);
    assert_eq!(color(&app), 0xffff_ffff);
    assert_eq!(app.preview_scene().trail_count, 1);
    assert_eq!(
        app.preview_trail(0).unwrap().vertices[0].color & 0xffffff,
        0xcd6905
    );
    app.step(1.0).unwrap();
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_ne!(geometry(&app), rest);
    assert_eq!(app.active_mesh(right, 0).unwrap().vertices, rest);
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
    assert!(!app.step(1.0).unwrap().scene_changed);

    let mut settings = app.settings.clone();
    let adjustment = settings
        .adjustments
        .entry(app.works[2].as_ref().unwrap().content_id.clone())
        .or_default();
    adjustment.trail_visible = false;
    app.commit_settings(settings, app.works.clone()).unwrap();
    assert_eq!(geometry(&app), rest);
    assert_eq!(app.preview_scene().trail_count, 0);
    click_control(&mut app, Control::Tempo(Faster));
    app.step(0.05).unwrap();
    assert_ne!(geometry(&app), rest);

    app.select_source(STOCK).unwrap();
    let mut settings = app.settings.clone();
    settings
        .adjustments
        .entry(STOCK.to_owned())
        .or_default()
        .length = 150;
    app.commit_settings(settings, app.works.clone()).unwrap();
    let stock_reach = app
        .preview_trail(0)
        .unwrap()
        .vertices
        .iter()
        .map(|vertex| vertex.position[1].hypot(vertex.position[2]))
        .fold(0.0, f32::max);
    assert!((stock_reach - 0.68 * 1.5).abs() < 1e-6);
}

#[test]
fn chimera_uses_content_settings_and_independent_masked_part_histories() {
    let source = br#"
meta {"title":"Pulse","author":"Test"}
param size = 50mm range(20mm, 90mm) step(10mm)
blade {
    event pulse = when events.combo == 100
    let body = box(size, 30mm, 600mm).move(x = 8mm, z = 300mm).onFrame {
        self.color(if pulse.count > 0 && events.latest() == noteCut { #00FF00 } else { #3E4650 })
    }
}
grip {}
trail {}
"#;
    let trail = br#"
blade { let body = box(30mm, 30mm, 550mm) }
grip { let handle = box(40mm, 40mm, 120mm).onFrame { self.color(#FF0000) } }
trail {
    let original = stock
    event pulse = when events.combo == 40
    let ribbon = plane(bottom = 0mm, top = 600mm).onFrame {
        let end = if pulse.count > 0 { 1 } else { 0.3 }
        self.color(gradient(0 context.playerColor, end #00FF00))
    }
}
"#;
    let mut app = App::new().unwrap();
    app.sync_catalog(
        br#"[{"id":"a","name":"A"},{"id":"alias","name":"Alias"},{"id":"b","name":"B"}]"#,
    )
    .unwrap();
    app.register_catalog_source("a", source).unwrap();
    let copied = format!(
        "\u{feff}{}\r\n",
        std::str::from_utf8(source).unwrap().replace('\n', "\r\n")
    );
    app.register_catalog_source("alias", copied.as_bytes())
        .unwrap();
    let catalog = &app.catalog.entries;
    assert_eq!(catalog[6].content_id, catalog[7].content_id);
    assert_eq!(
        (catalog[6].title.as_str(), catalog[6].author.as_str()),
        ("Pulse", "Test")
    );

    let mut settings = app.settings.clone();
    settings.parts = ["a".to_owned(), "b".to_owned(), "b".to_owned()];
    settings.events[1] = false;
    let adjust = settings
        .adjustments
        .entry(catalog[6].content_id.clone())
        .or_default();
    adjust.parameters.insert("size".to_owned(), 0.09);
    adjust.length = 150;
    app.load_state(&serde_json::to_vec(&settings).unwrap())
        .unwrap();
    app.register_catalog_source("a", source).unwrap();
    app.register_catalog_source("b", trail).unwrap();

    let right = FrameHand::Right;
    let left = FrameHand::Left;
    let mesh = app.active_mesh(right, 0).unwrap();
    let reflected = app.active_mesh(left, 0).unwrap();
    assert_eq!(
        mesh.vertices[0].position[0],
        -reflected.vertices[0].position[0]
    );
    assert_eq!(mesh.vertices[0].uv, reflected.vertices[0].uv);
    assert_eq!(mesh.indices[1], reflected.indices[2]);
    assert!(
        mesh.vertices
            .iter()
            .any(|v| (v.position[2] - 0.9).abs() < 0.00001)
    );
    assert!(
        mesh.vertices
            .iter()
            .any(|v| (v.position[0] - 0.053).abs() < 0.00001)
    );
    assert_eq!(app.active_saber(right).stock_trail, 1);
    assert_eq!(
        (
            app.active_trail(0).unwrap().kind,
            app.active_trail(1).unwrap().kind
        ),
        (0, 1)
    );

    app.notify(0.1, FrameNotification::Combo(99)).unwrap();
    app.notify(0.2, FrameNotification::Combo(100)).unwrap();
    app.notify(0.25, FrameNotification::Combo(101)).unwrap();
    app.notify(
        0.3,
        FrameNotification::Cut {
            hand: right,
            kind: FrameEvent::NoteCut,
        },
    )
    .unwrap();
    app.notify(
        0.3,
        FrameNotification::Cut {
            hand: right,
            kind: FrameEvent::WrongDirection,
        },
    )
    .unwrap();
    let colors = app.evaluate(right, 0.4, 0.0).unwrap();
    let left_colors = app.evaluate(left, 0.4, 0.0).unwrap();
    assert_eq!(
        (
            colors[0].target,
            colors[0].index,
            colors[0].paint.stops[0].color
        ),
        (0, 0, 0xff00ff00)
    );
    assert_eq!(
        (
            colors[1].target,
            colors[1].index,
            colors[1].paint.stops[0].color
        ),
        (0, 1, 0xff0000ff)
    );
    assert_eq!(
        (
            colors[2].target,
            colors[2].index,
            colors[2].paint.stops[1].age
        ),
        (1, 1, 0.3)
    );
    assert_eq!(left_colors[0].paint.stops[0].color, 0xff50463e);
    app.notify(0.5, FrameNotification::Combo(40)).unwrap();
    let gradient = app
        .trail_colors(1, Some((right, 0.5, 0.0)), [10, 20, 30], &[0.0, 1.0])
        .unwrap();
    assert_eq!(
        (
            gradient[0].color,
            gradient[0].bloom_alpha,
            gradient[1].color
        ),
        (0xff1e140a, 1.0, 0xff00ff00)
    );

    app.select_part(1, "alias").unwrap();
    app.register_catalog_source("alias", copied.as_bytes())
        .unwrap();
    assert!(
        app.active_mesh(right, 0)
            .unwrap()
            .vertices
            .iter()
            .any(|v| (v.position[0] - 0.053).abs() < 0.00001)
    );
    app.select_part(1, STOCK).unwrap();
    assert_eq!(
        (
            app.active_saber(right).stock_body,
            app.active_saber(right).mesh_count,
            app.active_saber(right).trail_count
        ),
        (1, 0, 2)
    );
    assert_eq!(app.preview_scene().mesh_count, 2);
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
        app.view,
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
            let mut settings = app.settings.clone();
            settings
                .adjustments
                .entry(app.works[2].as_ref().unwrap().content_id.clone())
                .or_default()
                .trail_visible = false;
            app.commit_settings(settings, app.works.clone()).unwrap();
        }
        app.swing = Swing::Stopped;
        let mut previous = None;
        for (width, height) in [(960.0, 600.0), (390.0, 844.0)] {
            app.set_viewport(Viewport {
                width,
                height,
                ..Viewport::default()
            })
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
                if with_trails { 2 } else { 0 }
            );
            let playing = framing(&app);
            assert_eq!(rest == playing, !with_trails);
            let start = preview_point(&app, 0.2, 0.5);
            let end = preview_point(&app, 0.45, 0.5);
            app.push_input(Input::Press(start)).unwrap();
            app.push_input(Input::Release(end)).unwrap();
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
            app.push_input(input(*point)).unwrap();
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
    assert!((x + rest[1]).abs() < 1e-6 && (y - rest[0]).abs() < 1e-6 && z == rest[2]);
    let rotated = vertex(&app);
    for event in [Input::Press(b), Input::FocusLost, Input::Move(a)] {
        app.push_input(event).unwrap();
    }
    assert!(!app.step(0.0).unwrap().scene_changed);
    assert_eq!(vertex(&app), rotated);

    click_control(&mut app, Control::Page(Page::Adjustments));
    click_control(&mut app, Control::Tempo(TempoChange::Faster));
    app.step(0.33).unwrap();
    click_control(&mut app, Control::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rotated);

    let key = app.adjustment_key().unwrap().to_owned();
    let row = app.layout().rows.row(1, 0.0);
    click(&mut app, row);
    assert_ne!(app.settings.adjustments[&key].thickness, 100);
    app.settings.adjustments.insert(
        STOCK.to_owned(),
        Adjustments {
            length: 125,
            ..Adjustments::default()
        },
    );
    click_control(&mut app, Control::Page(Page::Events));
    let event = app.layout().rows.row(4, 0.0);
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
    assert!(!app.settings.adjustments.contains_key(&key));
    assert_eq!(app.settings.adjustments[STOCK].length, 125);
    click_control(&mut app, Control::Page(Page::Adjustments));
    click_control(&mut app, Control::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rest);

    send(&mut app, &[Input::Press, Input::Release], &[a, b]);
    app.select_source(STOCK).unwrap();
    app.select_source(catalog::DEFAULT_SOURCE).unwrap();
    app.step(0.0).unwrap();
    assert_eq!(vertex(&app), rest);
}

#[test]
fn rotation_axis_is_analog_and_only_applies_for_the_current_panel_sample() {
    let mut app = App::new().unwrap();
    app.set_host(HostKind::Vr);
    app.set_viewport(Viewport {
        width: 960.0,
        height: 600.0,
        dpi_scale: 1.0,
    })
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
            click_control(&mut app, Control::Studio);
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
                app.push_input(input).unwrap();
            }
            assert!(!app.step(1.0).unwrap().scene_changed);
            assert_eq!(normal(&app), rest);
        }
        app.push_input(inside(1.0)).unwrap();
        assert!(!app.step(0.0).unwrap().scene_changed);

        for _ in 0..2 {
            app.push_input(inside(0.6)).unwrap();
        }
        let step = app.step(1.0).unwrap();
        assert!(step.scene_changed && !step.ui_changed);
        let [x, y, z] = normal(&app);
        assert!((x + rest[1]).abs() < 1e-6 && (y - rest[0]).abs() < 1e-6 && z == rest[2]);
        assert!(!app.step(1.0).unwrap().scene_changed);
        assert_eq!(normal(&app), [x, y, z]);
        app.push_input(inside(-1.0)).unwrap();
        app.step(0.5).unwrap();
        for (actual, expected) in normal(&app).into_iter().zip(rest) {
            assert!((actual - expected).abs() < 1e-6);
        }
    }
}
