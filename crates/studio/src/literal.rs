use super::*;
use scriptsaber_analysis::{EditableLiteral, LiteralValue};
use scriptsaber_authoring::{Edit, EditState};
use scriptsaber_ui::{
    Modifiers,
    popover::{Action, Kind, Popover},
};

pub(super) struct Editing {
    pub ui: Popover,
    key: Edit,
    accepted: String,
    start: usize,
}

impl Studio {
    pub(super) fn cancel_literal(&mut self) {
        if let Some(edit) = self.literal.take() {
            let _ = self.session.cancel_edit(edit.key);
            self.refresh_preview = true;
        }
    }

    fn literal_action(&mut self, action: Action, layout: &Layout, atlas: &Atlas) -> Result<()> {
        match action {
            Action::None => {}
            Action::Cancel => self.cancel_literal(),
            Action::Commit => {
                let edit = self.literal.take().unwrap();
                self.refresh_preview = true;
                self.session.commit_edit(edit.key)?;
                self.source_changed(layout, atlas);
            }
            Action::Preview(text) => {
                let edit = self.literal.as_mut().unwrap();
                edit.ui.valid = false;
                match self.session.preview_range(&mut edit.key, text.clone()) {
                    Ok(EditState::Invalid) => {
                        self.session
                            .preview_range(&mut edit.key, edit.accepted.clone())?;
                    }
                    Ok(_) => {
                        edit.accepted = text;
                        edit.ui.valid = true;
                    }
                    Err(error) => {
                        if self.session.edit_state(edit.key).is_err() {
                            self.cancel_literal();
                        }
                        return Err(error);
                    }
                }
                self.refresh_preview = true;
            }
        }
        Ok(())
    }

    fn literal_hit(&self, code: Rect, point: [f32; 2], atlas: &Atlas) -> Option<usize> {
        let y = point[1] - code.top() + self.source.scroll;
        let row = self.source.display.rows.get((y / TEXT_ROW) as usize)?;
        let x = point[0] - source::text_left(code);
        if x < 0. {
            return None;
        }
        let mut right = 0.;
        self.session.editor_source()[row.start..row.end]
            .char_indices()
            .find_map(|(i, c)| {
                right += atlas.advance(c) * scriptsaber_ui::editor::FONT_SIZE;
                (x < right).then_some(row.start + i)
            })
    }

    fn open_literal(&mut self, lit: EditableLiteral, anchor: [f32; 2], direct: bool) -> Result<()> {
        let kind = match lit.value {
            LiteralValue::Number { unit, integer, .. } => Kind::Number { unit, integer },
            LiteralValue::Bool(_) => Kind::Bool,
            LiteralValue::Color(rgb) => Kind::Color(rgb),
            LiteralValue::Enum { candidates, .. } => Kind::Choices(candidates),
        };
        let accepted = self.session.current()[lit.range.clone()].to_owned();
        let start = lit.range.start;
        self.source.select(&mut self.session, start, false);
        let key = self
            .session
            .begin_range(self.session.revision(), lit.range)?;
        self.pending_clipboard = None;
        self.change_focus(Some(StudioAction::Source));
        self.source.anchor = None;
        self.diagnostic_tip.reset();
        self.diagnostic_focus = None;
        self.literal = Some(Editing {
            ui: Popover::new(kind, &accepted, anchor, direct),
            key,
            accepted,
            start,
        });
        Ok(())
    }

    pub(super) fn literal_input(
        &mut self,
        input: &Input,
        mods: Modifiers,
        layout: &Layout,
        atlas: &Atlas,
        editor: Pane,
    ) -> Result<bool> {
        if self.drag.is_some() {
            return Ok(!matches!(
                input,
                Input::FocusLost | Input::Move(_) | Input::Release(_) | Input::Key(Key::Escape)
            ));
        }
        if layout.pane != editor {
            return Ok(self.literal.is_some());
        }
        let code = layout.slot(SlotId::CodeEditor);
        let point = |p: [f32; 2]| {
            [
                p[0] * layout.viewport.width(),
                p[1] * layout.viewport.height(),
            ]
        };
        if let Some(edit) = &mut self.literal {
            let action = match input {
                Input::Key(k) => edit.ui.key(*k),
                Input::Text(s) => edit.ui.text(s),
                Input::FocusLost if edit.ui.captured() => Action::Cancel,
                Input::Move(p) | Input::Release(p) if edit.ui.captured() => {
                    let action = edit.ui.motion(code, point(*p), mods.shift);
                    self.literal_action(action, layout, atlas)?;
                    if matches!(input, Input::Release(_)) {
                        self.literal.as_mut().unwrap().ui.release()
                    } else {
                        Action::None
                    }
                }
                Input::Press(p) => {
                    let pos = point(*p);
                    if let Some(action) = edit.ui.press(code, pos, atlas) {
                        action
                    } else if code.contains(pos) {
                        self.start_at(code, Some(pos), atlas, layout)?;
                        return Ok(true);
                    } else {
                        Action::None
                    }
                }
                _ => Action::None,
            };
            self.literal_action(action, layout, atlas)?;
            return Ok(true);
        }
        match input {
            Input::Press(p)
                if (mods.ctrl || self.value_mode)
                    && code.contains(point(*p))
                    && self.source.composing.is_empty() =>
            {
                self.start_at(code, Some(point(*p)), atlas, layout)?;
                Ok(true)
            }
            Input::Key(Key::EditValue)
                if self.focus == Some(StudioAction::Source) && self.source.composing.is_empty() =>
            {
                self.start_at(code, None, atlas, layout)?;
                Ok(true)
            }
            Input::Text(_)
            | Input::Preedit(_)
            | Input::Key(
                Key::Backspace
                | Key::Delete
                | Key::Paste
                | Key::Cut
                | Key::Enter
                | Key::Tab
                | Key::Complete,
            ) if self.value_mode && self.focus == Some(StudioAction::Source) => Ok(true),
            _ => Ok(false),
        }
    }

    fn start_at(
        &mut self,
        code: Rect,
        point: Option<[f32; 2]>,
        atlas: &Atlas,
        layout: &Layout,
    ) -> Result<()> {
        self.source.layout(&self.session, code, atlas);
        let (offset, anchor) = if let Some(point) = point {
            let Some(offset) = self.literal_hit(code, point, atlas) else {
                return Ok(());
            };
            (offset, point)
        } else {
            self.source.reveal(&self.session, code, atlas);
            let offset = self.session.cursor_byte();
            let index = self.source.caret_row(&self.session);
            let row = &self.source.display.rows[index];
            let x = source::text_left(code)
                + Editor::measure(
                    &self.session.current()[row.start..offset.clamp(row.start, row.end)],
                    atlas,
                );
            (
                offset,
                [
                    x,
                    code.top() + (index as f32 + 0.5) * TEXT_ROW - self.source.scroll,
                ],
            )
        };
        let literals = &self.source.literals;
        let index = literals.partition_point(|lit| lit.range.end <= offset);
        let Some(lit) = literals
            .get(index)
            .filter(|lit| lit.range.contains(&offset))
            .cloned()
        else {
            return Ok(());
        };
        if let Some(edit) = &self.literal {
            if !edit.ui.valid || lit.range.start == edit.start {
                return Ok(());
            }
            self.literal_action(Action::Commit, layout, atlas)?;
        }
        let direct = self.value_mode && point.is_some();
        let value = lit.value;
        self.open_literal(lit, anchor, direct)?;
        if direct && let LiteralValue::Bool(value) = value {
            self.literal_action(Action::Preview((!value).to_string()), layout, atlas)?;
        }
        Ok(())
    }
}
