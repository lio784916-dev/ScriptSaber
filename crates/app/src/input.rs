use crate::widgets::Widget;
use crate::{App, AppError, Input, Pointer};
use scriptsaber_abi::{ActionKind, HostKind, MAX_SOURCE_BYTES, Pane};
use scriptsaber_authoring::Swing;
use scriptsaber_preview::{AxialDrag, PointerPhase, uses_world_preview};
use scriptsaber_studio as studio;
use scriptsaber_ui::Key;
use scriptsaber_views::{Language, Layout, Page, SlotId, TempoChange, UiAction};

impl App {
    pub fn push_input(&mut self, pane: Pane, input: Input) -> Result<(), AppError> {
        self.push_modified_input(pane, input, Default::default())
    }
    pub fn push_modified_input(
        &mut self,
        pane: Pane,
        input: Input,
        modifiers: scriptsaber_ui::Modifiers,
    ) -> Result<(), AppError> {
        let valid = match &input {
            Input::Move(point) | Input::Press(point) | Input::Release(point) => valid_point(point),
            Input::Scroll { position, delta_y } => valid_point(position) && delta_y.is_finite(),
            Input::RotationAxis { position, axis } | Input::ZoomAxis { position, axis } => {
                valid_point(position) && axis.is_finite()
            }
            Input::Text(text) | Input::Preedit(text) => text.len() <= MAX_SOURCE_BYTES,
            Input::Key(_) | Input::Select(_) | Input::FocusLost => true,
        };
        if !valid || !self.has_pane(pane) {
            return Err(AppError::InvalidArgument);
        }
        if self.inputs.len() >= 1024 {
            return Err(AppError::InvalidState);
        }
        self.inputs.push_back((pane, input, modifiers));
        Ok(())
    }

    pub(crate) fn process_inputs(&mut self, dt: f32) {
        let mut rotation_axis = None;
        let mut zoom_axis = None;
        while let Some((pane, input, modifiers)) = self.inputs.pop_front() {
            if let Input::RotationAxis { position, axis } = input {
                if pane == Pane::Main {
                    rotation_axis = Some((position, axis));
                }
                continue;
            }
            if let Input::ZoomAxis { position, axis } = input {
                if pane == Pane::Main && !self.file_menu_open {
                    zoom_axis = Some((position, axis));
                }
                continue;
            }
            if pane == Pane::Main && matches!(input, Input::FocusLost) {
                rotation_axis = None;
                zoom_axis = None;
            }
            let layout = self.layout(pane);
            if self.file_menu_open && self.handle_file_menu(&input, &layout, pane) {
                continue;
            }
            self.handle_input(&input, &layout, pane);
            if self.page == Page::Ai && layout.page == Page::Ai && !self.file_menu_open {
                self.ai_input(&input, &layout);
            }
            if layout.page.uses_studio()
                && self.page == layout.page
                && !self.file_menu_open
                && self.studio.is_some()
                && ((layout.page == Page::Source && pane == self.catalog_pane())
                    || (pane == Pane::Main
                        && matches!(
                            input,
                            Input::Move(_) | Input::Press(_) | Input::Release(_) | Input::FocusLost
                        )))
            {
                self.studio_input(input, modifiers, &layout);
            }
            self.ensure_source_workspace();
        }
        if (rotation_axis.is_some() || zoom_axis.is_some()) && !self.file_menu_open {
            let visible = self.preview_clip(&self.layout(Pane::Main)).has_area();
            let active =
                |point: [f32; 2]| visible && point.iter().all(|value| (0.0..1.0).contains(value));
            if let Some((position, axis)) = rotation_axis
                && active(position)
            {
                self.scene_dirty |= self.axial_drag.axis(axis, dt);
            }
            if let Some((position, axis)) = zoom_axis
                && uses_world_preview(self.host)
                && active(position)
                && self.axial_drag.zoom_axis(axis, dt)
            {
                self.preview_view_changed();
            }
        }
    }

