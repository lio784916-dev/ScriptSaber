use scriptsaber_model::{FrameHand, FrameNotification};

use super::*;
use crate::{
    authoring::{TempoChange, builtin_examples},
    ui::theme::THEME,
};

const PRISM: &[u8] = include_bytes!("../../core/tests/fixtures/compact-prism-core.scriptsaber");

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

pub(crate) fn viewer_control(app: &App, control: UiAction) -> ui::Rect {
    pane_control(app, Pane::Main, control)
}

pub(crate) fn pane_control(app: &App, pane: Pane, control: UiAction) -> ui::Rect {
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

fn click_pane_control(app: &mut App, pane: Pane, control: UiAction) -> Step {
    click_on_pane(app, pane, pane_control(app, pane, control))
}

fn click_control(app: &mut App, control: UiAction) {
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

pub(crate) fn pane_has_glyph(
    app: &mut App,
    pane: Pane,
    rect: ui::Rect,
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

#[test]
fn retained_ui_has_valid_indices_catalog_clips_and_stable_atlas_pages() {
    let mut app = App::new().unwrap();
    assert!(matches!(
        app.ui_mesh(Pane::Main),
        Err(AppError::InvalidState)
    ));
    app.sync_catalog(r#"[{"id":"jp","name":"日本語の剣"}]"#.as_bytes())
        .unwrap();
    let list = app.layout(Pane::Main).list(SlotId::RowsList);
    let scroll = list.max_scroll();
    app.scroll[Page::Sabers as usize] = scroll;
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
    let row = layout
        .list(SlotId::RowsList)
        .row(app.catalog.index("jp").unwrap(), scroll)
        .intersect(layout.list(SlotId::RowsList).rect);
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
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"parameters","name":"Parameter Lab"}]"#)
        .unwrap();
    app.select_source("parameters").unwrap();
    app.register_catalog_source(
        "parameters",
        include_bytes!("../../core/tests/fixtures/parameter-lab.scriptsaber"),
    )
    .unwrap();
    app.adjust_widget(&Widget::TrailColor, None);
    for host in [HostKind::Desktop, HostKind::Web] {
        app.set_host(host);
        for (width, height) in WORKSPACE_SIZES {
            app.set_viewport(
                Pane::Main,
                Viewport {
                    width,
                    height,
                    dpi_scale: 1.0,
                },
            )
            .unwrap();
            for language in [Language::En, Language::Ja] {
                app.settings.language = language;
                for page in Page::ALL {
                    click_control(&mut app, UiAction::Page(page));
                    assert_eq!(app.page, page);
                    app.message("Could not save settings", "設定を保存できませんでした");
                    let layout = app.layout(Pane::Main);
                    let preview = layout.slot(SlotId::Preview);
                    assert!(preview.width() >= 400.0 && preview.height() >= 300.0);
                    assert!(
                        layout.slot(SlotId::PreviewPanel).right()
                            < layout.slot(SlotId::TabsPanel).left()
                    );
                    assert_eq!(
                        layout.slot(SlotId::SourcePreviewControls).has_area(),
                        page.uses_studio()
                    );
                    assert_eq!(
                        app.preview_scene().mesh_count,
                        2 * app
                            .saber(crate::ContentKind::Active, FrameHand::Right)
                            .mesh_count
                    );
                    assert_eq!(app.preview_scene().visible, 1);
                    let content = if page.uses_studio() {
                        layout.slot(SlotId::SourcePreviewContent)
                    } else {
                        preview
                    };
                    assert_eq!(app.preview_scene().clip_rect, content.0);
                    assert_folder_tabs(&layout, &Page::ALL);
                    assert_resolved_ui(&app, &layout);
                    assert_widget_rows(&mut app, Pane::Main);

                    app.set_file_menu(true);
                    let menu = app.layout(Pane::Main);
                    assert_resolved_ui(&app, &menu);
                    let mut actions = vec![
                        UiAction::OpenFolder,
                        UiAction::Reset,
                        UiAction::ExportSession,
                        UiAction::ImportSession,
                    ];
                    if host == HostKind::Web {
                        assert!(menu.action_rect(UiAction::Language).is_none());
                    } else {
                        actions.push(UiAction::Language);
                    }
                    for action in actions {
                        let item = menu.action_rect(action).unwrap();
                        assert_eq!(item.intersect(menu.slot(SlotId::FileMenu)), item);
                    }
                    assert!(
                        !menu
                            .slot(SlotId::Preview)
                            .intersect(menu.slot(SlotId::FileMenu))
                            .has_area()
                    );
                    app.set_file_menu(false);
                    app.set_status("");
                }
            }
        }
    }
}

pub(crate) fn assert_resolved_ui(app: &App, layout: &ResolvedLayout) {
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

fn assert_vr_layout_labels(app: &App, pane: Pane) {
    let layout = app.layout(pane);
    assert!(!layout.slot(SlotId::FileMenu).has_area());
    assert!(layout.action_rect(UiAction::FileMenu).is_none());
    assert_resolved_ui(app, &layout);
}

fn assert_folder_tabs(layout: &ResolvedLayout, pages: &[Page]) {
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

fn assert_widget_rows(app: &mut App, pane: Pane) {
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
    let source = include_str!("../../core/tests/fixtures/parameter-lab.scriptsaber").replace(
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

        for &page in &Page::ALL[..4] {
            click_pane_control(&mut app, Pane::Right, UiAction::Page(page));
            assert_eq!(app.page, page);
            for pane in Pane::ALL {
                assert_vr_layout_labels(&app, pane);
                if pane == Pane::Right {
                    assert_folder_tabs(&app.layout(pane), &Page::ALL[..4]);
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
                    .hits
                    .iter()
                    .filter(|hit| matches!(hit.action, UiAction::Page(_)))
                    .count(),
                3
            );
            assert!(layout.hits.iter().all(|hit| !matches!(
                hit.action,
                UiAction::Page(Page::Source | Page::Ai) | UiAction::NewSource
            )));
            assert_eq!(
                layout.slot(SlotId::SourcePreviewControls),
                ui::Rect::default()
            );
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
    let external: Vec<_> = ('a'..='j')
        .map(|id| serde_json::json!({"id": id, "name": id.to_ascii_uppercase()}))
        .collect();
    app.sync_catalog(&serde_json::to_vec(&external).unwrap())
        .unwrap();
    let scroll_list = |app: &mut App, delta_y| {
        let rect = app.layout(Pane::Main).list(SlotId::RowsList).rect;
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
    let index = app.catalog.index("a").unwrap();
    let list = app.layout(Pane::Main).list(SlotId::RowsList);
    let catalog_scroll = list.row(index, 0.0).top() - list.rect.top();
    scroll_list(&mut app, catalog_scroll);
    let list = app.layout(Pane::Main).list(SlotId::RowsList);
    let layout = app.layout(Pane::Main);
    let p = [list.rect.left() + 20.0, list.rect.top() + 10.0];
    assert_eq!(layout.hit(p), Some(UiAction::Catalog(index)));
    assert_eq!(layout.hit([p[0], list.rect.top() - 1.0]), None);
    assert!(
        layout
            .action_rect(UiAction::Catalog(app.catalog.entries.len()))
            .is_none()
    );
    click(&mut app, list.row(index, catalog_scroll));
    app.register_catalog_source(
        "a",
        include_bytes!("../../core/tests/fixtures/parameter-lab.scriptsaber"),
    )
    .unwrap();
    app.adjust_widget(&Widget::TrailColor, None);
    let selected = app.settings.selected.clone();
    let focus = app.catalog_focus;
    let adjusted = viewer(&app)["contentId"].clone();
    assert_eq!(focus, Some(index));

    click_control(&mut app, UiAction::Page(Page::Adjustments));
    scroll_list(&mut app, 1000.0);
    let adjustment_scroll = app.scroll[Page::Adjustments as usize];
    assert!(adjustment_scroll > 0.0);
    click_control(&mut app, UiAction::Page(Page::Events));
    let layout = app.layout(Pane::Main);
    click(&mut app, layout.list(SlotId::RowsList).row(0, 0.0));
    assert_eq!(app.settings.events, [true; 5]);
    assert_eq!(viewer(&app)["contentId"], adjusted);

    click_control(&mut app, UiAction::Page(Page::Sabers));
    assert_eq!(app.settings.selected, selected);
    assert_eq!(app.catalog_focus, focus);
    assert_eq!(app.scroll[Page::Sabers as usize], catalog_scroll);
    click_control(&mut app, UiAction::Page(Page::Adjustments));
    assert_eq!(app.scroll[Page::Adjustments as usize], adjustment_scroll);
}

#[test]
fn file_menu_dismisses_and_routes_only_its_items() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.load_state(br#"{"enabled":false}"#).unwrap();
        let file = viewer_control(&app, UiAction::FileMenu);
        assert!(
            app.layout(Pane::Main)
                .action_rect(UiAction::Enabled)
                .is_none()
        );
        click(&mut app, file);
        assert!(app.file_menu_open);
        let layout = app.layout(Pane::Main);
        assert_eq!(
            layout
                .slot(SlotId::Preview)
                .intersect(layout.slot(SlotId::FileMenu))
                .height(),
            0.0
        );
        let scene = app.preview_scene();
        assert_eq!(scene.visible, 1);
        assert_eq!(scene.clip_rect, layout.slot(SlotId::Preview).0);
        click(&mut app, file);
        assert!(!app.file_menu_open);

        click(&mut app, file);
        let events = viewer_control(&app, UiAction::Page(Page::Events));
        click(&mut app, events);
        assert!(!app.file_menu_open);
        assert_eq!(app.page, Page::Sabers);
        assert!(app.next_action().is_none());

        click_control(&mut app, UiAction::OpenFolder);
        assert!(!app.file_menu_open);
        let (id, payload) = action(&mut app, ActionKind::ChooseFolder);
        assert!(payload.is_empty());
        app.complete_io(id, IoResult::Canceled, &[]).unwrap();
        if host == HostKind::Web {
            click(&mut app, file);
            assert!(
                app.layout(Pane::Main)
                    .action_rect(UiAction::Language)
                    .is_none()
            );
            click(&mut app, file);
            let mut reply = serde_json::Value::Null;
            app.studio_command("language ja", "", |value| {
                reply = value;
                true
            });
            assert_eq!(reply["ok"], true);
            assert_eq!(reply["result"]["language"], "ja");
            let settings = complete_action(&mut app, ActionKind::SaveState);
            assert_eq!(settings["language"], "ja");
            assert_eq!(settings["enabled"], false);
            let mut nosave_reply = serde_json::Value::Null;
            app.studio_command("language en nosave", "", |value| {
                nosave_reply = value;
                true
            });
            assert_eq!(nosave_reply["ok"], true);
            assert!(app.settings.language == Language::En);
            assert!(app.next_action().is_none());
        } else {
            click_control(&mut app, UiAction::Language);
            let settings = complete_action(&mut app, ActionKind::SaveState);
            assert_eq!(settings["language"], "ja");
            assert_eq!(settings["enabled"], false);
            assert!(!app.file_menu_open);
        }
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
            app.evaluate(crate::ContentKind::Active, FrameHand::Right, 0.0, 0.0)
                .unwrap()[0]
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
    include_str!("../../../docs/part-events.md")
        .split_once("```text")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
        .trim()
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
        .evaluate(crate::ContentKind::Active, FrameHand::Right, 0.0, 0.0)
        .unwrap();
    assert_eq!(game[0].paint.stops[0].color, base.0);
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
                        .eye_m
                        .into_iter()
                        .chain(scene.fit_center_m)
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
    let title = "長い作品名と作者の詳細".repeat(32);
    app.catalog.entries[0].title = title.clone();
    app.catalog.entries[0].author = title;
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
        let row = layout.list(SlotId::RowsList).row(0, 0.0);
        let pointer = point(
            app.views[Pane::Main as usize],
            row.left() + 12.0,
            row.top() + 10.0,
        );
        app.push_input(Pane::Main, Input::Move(pointer)).unwrap();
        app.step(0.0).unwrap();
        assert!(has_glyph(&mut app, row, '長', THEME.text.body));
        assert!(has_glyph(&mut app, row, '長', THEME.text.subtitle));
        assert!(has_glyph(&mut app, row, '…', THEME.text.body));
        let popup = tip_bounds(&app).unwrap();
        let overlap = popup.intersect(layout.slot(SlotId::Preview));
        assert_eq!(overlap.width() * overlap.height(), 0.0);
        click(&mut app, row);
        app.push_input(Pane::Main, Input::Move([-1.0; 2])).unwrap();
        app.step(0.0).unwrap();
        assert_eq!(tip_bounds(&app), Some(popup));
        assert_eq!(app.catalog_focus, Some(0));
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
        assert!(
            app.ui_mesh(Pane::Main).unwrap().vertices != previous,
            "scrolling the tooltip changes its vertices"
        );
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

#[test]
fn load_state_rejects_invalid_swing_bpm() {
    let mut app = App::new().unwrap();
    for state in [
        br#"{"swing_bpm":14.99}"#.as_slice(),
        br#"{"swing_bpm":1e999}"#,
        br#"{"swing_bpm":null}"#,
    ] {
        assert_eq!(app.load_state(state), Err(AppError::InvalidArgument));
    }
    for bpm in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 14.99] {
        assert!(
            !Settings {
                swing_bpm: bpm,
                ..Settings::default()
            }
            .valid()
        );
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
    let default_id = builtin_examples()[0].id();
    assert!(app.next_action().is_none());
    app.load_state(br#"{"enabled":false}"#).unwrap();
    assert_eq!(
        viewer(&app)["settings"],
        serde_json::json!({
            "enabled": false, "language": "en", "version": 1,
            "selected": default_id, "events": [true, true, true, true, true],
            "swing_bpm": 15.0,
        })
    );
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .enabled,
        0
    );
    app.set_enabled(false).unwrap();
    app.select_source(&default_id).unwrap();
    assert!(app.next_action().is_none());

    app.set_host(HostKind::VrSolo);
    click_control(&mut app, UiAction::Enabled);
    let id = action(&mut app, ActionKind::SaveState).0;
    app.complete_io(id, IoResult::Failed, b"").unwrap();
    assert_eq!(app.status, "Could not save settings");
    let bounds = app.layout(Pane::Main).slot(SlotId::Status);
    app.step(0.0).unwrap();
    assert!(has_glyph(&mut app, bounds, 'C', THEME.text.small));
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .enabled,
        1
    );

    app.set_host(HostKind::Desktop);
    click_control(&mut app, UiAction::Language);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["language"],
        "ja"
    );
    app.sync_catalog(br#"[{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.select_source("other").unwrap();
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["selected"],
        "other"
    );
    let (id, _) = action(&mut app, ActionKind::ReadSource);
    app.complete_io(id, IoResult::Success, PRISM).unwrap();

    assert!(app.next_action().is_none());
}

#[test]
fn source_reads_only_apply_to_the_current_selection() {
    let mut app = App::new().unwrap();
    app.sync_catalog(r#"[{"id":"a","name":"日本語の剣"},{"id":"b","name":"B"}]"#.as_bytes())
        .unwrap();
    click_control(&mut app, UiAction::OpenFolder);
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
    app.complete_io(old, IoResult::Success, PRISM).unwrap();
    app.step(0.0).unwrap();
    assert_eq!(app.preview_scene().mesh_count, 0);

    app.select_source("b").unwrap();
    let retry = action(&mut app, ActionKind::ReadSource).0;
    app.complete_io(retry, IoResult::Success, PRISM).unwrap();
    app.step(0.0).unwrap();
    assert!(app.preview_scene().mesh_count > 0);
}

#[test]
fn swing_remembers_tempo_after_stop_and_state_reload() {
    use crate::authoring::TempoChange::{Faster, Slower};
    use UiAction::{SwingPlayback, Tempo};

    let mut app = App::new().unwrap();
    click_control(&mut app, SwingPlayback);
    assert_eq!(
        app.swing.json(),
        serde_json::json!({"bpm": 15.0, "phase": 0.25})
    );
    assert!(app.next_action().is_none());
    click_control(&mut app, Tempo(Faster));
    let (id, saved) = action(&mut app, ActionKind::SaveState);
    app.complete_io(id, IoResult::Success, b"").unwrap();
    assert_eq!(viewer(&app)["settings"]["swing_bpm"], 30.0);
    app.step(0.5).unwrap();
    assert_ne!(app.swing.json()["phase"], 0.25);
    click_control(&mut app, SwingPlayback);
    assert_eq!(app.swing, Swing::Stopped);
    let tempo = app.layout(Pane::Main).slot(SlotId::TempoLabel);
    assert!(has_glyph(&mut app, tempo, '3', THEME.text.small));
    click_control(&mut app, Tempo(Slower));
    assert_eq!(app.swing, Swing::Stopped);
    assert_eq!(app.settings.swing_bpm, 30.0);
    click_control(&mut app, SwingPlayback);
    assert_eq!(
        app.swing.json(),
        serde_json::json!({"bpm": 30.0, "phase": 0.25})
    );
    assert!(app.next_action().is_none());

    let mut restored = App::new().unwrap();
    restored.load_state(&saved).unwrap();
    assert_eq!(restored.swing, Swing::Stopped);
    click_control(&mut restored, SwingPlayback);
    assert_eq!(restored.swing.json(), app.swing.json());

    click_control(&mut app, Tempo(Slower));
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["swing_bpm"],
        15.0
    );
    click_control(&mut app, Tempo(Slower));
    assert_eq!(app.swing, Swing::Stopped);
    click_control(&mut app, SwingPlayback);
    assert_eq!(app.swing.bpm(), Some(15.0));
    assert!(app.next_action().is_none());

    click_control(&mut restored, SwingPlayback);
    click_control(&mut restored, Tempo(Faster));
    assert_eq!(restored.swing.bpm(), Some(15.0));
    assert_eq!(
        complete_action(&mut restored, ActionKind::SaveState)["swing_bpm"],
        15.0
    );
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
    let active = app
        .saber_mesh(crate::ContentKind::Active, right, 0)
        .unwrap()
        .vertices
        .clone();
    let geometry = |app: &App| app.preview_mesh(1).unwrap().vertices.clone();
    let color = |app: &App| app.preview_mesh(1).unwrap().info.color;
    click_control(&mut app, UiAction::Page(Page::Adjustments));
    app.notify(1.0, FrameNotification::Combo(10)).unwrap();
    app.step(0.0).unwrap();
    let rest = geometry(&app);
    assert_eq!(app.preview_scene().mesh_count, 2);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_eq!(app.preview_scene().trail_count, 0);
    assert_eq!(color(&app), 0xff443322);

    click_control(&mut app, UiAction::Tempo(Faster));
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
    assert_eq!(
        app.saber_mesh(crate::ContentKind::Active, right, 0)
            .unwrap()
            .vertices,
        active
    );
    assert_eq!(
        app.trail_pose_count(crate::ContentKind::Active, right, 0),
        Some(0)
    );
    assert_eq!(app.song_time(), 1.0);
    let paints = app
        .evaluate(crate::ContentKind::Active, right, 1.0, 0.0)
        .unwrap();
    assert_eq!(paints[0].paint.stops[0].color, 0xff0000ff);

    app.step(0.125).unwrap();
    click_control(&mut app, UiAction::Tempo(Slower));
    assert_eq!(app.swing, Swing::Stopped);
    assert_eq!(geometry(&app), rest);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_eq!(app.preview_scene().trail_count, 0);
    assert_eq!(color(&app), 0xff443322);
    assert!(app.step(1.0).unwrap().flags & 2 == 0);

    app.adjust_widget(&Widget::TrailVisible, None);
    click_control(&mut app, UiAction::Tempo(Faster));
    app.step(0.05).unwrap();
    assert_ne!(geometry(&app), rest);
    assert_eq!(app.preview_scene().trail_count, 0);
}

#[test]
fn preview_content_matches_viewer_and_studio_and_tracks_static_changes() {
    use crate::ContentKind::{Active, Preview};

    let source = r#"
blade {
    let body = box(20mm, 30mm, 600mm).move(z = 300mm).onFrame {
        self.color(if events.combo > 0 { #FF0000 } else { #223344 })
    }
}
grip { let base = box(40mm, 40mm, 160mm).move(z = -80mm) }
trail { let ribbon = plane(bottom = 0mm, top = 500mm, color = #112233) }
"#;
    let mut app = App::new().unwrap();
    let initial = app.step(0.0).unwrap().preview_content_generation;
    app.sync_catalog(br#"[{"id":"body","name":"Body"}]"#)
        .unwrap();
    app.select_source("body").unwrap();
    app.register_catalog_source("body", source.as_bytes())
        .unwrap();
    let viewer = app.step(0.0).unwrap().preview_content_generation;
    assert!(viewer > initial);

    let verify_content = |app: &App| {
        let counts =
            [FrameHand::Left, FrameHand::Right].map(|hand| app.saber(Preview, hand).mesh_count);
        assert_eq!(app.preview_scene().mesh_count, counts.iter().sum::<u32>());
        for hand in [FrameHand::Left, FrameHand::Right] {
            let hand_index = hand as usize;
            let paints = app.evaluate(Preview, hand, 0.0, 0.0).unwrap();
            for index in 0..counts[hand_index] {
                let local = app.saber_mesh(Preview, hand, index).unwrap();
                let placed_index = if hand == FrameHand::Right {
                    counts[0] + index
                } else {
                    index
                };
                let placed = app.preview_mesh(placed_index).unwrap();
                assert_eq!(local.name, placed.name);
                assert_eq!(local.indices, placed.indices);
                let mut material = local.material;
                if material.color_source != 0 {
                    material.color = crate::render_data::rgb(app.preview_player_colors[hand_index]);
                    material.color_source = 0;
                }
                if let Some(update) = paints.iter().find(|p| p.target == 0 && p.index == index) {
                    material.color = update.paint.stops[0].color;
                }
                assert_eq!(material, placed.material);
                for (local, placed) in local.vertices.iter().zip(&placed.vertices) {
                    let offset = if hand == FrameHand::Left { 0.12 } else { -0.12 };
                    assert_eq!(local.normal, placed.normal);
                    assert_eq!(local.uv, placed.uv);
                    assert!((placed.position[1] - local.position[1] - offset).abs() < 1e-6);
                }
            }
        }
    };
    verify_content(&app);
    assert_eq!(app.saber_trail_name(Preview, 0), Some("ribbon"));
    assert_eq!(app.saber_trail(Preview, 0), app.saber_trail(Active, 0));
    app.notify(0.0, FrameNotification::Combo(10)).unwrap();
    assert_eq!(
        app.evaluate(Active, FrameHand::Right, 0.0, 0.0).unwrap()[0]
            .paint
            .stops[0]
            .color,
        0xff0000ff
    );
    assert_eq!(
        app.evaluate(Preview, FrameHand::Right, 0.0, 0.0).unwrap()[0]
            .paint
            .stops[0]
            .color,
        0xff443322
    );
    assert_eq!(app.step(0.0).unwrap().preview_content_generation, viewer);

    let command = |app: &mut App, command, source| {
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            true
        });
        app.step(0.0).unwrap().preview_content_generation
    };
    let studio = command(&mut app, "ai write", source);
    assert!(studio > viewer);
    verify_content(&app);
    assert_eq!(app.saber_trail_name(Preview, 0), Some("ribbon"));
    assert_eq!(command(&mut app, "ai combo 10", ""), studio);
    verify_content(&app);
    assert_eq!(app.preview_mesh(0).unwrap().material.color, 0xff0000ff);
    assert_eq!(command(&mut app, "ai rotate 15", ""), studio);
    assert_eq!(command(&mut app, "ai rotate 0", ""), studio);
    let stepped = command(&mut app, "ai step blade.body", "");
    assert!(stepped > studio);
    assert_eq!(app.saber(Preview, FrameHand::Right).mesh_count, 1);
    assert_eq!(app.saber(Preview, FrameHand::Right).trail_count, 0);
    assert_eq!(app.saber(Active, FrameHand::Right).mesh_count, 2);
    assert_eq!(
        command(&mut app, "ai capture mode 3d step blade.body", ""),
        stepped
    );
    verify_content(&app);
    assert_eq!(command(&mut app, "ai step blade.body", ""), stepped);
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
    let text = adjusted::source(&parent, &parent, values, &[0.04, 0.2])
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
        app.evaluate(crate::ContentKind::Active, FrameHand::Right, 0.0, 0.0)
            .unwrap()
            .is_empty()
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
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"a","name":"A"}]"#).unwrap();
    app.register_catalog_source(
        "a",
        br#"
param width = 23mm range(10mm, 50mm) step(10mm)
param life = 150ms range(50ms, 300ms) step(50ms)
blade { let body = box(width, 30mm, 600mm).move(z = 300mm) }
grip {}
trail { let original = stock }
adjust {
    thickness = 1.004 length = 1.5 trailLength = 1.8 trailOpacity = 0.8
    showTrail = false trailColor = #01ABFF param.width = 40mm param.life = 200ms
}
"#,
    )
    .unwrap();
    app.load_state(br#"{"selected":"a","events":[false,true,true,true,true]}"#)
        .unwrap();
    let parent = app.parent.clone().unwrap();
    click_control(&mut app, UiAction::Page(Page::Adjustments));

    let rows_with_reset = [1, 2, 3, 4, 11, 12];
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
            assert_eq!(
                layout.tip(reset).is_some(),
                rows_with_reset.contains(&index)
            );
            if rows_with_reset.contains(&index) {
                let button = layout.action_rect(reset).unwrap();
                let slider = pane_control(&app, pane, UiAction::Edit(index));
                assert!(button.right() < slider.left());
                assert_disjoint_regions(list.rect, &[button, slider]);
            }
        }
    }
    app.set_host(HostKind::Desktop);
    app.scroll[Page::Adjustments as usize] = 0.0;
    let reset = viewer_control(&app, UiAction::ResetRow(1));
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
    for index in rows_with_reset[..5].iter().copied() {
        let list = app.layout(Pane::Main).list(SlotId::RowsList);
        app.scroll[Page::Adjustments as usize] = list.reveal(index, 0.0);
        let action = UiAction::ResetRow(index);
        let button = viewer_control(&app, action);
        click(&mut app, button);
        match index {
            1 => values.thickness = defaults.thickness,
            2 => values.length = defaults.length,
            3 => values.trail_length = defaults.trail_length,
            4 => values.trail_opacity = defaults.trail_opacity,
            11 => parameters[0] = parent.definition.parameters()[0].default,
            _ => unreachable!(),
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
    click_control(&mut app, UiAction::ResetRow(1));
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
    assert!(scene.eye_m[0] < 0.0);
    assert_eq!(scene.eye_m[1..], scene.target_m[1..]);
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
    let rect = ui::Rect(app.preview_scene().clip_rect);
    point(
        app.views[Pane::Main as usize],
        rect.left() + u * rect.width(),
        rect.top() + v * rect.height(),
    )
}

fn camera_distance(scene: PreviewScene) -> f32 {
    scene
        .eye_m
        .into_iter()
        .zip(scene.target_m)
        .map(|(eye, target)| (eye - target).powi(2))
        .sum::<f32>()
        .sqrt()
}

#[test]
fn viewer_grid_matches_the_camera_and_stays_fixed_during_swing_and_drag() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.sync_catalog(br#"[{"id":"short","name":"Short"}]"#)
            .unwrap();
        app.select_source("short").unwrap();
        app.register_catalog_source(
            "short",
            b"blade { let body = box(25mm, 15mm, 700mm).move(z = 350mm) }
grip { let handle = box(20mm, 20mm, 100mm).move(z = -50mm) }
trail {}",
        )
        .unwrap();
        app.step(0.0).unwrap();
        let scene = app.preview_scene();
        let clip = ui::Rect(scene.clip_rect);
        let lines = app.preview_grid().to_owned();
        assert_eq!(lines.len(), 2 + 7 + 9);
        let marks: Vec<_> = lines.iter().filter(|line| line.mark != 0).collect();
        let pixels_per_metre =
            clip.height() / (2.0 * -scene.eye_m[0] * (scene.fov_y_radians * 0.5).tan());
        let labels = app.projected_grid.unwrap().labels;
        for ((line, z), label) in marks.into_iter().zip([0.0, 1.0]).zip(labels) {
            assert_eq!(line.start_m, [0.0, 0.3, z]);
            assert_eq!(line.end_m, [0.0, -0.3, z]);
            let [x, y] = label.unwrap();
            let expected_x = clip.left()
                + clip.width() * 0.5
                + (scene.target_m[1] - line.end_m[1]) * pixels_per_metre;
            let expected_y = clip.center_y() + (scene.target_m[2] - z) * pixels_per_metre;
            assert!((x - expected_x).abs() < 0.01 && (y - expected_y).abs() < 0.01);
        }
        for (index, line) in lines[2..9].iter().enumerate() {
            let y = (index as f32 - 3.0) / 10.0;
            assert_eq!((line.start_m, line.end_m), ([0.0, y, 0.0], [0.0, y, 1.0]));
        }

        let rest = app.preview_mesh(0).unwrap().vertices[0];
        click_control(&mut app, UiAction::SwingPlayback);
        let phased = app.step(0.75).unwrap();
        assert_eq!(phased.flags & Pane::Main.flag(), 0);
        let swung = app.preview_mesh(0).unwrap().vertices[0];
        assert_ne!(swung, rest);
        assert_eq!(app.preview_grid(), lines);
        let from = preview_point(&app, 0.25, 0.5);
        let to = preview_point(&app, 0.5, 0.5);
        app.push_input(Pane::Main, Input::Press(from)).unwrap();
        app.push_input(Pane::Main, Input::Release(to)).unwrap();
        app.step(0.0).unwrap();
        assert_ne!(app.preview_mesh(0).unwrap().vertices[0], swung);
        assert_eq!(app.preview_grid(), lines);
        assert_eq!(app.projected_grid.unwrap().labels, labels);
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
    let source = include_bytes!("../../../tools/TestHarness/fixtures/menu-handheld.scriptsaber");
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
    let color = |content, hand| {
        app.evaluate(content, hand, trial.preview_time_s, 0.0)
            .unwrap()[0]
            .paint
            .stops[0]
            .color
    };
    assert_eq!(color(ContentKind::Preview, FrameHand::Right), 0xFF18FF18);
    assert_eq!(color(ContentKind::Active, FrameHand::Right), 0xFF1818FF);
    assert_eq!(color(ContentKind::Preview, FrameHand::Left), 0xFF1818FF);

    let etched = include_str!("../../core/tests/fixtures/etched-saber.scriptsaber");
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

#[test]
fn studio_grid_appears_only_in_the_saber_preview_below_the_mode_row() {
    let source = include_str!("../../core/tests/fixtures/etched-saber.scriptsaber");
    for host in [HostKind::Desktop, HostKind::Vr] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.studio_command("open", source, |reply| reply["ok"] == true);
        for (step, mode) in [
            ("0", "preview"),
            ("1", "texture"),
            ("2", "material"),
            ("17", "section"),
            ("last", "preview"),
        ] {
            app.studio_command(&format!("step {step}"), "", |reply| {
                assert_eq!(reply["ok"], true, "{reply}");
                true
            });
            app.step(0.0).unwrap();
            let layout = app.layout(Pane::Main);
            assert_eq!(viewer(&app)["source"]["displayMode"], mode);
            let scene = app.preview_scene();
            assert_eq!(scene.clip_rect, layout.slot(SlotId::SourcePreviewContent).0);
            let has_grid = mode == "preview" && (host == HostKind::Desktop || step != "0");
            assert_eq!(scene.grid_count, if has_grid { 18 } else { 0 });
            assert_eq!(
                app.projected_grid.is_none(),
                host == HostKind::Vr || !has_grid
            );
            assert!(
                app.ui_mesh(Pane::Main)
                    .unwrap()
                    .vertices
                    .iter()
                    .any(|vertex| vertex.kind == UI_PANEL
                        && vertex.color == THEME.palette.preview_bg)
            );
        }
    }
}

#[test]
fn world_preview_fit_reserves_trail_space_when_swing_is_stopped() {
    for host in [HostKind::Vr, HostKind::VrSolo] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.sync_catalog(br#"[{"id":"fit","name":"Fit"}]"#).unwrap();
        app.select_source("fit").unwrap();
        app.register_catalog_source(
            "fit",
            b"blade { let body = box(25mm, 15mm, 700mm).move(z = 350mm) }
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 1.5m, duration = 150ms) }",
        )
        .unwrap_or_else(|error| panic!("{error:?}: {}", app.status));
        app.step(0.0).unwrap();
        let rest = framing(&app);
        let scene = app.preview_scene();
        let height = 2.0 * scene.fit_half_size_m[2];
        assert!(height > 1.5);
        assert!((scene.model_scale * height - 0.5).abs() < 1e-6);
        assert_eq!(app.preview_scene().grid_count, 18);
        assert_eq!(app.preview_scene().trail_count, 0);

        click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
        app.step(0.75).unwrap();
        assert_eq!(app.preview_scene().grid_count, 18);
        assert_eq!(app.preview_scene().trail_count, 2);
        assert_eq!(framing(&app), rest);
        assert_preview_fits(&app);

        click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
        assert_eq!(app.preview_scene().trail_count, 0);
        assert_eq!(framing(&app), rest);
    }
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
            let clip = app.preview_scene().clip_rect;
            if let Some(previous_clip) = previous {
                assert_ne!(clip, previous_clip);
            }
            previous = Some(clip);

            click_control(&mut app, UiAction::Page(Page::Adjustments));
            click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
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
            click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
            assert_eq!(framing(&app), rest);
        }
    }
}

#[test]
fn viewer_drag_captures_the_preview_and_reset_and_selection_clear_the_rotation() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"prism","name":"Prism"},{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.register_catalog_source("prism", PRISM).unwrap();
    app.load_state(br#"{"selected":"prism","events":[true,true,true,true,false]}"#)
        .unwrap();
    let vertex = |app: &App| app.preview_mesh(0).unwrap().vertices[0].position;
    let rest = vertex(&app);
    let framing = app.preview_scene();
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
    assert_eq!(app.axial_drag.camera(), scene::PreviewCamera::default());
    assert_eq!(app.preview_scene().eye_m, framing.eye_m);
    assert!(!app.preview_grid().is_empty());
    for event in [Input::Press(b), Input::FocusLost, Input::Move(a)] {
        app.push_input(Pane::Main, event).unwrap();
    }
    assert!(app.step(0.0).unwrap().flags & 2 == 0);
    assert_eq!(vertex(&app), rotated);

    click_control(&mut app, UiAction::Page(Page::Adjustments));
    click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
    app.step(0.33).unwrap();
    click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rotated);

    let key = app.parent.as_ref().unwrap().content_id.clone();
    let row = app.layout(Pane::Main).list(SlotId::RowsList).row(1, 0.0);
    click(&mut app, row);
    assert_ne!(app.adjusted[&key].definition.adjustments().thickness, 1.0);
    assert!(!app.settings.events[4]);
    click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
    click_control(&mut app, UiAction::Page(Page::Events));
    let playing = app.swing.json();
    click_control(&mut app, UiAction::Reset);
    assert_eq!(app.page, Page::Events);
    assert_eq!(app.swing.json()["bpm"], playing["bpm"]);
    assert_eq!(app.settings.events, [true; 5]);
    assert!(!app.adjusted.contains_key(&key));
    click_control(&mut app, UiAction::Page(Page::Adjustments));
    click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rest);

    send(&mut app, &[Input::Press, Input::Release], &[a, b]);
    app.select_source("other").unwrap();
    app.select_source("prism").unwrap();
    app.step(0.0).unwrap();
    assert_eq!(vertex(&app), rest);
}

#[test]
fn preview_pitch_and_wheel_zoom_update_only_the_active_3d_clip() {
    let mut app = App::new().unwrap();
    app.step(0.0).unwrap();
    let baseline = app.preview_scene();
    let center = preview_point(&app, 0.5, 0.5);
    let down = preview_point(&app, 0.5, 0.75);
    let send = |app: &mut App, input: Input| {
        app.push_input(Pane::Main, input).unwrap();
        app.step(0.0).unwrap()
    };
    let scroll = |app: &mut App, position, delta_y| {
        send(app, Input::Scroll { position, delta_y });
    };
    send(&mut app, Input::Press(center));
    send(&mut app, Input::Move(down));
    assert!((app.axial_drag.camera().pitch - 45.0).abs() < 1e-4);
    let pitched = app.preview_scene();
    assert!(pitched.eye_m[2] > pitched.target_m[2]);
    assert_eq!(pitched.grid_count, baseline.grid_count);
    send(&mut app, Input::Move([down[0], 2.0]));
    assert_eq!(app.axial_drag.camera().pitch, 89.0);
    let top = app.preview_scene();
    send(&mut app, Input::Move([down[0], -2.0]));
    assert_eq!(app.axial_drag.camera().pitch, -89.0);
    for scene in [pitched, top, app.preview_scene()] {
        assert!((camera_distance(scene) - camera_distance(baseline)).abs() < 1e-6);
        assert_eq!(scene.fov_y_radians, 38.0_f32.to_radians());
    }
    send(&mut app, Input::Release([-1.0; 2]));
    click_control(&mut app, UiAction::ResetPreviewView);
    assert_eq!(app.preview_scene(), baseline);

    let rows = app.layout(Pane::Main).slot(SlotId::RowsList);
    let outside = point(app.views[0], rows.left() + 5.0, rows.center_y());
    scroll(&mut app, outside, -120.0);
    assert_eq!(app.axial_drag.camera().zoom, 1.0);
    click_control(&mut app, UiAction::FileMenu);
    scroll(&mut app, center, -120.0);
    assert_eq!(app.axial_drag.camera().zoom, 1.0);
    send(&mut app, Input::Key(Key::Escape));
    scroll(&mut app, center, -120.0);
    assert!((app.axial_drag.camera().zoom - 1.12).abs() < 1e-6);
    assert_eq!(app.preview_scene().fov_y_radians, baseline.fov_y_radians);
    assert!(camera_distance(app.preview_scene()) < camera_distance(baseline));
    assert_eq!(app.preview_scene().grid_count, baseline.grid_count);
    scroll(&mut app, center, -100_000.0);
    assert_eq!(app.axial_drag.camera().zoom, 16.0);
    scroll(&mut app, center, 100_000.0);
    assert_eq!(app.axial_drag.camera().zoom, 0.25);
    app.load_state(b"{}").unwrap();
    assert_eq!(app.axial_drag.camera(), scene::PreviewCamera::default());
    assert_eq!(app.preview_scene(), baseline);
    scroll(&mut app, center, -120.0);
    app.sync_catalog(br#"[{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.select_source("other").unwrap();
    assert_eq!(app.axial_drag.camera(), scene::PreviewCamera::default());
}

#[test]
fn wheel_converges_on_grip_and_tip_and_increases_perspective() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"depth","name":"Depth"}]"#)
        .unwrap();
    app.select_source("depth").unwrap();
    app.register_catalog_source(
        "depth",
        b"blade { let body = box(200mm, 25mm, 1m).move(z = 500mm) }
grip { let handle = box(50mm, 50mm, 150mm).move(z = -75mm) }
trail {}",
    )
    .unwrap();
    app.step(0.0).unwrap();
    click_control(&mut app, UiAction::CyclePreviewHand);
    let initial = app.preview_scene();
    let clip = ui::Rect(initial.clip_rect);
    let project =
        |scene: PreviewScene, point| scene.projection(clip).project_centered(point).unwrap();
    let vertical_scale = |scene: PreviewScene, x| {
        let [_, y, z] = initial.target_m;
        project(scene, [x, y, z + 0.01])[1] - project(scene, [x, y, z - 0.01])[1]
    };
    let initial_ratio = vertical_scale(initial, -0.1) / vertical_scale(initial, 0.1);
    for v in [0.13, 0.87] {
        let position = preview_point(&app, 0.5, v);
        let scroll = |app: &mut App, delta_y| {
            app.push_input(Pane::Main, Input::Scroll { position, delta_y })
                .unwrap();
            app.step(0.0).unwrap();
        };
        let [x, y, z] = initial.target_m;
        let dz = (1.0 - v * 2.0) * camera_distance(initial) * (initial.fov_y_radians * 0.5).tan();
        let aimed = [x, y, z + dz];
        let before = project(initial, aimed);
        scroll(&mut app, -720.0);
        let closer = app.preview_scene();
        let after = project(closer, aimed);
        assert!((after[0] - before[0]).abs() < 0.02 && (after[1] - before[1]).abs() < 0.02);
        assert_eq!(closer.target_m[..2], initial.target_m[..2]);
        assert!((closer.target_m[2] - z) * dz > 0.0);
        assert_eq!(closer.fov_y_radians, initial.fov_y_radians);
        assert!(vertical_scale(closer, -0.1) / vertical_scale(closer, 0.1) > initial_ratio);
        assert_eq!(
            app.projected_grid.unwrap().labels.iter().flatten().count(),
            1
        );

        let zoom = app.axial_drag.camera().zoom;
        scroll(&mut app, 360.0);
        let fraction = (app.axial_drag.camera().zoom - 1.0) / (zoom - 1.0);
        let expected = z + (closer.target_m[2] - z) * fraction;
        assert!((app.preview_scene().target_m[2] - expected).abs() < 1e-6);
        scroll(&mut app, 720.0);
        assert_eq!(app.preview_scene().target_m, initial.target_m);
        click_control(&mut app, UiAction::ResetPreviewView);
        assert_eq!(app.preview_scene().hand, HandSelection::Right as u32);
        assert_eq!(app.preview_scene(), initial);
    }
}

#[test]
fn preview_hand_limits_parts_trails_fit_and_grid_and_survives_view_reset() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"hands","name":"Hands"}]"#)
        .unwrap();
    app.select_source("hands").unwrap();
    app.register_catalog_source(
        "hands",
        b"blade { let body = box(20mm, 15mm, 1m).move(z = 500mm) }
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 1m, duration = 150ms) }",
    )
    .unwrap();
    app.step(0.0).unwrap();
    click_control(&mut app, UiAction::SwingPlayback);
    app.step(0.75).unwrap();
    let both = app.preview_scene();
    assert_eq!(
        (both.mesh_count, both.trail_count, both.grid_count),
        (2, 2, 18)
    );
    for (hand, y, [min, max]) in [
        (HandSelection::Right, -0.12, [-0.3, 0.0]),
        (HandSelection::Left, 0.12, [0.0, 0.3]),
    ] {
        click_control(&mut app, UiAction::CyclePreviewHand);
        let scene = app.preview_scene();
        assert_eq!(scene.hand, hand as u32);
        assert_eq!(
            (scene.mesh_count, scene.trail_count, scene.grid_count),
            (1, 1, 15)
        );
        assert!((scene.fit_center_m[1] - y).abs() < 1e-6);
        assert!(scene.fit_half_size_m[1] < both.fit_half_size_m[1]);
        let root = app.preview_grid()[0];
        assert_eq!((root.end_m[1], root.start_m[1]), (min, max));
        click_control(&mut app, UiAction::ResetPreviewView);
        assert_eq!(app.preview_scene().hand, hand as u32);
    }
    click_control(&mut app, UiAction::CyclePreviewHand);
    assert_eq!(app.preview_scene().hand, HandSelection::Both as u32);
}

