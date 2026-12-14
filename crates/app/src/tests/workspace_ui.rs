use super::super::*;
use super::support::{
    WORKSPACE_SIZES, assert_folder_tabs, assert_resolved_ui, assert_slanted_hit,
    assert_widget_rows, click, click_control, has_glyph, point, tip_bounds, viewer, viewer_control,
};
use scriptsaber_abi::{ATLAS_SIZE, UI_SDF};
use scriptsaber_model::FrameHand;
use scriptsaber_ui::theme::THEME;

#[test]
fn catalog_keys_traverse_all_rows_and_only_clear_catalog_hover() {
    let mut desktop = App::new().unwrap();
    desktop
        .set_viewport(
            Pane::Main,
            Viewport {
                width: 1280.0,
                height: 720.0,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
    for mut app in [desktop, super::support::vr_app()] {
        app.step(0.0).unwrap();
        let pane = app.catalog_pane();
        let last = app.catalog.entries.len() - 1;
        let key = |app: &mut App, key| {
            app.push_input(pane, Input::Key(key)).unwrap();
            app.step(0.016).unwrap();
        };
        let hover = Pane::ALL.map(|p| {
            app.has_pane(p)
                .then(|| app.layout(p).hits().first().unwrap().action)
        });
        let mut expected = hover;
        expected[pane as usize] = None;
        for (direction, end) in [(Key::Down, last), (Key::Up, 0)] {
            for distance in 0..=last + 1 {
                for (pointer, target) in app.pointers.iter_mut().zip(hover) {
                    pointer.hover = target;
                }
                key(&mut app, direction);
                let row = match direction {
                    Key::Down => distance.min(last),
                    _ => last.saturating_sub(distance + 1),
                };
                assert_eq!(app.catalog_focus, Some(row));
                assert_eq!(app.pointers.map(|pointer| pointer.hover), expected);
            }
            key(&mut app, Key::Enter);
            assert_eq!(app.settings.selected, app.catalog.entries[end].id);
        }
    }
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
                let clip = Rect(batch.clip_rect);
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
        include_bytes!("../../../lang/tests/fixtures/parameter-lab.scriptsaber"),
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
        include_bytes!("../../../lang/tests/fixtures/parameter-lab.scriptsaber"),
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
