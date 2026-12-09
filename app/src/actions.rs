use std::collections::{HashMap, VecDeque};

use crate::AppError;

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    ChooseFolder = 1,
    ReadSource = 2,
    SaveState = 3,
    ReadClipboard = 4,
    WriteClipboard = 5,
    SaveSource = 6,
    SaveAdjusted = 7,
    CapturePreview = 8,
}

pub struct Action {
    pub id: u32,
    pub kind: ActionKind,
    pub payload: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoResult {
    Success,
    Canceled,
    Failed,
}

#[derive(Default)]
pub(crate) struct Actions {
    pending: VecDeque<Action>,
    in_flight: HashMap<u32, ActionKind>,
    sequence: u32,
}

impl Actions {
    pub fn reserve(&self, count: u32) -> Result<(), AppError> {
        if self.pending.len() + self.in_flight.len() + count as usize > 128
            || self.sequence.checked_add(count).is_none()
        {
            return Err(AppError::InvalidState);
        }
        Ok(())
    }

    pub fn request(&mut self, kind: ActionKind, payload: Vec<u8>) -> Result<u32, AppError> {
        self.reserve(1)?;
        let id = self.sequence + 1;
        self.sequence = id;
        self.pending.push_back(Action { id, kind, payload });
        Ok(id)
    }

    pub fn front(&self) -> Option<&Action> {
        self.pending.front()
    }

    pub fn take(&mut self) {
        if let Some(action) = self.pending.pop_front() {
            self.in_flight.insert(action.id, action.kind);
        }
    }

    pub fn complete(&mut self, id: u32) -> Result<ActionKind, AppError> {
        self.in_flight.remove(&id).ok_or(AppError::NotFound)
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }
}