#[test]
fn vr_zoom_axis_uses_the_latest_main_sample_and_stays_in_range() {
    for host in [
        HostKind::Vr,
        HostKind::VrSolo,
        HostKind::Desktop,
        HostKind::Web,
    ] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.step(0.0).unwrap();
        let sample = |axis| Input::ZoomAxis {
            position: [0.5; 2],
            axis,
        };
        let send = |app: &mut App, pane, input, dt| {
            app.push_input(pane, input).unwrap();
            app.step(dt).unwrap()
        };
        if host == HostKind::Vr {
            for pane in [Pane::Left, Pane::Right] {
                send(&mut app, pane, sample(1.0), 1.0);
            }
        }
        for axis in [-0.2, 0.1, 0.2] {
            send(&mut app, Pane::Main, sample(axis), 1.0);
            assert_eq!(app.axial_drag.camera().zoom, 1.0);
        }
        app.push_input(Pane::Main, sample(1.0)).unwrap();
        send(&mut app, Pane::Main, Input::FocusLost, 1.0);
        assert_eq!(app.axial_drag.camera().zoom, 1.0);
        if !host.uses_world_preview() {
            send(&mut app, Pane::Main, sample(1.0), 1.0);
            assert_eq!(app.axial_drag.camera().zoom, 1.0);
            continue;
        }
        let fit = app.preview_scene();
        let middle = preview_point(&app, 0.5, 0.5);
        let upper = preview_point(&app, 0.5, 0.2);
        send(&mut app, Pane::Main, Input::Press(middle), 0.0);
        send(&mut app, Pane::Main, Input::Move(upper), 0.0);
        send(&mut app, Pane::Main, Input::Release(upper), 0.0);
        assert_eq!(app.axial_drag.camera().pitch, 0.0);
        assert_eq!(app.preview_scene(), fit);
        send(&mut app, Pane::Main, sample(1.0), 0.5);
        let zoom = app.axial_drag.camera().zoom;
        assert!((zoom - 2.0_f32.powf(0.6)).abs() < 1e-6);
        assert!(app.preview_scene().model_scale > fit.model_scale);
        assert_eq!(app.preview_scene().grid_count, fit.grid_count);
        app.step(1.0).unwrap();
        assert_eq!(app.axial_drag.camera().zoom, zoom);
        send(&mut app, Pane::Main, sample(-1.0), 0.25);
        assert!(app.axial_drag.camera().zoom < zoom);
        send(&mut app, Pane::Main, sample(1.0), 60.0);
        assert_eq!(app.axial_drag.camera().zoom, 4.0);
        assert_eq!(
            app.preview_scene().model_scale,
            fit.model_scale * fit.model_zoom_max
        );
        send(&mut app, Pane::Main, sample(-1.0), 60.0);
        assert_eq!(app.axial_drag.camera().zoom, 0.5);
        assert_eq!(
            app.preview_scene().model_scale,
            fit.model_scale * fit.model_zoom_min
        );
        click_control(&mut app, UiAction::ResetPreviewView);
        assert_eq!(app.preview_scene(), fit);
    }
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