    pub(crate) fn clear_pointer(&mut self) {
        self.file_menu_open = false;
        self.axial_drag.cancel();
        self.pointers = [Pointer::default(); 3];
        self.catalog_focus = None;
        self.row_tip.reset();
        if let Some(studio) = &mut self.studio {
            studio.cancel_pointer();
        }
    }

    pub(crate) fn clear_pane_pointer(&mut self, pane: Pane) {
        self.pointers[pane as usize] = Pointer::default();
        if pane == Pane::Main {
            self.axial_drag.cancel();
        }
        if pane == self.catalog_pane() {
            self.catalog_focus = None;
            self.row_tip.reset();
        }
    }

    fn handle_input(&mut self, input: &Input, layout: &Layout, pane: Pane) {
        let index = pane as usize;
        let view = self.views[index];
        let list = layout.list(SlotId::RowsList);
        let has_rows = layout.slot(SlotId::RowsList).has_area();
        let count = list.count;
        let page = layout.page as usize;
        let scroll = list.scroll;
        if has_rows {
            self.scroll[page] = scroll;
        }
        match *input {
            Input::Move(point) | Input::Press(point) | Input::Release(point) => {
                let [u, v] = point;
                let point = [u * view.width, v * view.height];
                if pane == Pane::Main {
                    let clip = self.preview_clip(layout);
                    let phase = match input {
                        Input::Press(_) => PointerPhase::Press,
                        Input::Release(_) => PointerPhase::Release,
                        _ => PointerPhase::Move,
                    };
                    if self
                        .axial_drag
                        .pointer(phase, clip, point, !uses_world_preview(self.host))
                    {
                        self.preview_view_changed();
                    }
                }
                if matches!(input, Input::Move(_))
                    && self.pointers[index].captured.is_none()
                    && has_rows
                    && self.row_tip.keeps_hover(point)
                {
                    return;
                }
                let control = layout
                    .hit(point)
                    .filter(|action| !matches!(action, UiAction::Studio(_)));
                if self.pointers[index].hover != control {
                    self.pointers[index].hover = control;
                    if has_rows {
                        self.row_tip.reset();
                    }
                    self.pane_ui_dirty |= pane.flag();
                }
                let dragging = if matches!(input, Input::Press(_)) {
                    control
                } else {
                    self.pointers[index].captured
                };
                if let Some(UiAction::Edit(index)) = dragging
                    && let Some(widget) = self.widgets().get(index)
                    && let Widget::Slider {
                        adjustment, range, ..
                    } = widget.widget
                    && let Some(amount) = layout.amount(UiAction::Edit(index), point[0])
                {
                    if let Some(value) = adjustment.wide_slider_value(f64::from(amount), range) {
                        self.apply_widget_adjustment(&widget.widget, Some(value));
                    } else {
                        self.adjust_widget(&widget.widget, Some(amount));
                    }
                }
                match *input {
                    Input::Press(_) => {
                        self.pointers[index].captured = control;
                        if has_rows
                            && self.page == Page::Sabers
                            && !matches!(control, Some(UiAction::Page(_)))
                        {
                            self.catalog_focus = match control {
                                Some(UiAction::Catalog(index)) => Some(index),
                                _ => None,
                            };
                        }
                        if has_rows {
                            self.row_tip.reset();
                        }
                        self.pane_ui_dirty |= pane.flag();
                    }
                    Input::Release(_) => {
                        if let Some(control) = self.pointers[index]
                            .captured
                            .take()
                            .filter(|control| Some(*control) == self.pointers[index].hover)
                        {
                            self.activate(control);
                        }
                        self.pane_ui_dirty |= pane.flag();
                    }
                    _ => {}
                }
            }
            Input::Scroll {
                position: [u, v],
                delta_y,
            } => {
                let point = [u * view.width, v * view.height];
                if has_rows && self.row_tip.scroll(point, delta_y) {
                    self.pane_ui_dirty |= pane.flag();
                    return;
                }
                if list.rect.contains(point) {
                    self.scroll[page] = list.clamp(scroll + delta_y);
                } else if pane == Pane::Main
                    && self.preview_clip(layout).contains(point)
                    && self
                        .active_source()
                        .is_none_or(|studio| !studio.blocks_preview_scroll(layout, point))
                {
                    let vr = uses_world_preview(self.host);
                    let aiming = if vr {
                        None
                    } else {
                        // Earlier inputs in this step may have changed the active fit.
                        if self.active_source().is_some() {
                            self.step_source_preview();
                        } else if self.scene_dirty {
                            self.refresh_viewer_preview();
                        }
                        self.active_source()
                            .map_or(&self.preview, studio::Studio::placed_preview)
                            .orbit_fit()
                            .map(|fit| (fit, point))
                    };
                    if self.axial_drag.wheel(delta_y, aiming, vr) {
                        self.preview_view_changed();
                    }
                }
                self.pointers[index].hover = self
                    .layout(pane)
                    .hit(point)
                    .filter(|action| !matches!(action, UiAction::Studio(_)));
                if has_rows {
                    self.row_tip.reset();
                }
                self.pane_ui_dirty |= pane.flag();
            }
            Input::FocusLost => {
                self.clear_pane_pointer(pane);
                self.pane_ui_dirty |= pane.flag();
            }
            Input::Key(key) if self.page == Page::Sabers && list.rect.height() > 0.0 => {
                match (key, self.catalog_focus) {
                    (Key::Tab, None) | (Key::Up | Key::Down, _) if count > 0 => {
                        let row = match (key, self.catalog_focus) {
                            (Key::Up, Some(row)) => row.saturating_sub(1),
                            (Key::Down, Some(row)) => (row + 1).min(count - 1),
                            _ => 0,
                        };
                        self.catalog_focus = Some(row);
                        self.scroll[page] = list.reveal(row, scroll);
                        self.pointers[index].hover = None;
                    }
                    (Key::Enter, Some(index)) => self.activate(UiAction::Catalog(index)),
                    (Key::Escape, Some(_)) => {
                        self.catalog_focus = None;
                        self.pointers[index].hover = None;
                    }
                    _ => return,
                }
                if has_rows {
                    self.row_tip.reset();
                }
                self.pane_ui_dirty |= pane.flag();
            }
            _ => {}
        }
    }

