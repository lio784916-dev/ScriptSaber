use scriptsaber_abi::Pane;
use scriptsaber_authoring::{NEW_SOURCE_TEMPLATE, Result, Swing};
use scriptsaber_preview::{PreviewCamera, uses_world_preview};
use scriptsaber_views::Page;
use serde_json::{Value, json};

use scriptsaber_studio::ai::{
    CaptureOutput, Controls,
    protocol::{self, Activity, Command, Origin, ai_filename},
};

use crate::App;

impl App {
    pub(crate) fn run_ai(
        &mut self,
        input: &str,
        origin: Origin<'_>,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<Option<CaptureOutput>> {
        let mut output = None;
        let agent = matches!(origin, Origin::Agent(_));
        let command = protocol::parse(input, origin)?;
        if uses_world_preview(self.host) {
            return Err("AI commands require the desktop or web workspace".into());
        }
        use scriptsaber_model::FrameNotification;
        let trial = match command {
            Command::Event(kind, hand) => Some(hand.map_or(FrameNotification::FullCombo, |hand| {
                FrameNotification::Cut { kind, hand }
            })),
            Command::Combo(n) => Some(FrameNotification::Combo(n)),
            _ => None,
        };
        let name = command.name();
        let capture = matches!(command, Command::Capture(_));
        let remember = match command {
            Command::Swing {
                playing: true,
                bpm: Some(bpm),
                ..
            } if bpm != self.settings.swing_bpm => {
                self.actions
                    .reserve(if agent { 1 } else { 2 })
                    .map_err(|_| "Too many pending requests")?;
                Some(bpm)
            }
            _ => None,
        };
        let changes_preview = command.changes_preview();
        if changes_preview
            && self
                .studio
                .as_ref()
                .is_some_and(|studio| studio.is_saving() || studio.is_editing())
        {
            return Err(
                "Finish the active source edit or save before running an AI command".into(),
            );
        }
        let page = if changes_preview && !self.page.uses_studio() {
            Page::Ai
        } else {
            self.page
        };
        let layout = self.layout_for_page(Pane::Main, page);
        let mut controls = Controls {
            angle: self.axial_drag.angle() as f32,
            camera: self.axial_drag.camera(),
            hand: self.preview_hand,
            vr: uses_world_preview(self.host),
            swing: self.swing,
            default_bpm: self.settings.swing_bpm,
        };
        let mut detail = String::new();
        let publish = |reply: Value| {
            if agent {
                detail = Activity::detail(capture, &reply);
            }
            publish(reply)
        };

        if let Command::New(requested) = command {
            let file = requested.map_or_else(
                || Ok(self.studio_copy_name("saber.scriptsaber")),
                ai_filename,
            )?;
            let studio = super::unsaved_studio(file, NEW_SOURCE_TEMPLATE.into())?;
            let mut reply = json!({"file": studio.filename(), "created": true});
            if self
                .studio
                .as_ref()
                .is_some_and(|previous| previous.origin().is_empty())
            {
                reply["replacedUnsavedNew"] = json!(true);
            }
            publish(reply)?;
            self.archive_source_workspace();
            self.attach_studio(studio);
            controls.angle = 0.0;
            controls.camera = PreviewCamera::default();
            controls.swing = Swing::Stopped;
        } else {
            let mut new_studio = if self.studio.is_none() {
                Some(self.current_studio()?)
            } else {
                None
            };
            if let Command::Save(requested) = command {
                let studio = self.studio.as_ref().or(new_studio.as_ref()).unwrap();
                let requested = requested.map(ai_filename).transpose()?;
                let (id, work) = self.source_for_save_as(
                    studio,
                    requested
                        .as_deref()
                        .unwrap_or_else(|| self.source_save_name(studio)),
                )?;
                // Chat queues a clipboard reply along with the save.
                self.actions
                    .reserve(if agent { 1 } else { 2 })
                    .map_err(|_| "Too many pending requests")?;
                if agent {
                    // Desktop drains the host actions before returning the command result.
                    publish(json!({"file": id, "saved": true}))?;
                }
                if let Some(studio) = new_studio {
                    self.attach_studio(studio);
                }
                self.studio.as_mut().unwrap().rename_for_save(id.clone());
                let action = self.queue_source_save(id, work)?;
                if !agent {
                    self.actions.chat_save = Some(action);
                }
            } else {
                let studio = self.studio.as_mut().or(new_studio.as_mut()).unwrap();
                (controls, output) =
                    studio.run_ai(command, &layout, &self.atlas, controls, publish)?;
                if changes_preview && let Some(studio) = new_studio {
                    self.attach_studio(studio);
                }
            }
        }
        self.set_page(page);
        if controls.angle != self.axial_drag.angle() as f32 {
            self.axial_drag.set_angle(controls.angle);
        }
        self.set_preview_hand(controls.hand);
        if capture || controls.camera != self.axial_drag.camera() {
            self.axial_drag.set_camera(controls.camera);
        }
        self.swing = controls.swing;
        if let Some(bpm) = remember {
            self.remember_swing_bpm(bpm);
        }
        if changes_preview && self.active_source().is_some() {
            self.step_source_preview();
            if let Some(event) = trial {
                self.publish_preview_content(true);
                let time = self.active_source().unwrap().preview_time_s();
                self.assembly.studio_notification(time, event)?;
            }
        }
        if agent {
            self.ai.record_agent_activity(name, &detail);
        }
        self.ui_dirty = true;
        Ok(output)
    }
}