pub(crate) fn assert_slanted_hit(layout: &ResolvedLayout, action: UiAction) {
    let region = layout
        .hits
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

#[test]
fn slanted_buttons_hit_the_visible_overhang_and_sliders_hold_capture() {
    let mut app = App::new().unwrap();
    assert_slanted_hit(&app.layout(Pane::Main), UiAction::FileMenu);

    click_control(&mut app, UiAction::Page(Page::Adjustments));
    let track = viewer_control(&app, UiAction::Edit(1));
    let view = app.views[Pane::Main as usize];
    app.push_input(
        Pane::Main,
        Input::Press(point(
            view,
            (track.left() + track.right()) * 0.5,
            track.center_y(),
        )),
    )
    .unwrap();
    app.push_input(Pane::Main, Input::Move(point(view, view.width, 0.0)))
        .unwrap();
    app.push_input(Pane::Main, Input::Release(point(view, view.width, 0.0)))
        .unwrap();
    app.step(0.0).unwrap();
    assert_eq!(
        app.assembly
            .work
            .as_ref()
            .unwrap()
            .definition
            .adjustments()
            .thickness,
        2.0
    );
}

#[test]
fn unselected_invalid_catalog_source_does_not_overwrite_global_status() {
    let mut app = App::new().unwrap();
    let valid = include_bytes!("../../core/tests/fixtures/blade-and-grip.scriptsaber");
    app.sync_catalog(br#"[{"id":"valid","name":"Valid"},{"id":"broken","name":"Broken"}]"#)
        .unwrap();
    app.register_catalog_source("valid", valid).unwrap();
    app.select_source("valid").unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    let (read, _) = action(&mut app, ActionKind::ReadSource);
    app.complete_io(read, IoResult::Success, valid).unwrap();
    assert!(app.status.is_empty());

    assert_eq!(
        app.register_catalog_source("broken", b"on frame {}"),
        Err(AppError::InvalidSource)
    );
    assert!(app.status.is_empty());

    app.select_source("broken").unwrap();
    assert_eq!(
        app.register_catalog_source("broken", b"on frame {}"),
        Err(AppError::InvalidSource)
    );
    assert!(!app.status.is_empty());
}

#[test]
fn ai_camera_fits_the_right_hand_target_and_handles_pole_views() {
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command: &str, source: &str| {
        let mut reply = serde_json::Value::Null;
        app.studio_command(command, source, |value| {
            reply = value;
            true
        });
        assert_eq!(reply["ok"], true, "{reply}");
        reply["result"].take()
    };
    run(
        &mut app,
        "ai write",
        include_str!("../../core/tests/fixtures/blade-and-grip.scriptsaber"),
    );
    run(&mut app, "ai capture focus all", "");
    let all = app.preview_scene();
    assert_eq!(all.mesh_count, 4);
    assert_ne!(all.grid_count, 0);
    assert!(all.eye_m[0] < 0.0);
    run(&mut app, "ai capture focus blade", "");
    let blade = app.preview_scene();
    assert_eq!(blade.mesh_count, 2);
    assert!((blade.fit_center_m[2] - 0.35).abs() < 1e-6);
    assert_eq!(blade.grid_count, 0);
    let grip = run(&mut app, "ai capture focus grip", "");
    assert_eq!(grip["focus"], "grip");
    let grip = app.preview_scene();
    assert!((grip.fit_center_m[2] + 0.075).abs() < 1e-6);
    assert!((grip.fit_center_m[1] + 0.12).abs() < 1e-6);
    assert!(camera_distance(grip) < camera_distance(blade));
    run(&mut app, "ai capture focus grip.body zoom 2", "");
    let zoomed = app.preview_scene();
    assert_eq!(zoomed.fit_center_m, grip.fit_center_m);
    assert_eq!(zoomed.fov_y_radians, grip.fov_y_radians);
    assert!((camera_distance(zoomed) * 2.0 - camera_distance(grip)).abs() < 1e-6);

    for (preset, sign) in [("top", 1.0_f32), ("bottom", -1.0)] {
        let result = run(&mut app, &format!("ai capture view {preset}"), "");
        assert_eq!(result["pitchDeg"], 89.0 * sign);
        let scene = app.preview_scene();
        assert!(scene.eye_m.into_iter().chain(scene.up).all(f32::is_finite));
        let back_x = scene.eye_m[0] - scene.target_m[0];
        let back_z = scene.eye_m[2] - scene.target_m[2];
        assert!(back_x < 0.0 && back_z * sign > -45.0 * back_x);
        assert!((scene.up[0] - sign * 89.0_f32.to_radians().sin()).abs() < 1e-6);
        assert_ne!(scene.grid_count, 0);
    }
    let side = run(&mut app, "ai capture view side", "");
    assert_eq!(side["angleDeg"], 90.0);
    assert_eq!(side["pitchDeg"], 0.0);
    let iso = run(&mut app, "ai capture view iso", "");
    assert_eq!(iso["angleDeg"], 35.0);
    assert_eq!(iso["pitchDeg"], 30.0);
    let explicit = run(&mut app, "ai capture angle 10 view iso pitch -25", "");
    assert_eq!(explicit["angleDeg"], 10.0);
    assert_eq!(explicit["pitchDeg"], -25.0);
    for invalid in [
        "zoom 0",
        "zoom inf",
        "pitch 91",
        "pitch NaN",
        "focus grip.missing",
    ] {
        app.studio_command(&format!("ai capture {invalid}"), "", |reply| {
            assert_eq!(reply["ok"], false, "{invalid}: {reply}");
            true
        });
    }
    run(&mut app, "ai capture", "");
    assert_eq!(app.preview_scene(), all);
}

#[test]
fn ai_focus_keeps_camera_distance_when_surrounding_geometry_changes_clip_planes() {
    let source = "blade { let body = box(20mm, 20mm, 1m).move(z = 500mm) }
        grip { let body = box(40mm, 40mm, 200mm).move(z = -100mm) } trail {}";
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command, source| {
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            true
        });
    };
    run(&mut app, "ai write", source);
    run(&mut app, "ai capture focus grip pitch -60 isolate", "");
    let isolated = app.preview_scene();
    run(&mut app, "ai capture focus grip pitch -60", "");
    let full = app.preview_scene();
    assert_eq!(full.mesh_count, 2);
    assert_eq!(full.eye_m, isolated.eye_m);
    assert_eq!(full.target_m, isolated.target_m);
    assert_eq!(full.fov_y_radians, isolated.fov_y_radians);
    assert!(full.far_m > isolated.far_m);
    assert!(full.near_m >= 0.001);
}