    pub(crate) fn set_file_menu(&mut self, open: bool) {
        self.file_menu_open = open;
        self.pointers[Pane::Main as usize] = Pointer::default();
        self.axial_drag.cancel();
        self.row_tip.reset();
        self.scene_dirty = true;
        self.ui_dirty = true;
    }

    fn handle_file_menu(&mut self, input: &Input, layout: &Layout, pane: Pane) -> bool {
        let index = pane as usize;
        match *input {
            Input::Move([x, y]) | Input::Press([x, y]) | Input::Release([x, y]) => {
                let point = [x * layout.viewport.width(), y * layout.viewport.height()];
                let control = layout.hit_overlay(point).or_else(|| {
                    layout
                        .hit(point)
                        .filter(|action| *action == UiAction::FileMenu)
                });
                let pointer = &mut self.pointers[index];
                pointer.hover = control;
                match input {
                    Input::Press(_) if control.is_none() => self.set_file_menu(false),
                    Input::Press(_) => pointer.captured = control,
                    Input::Release(_) => {
                        if let Some(control) = pointer
                            .captured
                            .take()
                            .filter(|&captured| Some(captured) == control)
                        {
                            if control != UiAction::MenuBackground {
                                self.set_file_menu(false);
                            }
                            if !matches!(control, UiAction::FileMenu | UiAction::MenuBackground) {
                                self.activate(control);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Input::Key(Key::Escape) => self.set_file_menu(false),
            Input::FocusLost => {
                self.set_file_menu(false);
                return false;
            }
            _ => {}
        }
        self.ui_dirty = true;
        true
    }

    fn activate(&mut self, control: UiAction) {
        match control {
            UiAction::Language => {
                let mut settings = self.settings.clone();
                settings.language = match settings.language {
                    Language::En => Language::Ja,
                    Language::Ja => Language::En,
                };
                match self.commit_settings(settings, self.parent.clone(), true) {
                    Ok(()) => self.set_status(""),
                    Err(error) => self.report_change_error(error),
                }
            }
            UiAction::Enabled => {
                if let Err(error) = self.set_enabled(!self.settings.enabled) {
                    self.report_change_error(error);
                }
            }
            UiAction::PreviewHandheld(value) => {
                if self.host == HostKind::Vr && self.preview_handheld != value {
                    self.preview_handheld = value;
                    self.pane_ui_dirty |= Pane::Main.flag();
                }
            }
            UiAction::OpenFolder => {
                self.request(ActionKind::ChooseFolder, Vec::new());
            }
            UiAction::Reset => {
                let mut settings = self.settings.clone();
                settings.events.fill(true);
                match self
                    .commit_adjustment(settings, None)
                    .and_then(|()| self.assembly.reset_trials())
                {
                    Ok(()) => {
                        self.axial_drag = AxialDrag::default();
                        self.message("Adjustments reset", "調整を初期値に戻しました");
                    }
                    Err(error) => self.report_change_error(error),
                }
            }
            UiAction::ResetPreviewView => self.reset_preview_view(),
            UiAction::TogglePreviewChecker => {
                self.preview_checker = !self.preview_checker;
                self.scene_dirty = true;
                self.ui_dirty = true;
            }
            UiAction::CyclePreviewHand => self.set_preview_hand(self.preview_hand.next()),
            UiAction::FileMenu => self.set_file_menu(true),
            UiAction::ExportSession => self.export_session(),
            UiAction::ImportSession => {
                self.pending_session_import = self.request(ActionKind::ReadClipboard, Vec::new());
            }
            UiAction::Ai(action) => self.activate_ai(action),
            UiAction::NewSource => {
                if let Err(error) = self.new_source() {
                    self.set_status(&error.to_string());
                }
            }
            UiAction::SwingPlayback | UiAction::Tempo(_) => {
                let mut swing = self.swing;
                match control {
                    UiAction::Tempo(change) => swing.change_tempo(match change {
                        TempoChange::Slower => scriptsaber_authoring::TempoChange::Slower,
                        TempoChange::Faster => scriptsaber_authoring::TempoChange::Faster,
                    }),
                    _ if swing == Swing::Stopped => swing = Swing::upright(self.settings.swing_bpm),
                    _ => swing = Swing::Stopped,
                }
                if let Some(bpm) = swing.bpm() {
                    self.remember_swing_bpm(bpm);
                }
                self.swing = swing;
                self.scene_dirty = true;
            }
            UiAction::Trial(index) => match self.assembly.fire_trial(index) {
                Ok(()) => self.scene_dirty = true,
                Err(_) => self.report_trial_error(),
            },
            UiAction::TrialCombo(delta) => {
                let combo = if delta == 0 {
                    0
                } else {
                    self.assembly.trial_combo().saturating_add_signed(delta)
                };
                match self.assembly.set_trial_combo(combo) {
                    Ok(()) => {
                        self.scene_dirty = true;
                        self.pane_ui_dirty |= self.catalog_pane().flag();
                    }
                    Err(_) => self.report_trial_error(),
                }
            }
            UiAction::Page(page) => self.set_page(page),
            UiAction::Catalog(row) => {
                let id = self.catalog.entries[row].id.clone();
                let _ = self.select_source(&id);
            }
            UiAction::Edit(row) => {
                if let Some(row) = self.widgets().get(row) {
                    self.adjust_widget(&row.widget, None);
                }
            }
            UiAction::ResetRow(row) => {
                if let Some(row) = self.widgets().get(row)
                    && let Widget::Slider {
                        value,
                        default: Some(default),
                        ..
                    } = row.widget
                    && value != default
                {
                    self.apply_widget_adjustment(&row.widget, Some(default));
                }
            }
            UiAction::Studio(_) | UiAction::MenuBackground => {}
        }
    }
}

fn valid_point(point: &[f32; 2]) -> bool {
    point.iter().all(|v| (-16.0..=17.0).contains(v))
}