#[test]
fn ai_modes_fit_the_workspace_and_follow_host_visibility() {
    use crate::ui::views::AiAction;

    let mut app = App::new().unwrap();
    for (width, height) in WORKSPACE_SIZES {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
        for language in [Language::En, Language::Ja] {
            app.settings.language = language;
            app.set_host(HostKind::Desktop);
            click_control(&mut app, UiAction::Page(Page::Ai));
            click_control(&mut app, UiAction::Ai(AiAction::Chat));
            let chat = app.layout(Pane::Main);
            assert_resolved_ui(&app, &chat);
            assert_folder_tabs(&chat, &Page::ALL);
            assert!(chat.slot(SlotId::AiCommand).height() >= 3.0 * editor::TEXT_ROW);
            assert!(chat.slot(SlotId::AiResult).height() >= 3.0 * editor::TEXT_ROW);
            assert!(chat.slot(SlotId::AiCommand).bottom() < chat.slot(SlotId::AiResult).top());

            click_control(&mut app, UiAction::Ai(AiAction::Agent));
            let agent = app.layout(Pane::Main);
            assert_resolved_ui(&app, &agent);
            for slot in [SlotId::AiRequest, SlotId::AiPrompt, SlotId::AiActivity] {
                assert!(agent.slot(slot).height() >= editor::TEXT_ROW);
            }
            assert!(!agent.slot(SlotId::AiCommand).has_area());

            app.set_host(HostKind::Web);
            let web = app.layout(Pane::Main);
            assert_eq!(web.page, Page::Ai);
            assert!(web.slot(SlotId::AiCommand).has_area());
            for action in [AiAction::Chat, AiAction::Agent] {
                assert!(web.action_rect(UiAction::Ai(action)).is_none());
            }
            assert_resolved_ui(&app, &web);
        }
    }
    app.set_host(HostKind::Vr);
    assert_eq!(app.page, Page::Source);
    let vr = app.layout(Pane::Right);
    assert_eq!(
        vr.hits
            .iter()
            .filter(|hit| matches!(hit.action, UiAction::Page(_)))
            .count(),
        4
    );
    assert!(vr.action_rect(UiAction::Page(Page::Ai)).is_none());
    app.set_host(HostKind::VrSolo);
    app.set_page(Page::Ai);
    assert_eq!(app.page, Page::Sabers);
}

#[test]
fn ai_commands_reveal_studio_only_for_screen_changing_operations() {
    const SOURCE: &str = "blade { let body = box(10mm, 10mm, 1m) } grip {} trail {}";
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command, source| {
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{command}: {reply}");
            true
        });
        app.step(0.0).unwrap();
    };
    assert_eq!(app.page, Page::Sabers);
    for command in ["ai get", "ai diagnostics", "ai bounds", "ai complete 1 1"] {
        let before = app.viewer_json().unwrap();
        run(&mut app, command, "");
        assert_eq!(app.viewer_json().unwrap(), before, "{command}");
        assert_eq!(app.preview_scene().studio, 0);
    }

    for (page, command, source) in [
        (Page::Sabers, "ai write", SOURCE),
        (Page::Adjustments, "ai step 0", ""),
        (Page::Events, "ai rotate 30", ""),
        (Page::Sabers, "ai swing play 60 advance 0.25", ""),
        (Page::Adjustments, "ai event note-cut", ""),
        (Page::Events, "ai combo 5", ""),
        (Page::Sabers, "ai capture step 1 view iso", ""),
        (Page::Adjustments, "ai new Trial", ""),
        (Page::Events, "ai save Trial", ""),
    ] {
        app.set_page(page);
        run(&mut app, command, source);
        assert_eq!(app.page, Page::Ai, "{command}");
        assert_eq!(app.preview_scene().studio, 1, "{command}");
    }
    let pending = app.next_action().unwrap();
    assert_eq!(pending.kind, ActionKind::SaveSource);
    let id = pending.id;
    app.take_action();
    app.complete_io(id, IoResult::Success, &[]).unwrap();
    assert_eq!(app.page, Page::Ai);
    assert_eq!(app.settings.selected, "Trial.scriptsaber");

    app.set_page(Page::Source);
    run(&mut app, "ai write", SOURCE);
    assert_eq!(app.page, Page::Source);
    app.set_page(Page::Ai);
    run(&mut app, "ai step last", "");
    assert_eq!(app.page, Page::Ai);
}

#[test]
fn chat_input_accepts_ime_selection_navigation_and_clipboard_paste() {
    use crate::ui::views::AiAction;

    let mut app = App::new().unwrap();
    app.set_host(HostKind::Web);
    click_control(&mut app, UiAction::Page(Page::Ai));
    let input = viewer_control(&app, UiAction::Ai(AiAction::Command));
    assert!(click_on_pane(&mut app, Pane::Main, input).text_focused);
    for event in [
        Input::Preedit("にほん".into()),
        Input::Text("日本語\n".into()),
        Input::Text("gex".into()),
        Input::Key(Key::Left),
        Input::Key(Key::Delete),
        Input::Text("tt".into()),
        Input::Key(Key::Backspace),
        Input::Key(Key::Up),
        Input::Key(Key::Down),
        Input::Key(Key::SelectAll),
        Input::Key(Key::Copy),
    ] {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.step(0.0).unwrap();
    let copied = app.next_action().unwrap();
    assert_eq!(copied.kind, ActionKind::WriteClipboard);
    assert_eq!(copied.payload, "日本語\nget".as_bytes());
    let id = copied.id;
    app.take_action();
    app.complete_io(id, IoResult::Success, &[]).unwrap();

    app.push_input(Pane::Main, Input::Key(Key::Paste)).unwrap();
    app.step(0.0).unwrap();
    let read = app.next_action().unwrap();
    assert_eq!(read.kind, ActionKind::ReadClipboard);
    let id = read.id;
    app.take_action();
    app.complete_io(id, IoResult::Success, b"combo 17").unwrap();
    assert!(app.next_action().is_none());
    click_control(&mut app, UiAction::Ai(AiAction::Run));
    assert_eq!(
        complete_action(&mut app, ActionKind::WriteClipboard)["combo"],
        17
    );
    click_control(&mut app, UiAction::Ai(AiAction::Clear));
    click_control(&mut app, UiAction::Ai(AiAction::Run));
    assert!(complete_action(&mut app, ActionKind::WriteClipboard)["error"].is_string());
}
