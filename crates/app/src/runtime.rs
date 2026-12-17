use scriptsaber_authoring::{
    catalog::Work,
    content::{ContentPaint, FrameBindings, HANDS, SaberTrail, TrailPlayback},
};
use std::sync::Arc;

use scriptsaber_frame::{FrameHistory, FrameProgramExt, SongEventHistory};
use scriptsaber_model::{
    FrameEvaluationError, FrameEvent, FrameHand, FrameNotification, FramePart, FrameProgram,
    FrameTarget, FrameUpdate, MAX_FRAME_STEPS, MAX_PARTICLE_EMITTERS, ParticleEmitterDefinition,
};

use crate::AppError;
use scriptsaber_preview::{SaberContent, build};

pub(crate) const PARTS: [FramePart; 4] = [
    FramePart::Blade,
    FramePart::Grip,
    FramePart::Trail,
    FramePart::Particles,
];

struct SelectedProgram {
    program: Arc<FrameProgram>,
    history: FrameHistory<'static>,
    preview_history: FrameHistory<'static>,
}

struct StudioParticles {
    emitters: Arc<[ParticleEmitterDefinition]>,
    history: Option<FrameHistory<'static>>,
}

#[derive(Default)]
pub(crate) struct Assembly {
    pub work: Option<Arc<Work>>,
    enabled: bool,
    pub content: Arc<SaberContent>,
    pub blade_length: f64,
    pub trails: TrailPlayback,
    studio_particles: Option<StudioParticles>,
    particles: [[Box<scriptsaber_preview::Particles>; 2]; 2],
    programs: [Option<SelectedProgram>; 4],
    active_sample: Option<(FrameHand, f64, f32)>,
    active_paints: Vec<ContentPaint>,
    pending_paints: Vec<ContentPaint>,
    song: SongEventHistory,
    trial_time: Option<f64>,
    trial_combo: u32,
    mask: u32,
}

impl Assembly {
    pub(crate) fn event_kinds(&self) -> u32 {
        self.programs
            .iter()
            .zip(PARTS)
            .filter_map(|(selected, part)| {
                selected
                    .as_ref()
                    .map(|selected| selected.program.event_kinds(part))
            })
            .fold(0, |combined, kinds| combined | kinds)
    }

    pub fn rebuild(
        &mut self,
        work: Option<Arc<Work>>,
        enabled: bool,
        mask: u32,
        same_parent: bool,
    ) -> Result<(), (AppError, String)> {
        let same_work = self.work.as_ref().map(|work| &work.content_id)
            == work.as_ref().map(|work| &work.content_id);
        if same_parent && same_work && self.mask == mask {
            if !enabled || !self.enabled {
                self.reset_particles(false);
            }
            self.work = work;
            self.enabled = enabled;
            return Ok(());
        }
        let mut programs = [None, None, None, None];
        let program = work
            .as_ref()
            .and_then(|work| work.definition.frame_program());
        let keep_trials = same_parent
            && self.programs.iter().all(|selected| {
                selected.as_ref().map(|selected| selected.program.as_ref()) == program
            });
        if let Some(program) = program {
            let program = self
                .programs
                .iter()
                .flatten()
                .find(|old| old.program.as_ref() == program)
                .map_or_else(|| Arc::new(program.clone()), |old| old.program.clone());
            for (slot, part) in PARTS.into_iter().enumerate() {
                let previous = self.programs[slot]
                    .as_ref()
                    .filter(|old| same_parent && old.program == program);
                let mut history = match previous {
                    Some(old) => Ok(old.history.clone()),
                    None => program.clone().shared_history_for(part, self.song, mask),
                }
                .map_err(frame_error)?;
                if self.mask != mask && previous.is_some() {
                    history.set_event_mask(mask).map_err(frame_error)?;
                }
                let preview_history = match previous.filter(|_| keep_trials) {
                    Some(old) => old.preview_history.clone(),
                    None => program
                        .clone()
                        .shared_history_for(
                            part,
                            SongEventHistory::default(),
                            SongEventHistory::ALL_EVENTS,
                        )
                        .map_err(frame_error)?,
                };
                programs[slot] = Some(SelectedProgram {
                    program: program.clone(),
                    history,
                    preview_history,
                });
            }
        }
        if !same_work {
            let definition = work.as_ref().map(|work| &work.definition);
            let meshes = HANDS.map(|hand| {
                definition
                    .into_iter()
                    .flat_map(|d| d.meshes())
                    .map(|mesh| build(mesh, hand))
                    .collect()
            });
            let trails = definition
                .into_iter()
                .flat_map(|d| {
                    d.trails()
                        .iter()
                        .map(|trail| SaberTrail::new(trail, d.adjustments()))
                })
                .collect();
            let frame = programs
                .iter()
                .flatten()
                .next()
                .map(|selected| FrameBindings {
                    program: selected.program.clone(),
                    meshes: Vec::new(),
                    trails: Vec::new(),
                });
            let content = SaberContent {
                meshes,
                trails,
                frame,
            };
            self.blade_length = content
                .meshes(FrameHand::Right)
                .iter()
                .filter(|mesh| mesh.info.part == scriptsaber_model::MeshKind::Blade as u32)
                .flat_map(|mesh| &mesh.vertices)
                .map(|vertex| f64::from(vertex.position[2]))
                .fold(0.0, f64::max);
            self.trails.replace(
                &content.trails,
                same_parent.then_some(self.content.trails.as_slice()),
            );
            self.content = Arc::new(content);
        }
        self.active_sample = None;
        self.active_paints.clear();
        self.pending_paints.clear();
        if let Some(program) = program {
            self.active_paints.reserve(program.update_count());
            self.pending_paints.reserve(program.update_count());
        }
        self.work = work;
        self.enabled = enabled;
        if !keep_trials {
            self.trial_time = None;
            self.trial_combo = 0;
        }
        self.programs = programs;
        self.mask = mask;
        self.reset_particles(false);
        self.reset_particles(true);
        Ok(())
    }

    pub fn info(&self, hand: FrameHand) -> crate::SaberInfo {
        self.content.info(hand, self.enabled, self.mask)
    }

    pub fn trial_time(&self) -> f64 {
        self.trial_time.unwrap_or_default()
    }

    pub fn fire_trial(&mut self, index: usize) -> Result<(), AppError> {
        let kind = FrameEvent::KINDS[index];
        let notification = if kind == FrameEvent::FullCombo {
            FrameNotification::FullCombo
        } else {
            FrameNotification::Cut {
                hand: FrameHand::Right,
                kind,
            }
        };
        self.notify_trial(notification)
    }

    pub fn trial_combo(&self) -> u32 {
        self.trial_combo
    }

    pub fn set_trial_combo(&mut self, combo: u32) -> Result<(), AppError> {
        self.notify_trial(FrameNotification::Combo(combo))?;
        self.trial_combo = combo;
        Ok(())
    }

    fn notify_trial(&mut self, notification: FrameNotification) -> Result<(), AppError> {
        let time = self.trial_time.unwrap_or_default();
        self.update_trial_histories(|history| history.notify(time, notification))?;
        if self.programs.iter().any(Option::is_some) {
            self.trial_time = Some(time);
        }
        Ok(())
    }

    fn update_trial_histories(
        &mut self,
        mut update: impl FnMut(&mut FrameHistory<'static>) -> Result<(), FrameEvaluationError>,
    ) -> Result<(), AppError> {
        let mut histories = self
            .programs
            .each_ref()
            .map(|program| program.as_ref().map(|p| p.preview_history.clone()));
        for history in histories.iter_mut().flatten() {
            update(history).map_err(|_| AppError::InvalidSource)?;
        }
        for (program, history) in self.programs.iter_mut().zip(histories) {
            if let (Some(program), Some(history)) = (program, history) {
                program.preview_history = history;
            }
        }
        Ok(())
    }

    pub fn reset_trials(&mut self) -> Result<(), AppError> {
        if self.trial_time.is_some() {
            self.update_trial_histories(FrameHistory::reset)?;
        }
        self.trial_time = None;
        self.trial_combo = 0;
        self.reset_particles(true);
        Ok(())
    }

    pub fn advance_trials(&mut self, dt: f64) -> bool {
        if self
            .work
            .as_ref()
            .is_some_and(|w| !w.definition.particles().is_empty())
        {
            self.trial_time.get_or_insert(0.);
        }
        if let Some(time) = &mut self.trial_time {
            *time += dt;
            true
        } else {
            false
        }
    }

    pub fn notify(&mut self, time: f64, notification: FrameNotification) -> Result<(), AppError> {
        let mut song = self.song;
        if !song.notify(time, notification, self.mask) {
            return Err(AppError::InvalidArgument);
        }
        let mut histories = self
            .programs
            .each_ref()
            .map(|program| program.as_ref().map(|p| p.history.clone()));
        for history in histories.iter_mut().flatten() {
            history
                .notify(time, notification)
                .map_err(|_| AppError::InvalidSource)?;
        }
        for (program, history) in self.programs.iter_mut().zip(histories) {
            if let (Some(program), Some(history)) = (program, history) {
                program.history = history;
            }
        }
        self.active_sample = None;
        self.song = song;
        Ok(())
    }

    pub fn reset_song(&mut self) -> Result<(), AppError> {
        let mut histories = self
            .programs
            .each_ref()
            .map(|program| program.as_ref().map(|p| p.history.clone()));
        for history in histories.iter_mut().flatten() {
            history.reset().map_err(|_| AppError::InvalidSource)?;
        }
        self.reset_trials()?;
        for (program, history) in self.programs.iter_mut().zip(histories) {
            if let (Some(program), Some(history)) = (program, history) {
                program.history = history;
            }
        }
        self.active_sample = None;
        self.song = SongEventHistory::default();
        self.trails.reset();
        self.reset_particles(false);
        Ok(())
    }

    pub fn publish_particles(
        &mut self,
        emitters: Option<Arc<[ParticleEmitterDefinition]>>,
        program: Option<&Arc<FrameProgram>>,
        events: impl Iterator<Item = (f64, FrameNotification)>,
    ) {
        self.studio_particles = emitters.map(|emitters| {
            let history = program.and_then(|program| {
                let mut history = program
                    .clone()
                    .shared_history_for(
                        FramePart::Particles,
                        SongEventHistory::default(),
                        SongEventHistory::ALL_EVENTS,
                    )
                    .ok()?;
                for (time, event) in events {
                    history.notify(time, event).ok()?;
                }
                Some(history)
            });
            StudioParticles { emitters, history }
        });
        self.reset_particles(true);
    }
    pub fn studio_notification(
        &mut self,
        time: f64,
        event: FrameNotification,
    ) -> Result<(), FrameEvaluationError> {
        if let Some(history) = self
            .studio_particles
            .as_mut()
            .and_then(|p| p.history.as_mut())
        {
            history.notify(time, event)?;
        }
        Ok(())
    }
    pub fn has_studio_particles(&self) -> bool {
        self.studio_particles.is_some()
    }

    pub(crate) fn reset_particles(&mut self, preview: bool) {
        let history = self.programs[FramePart::Particles as usize]
            .as_ref()
            .map(|p| {
                if preview {
                    &p.preview_history
                } else {
                    &p.history
                }
            });
        for hand in HANDS {
            let state = &mut self.particles[usize::from(preview)][hand as usize];
            state.reset();
            let source = if preview && let Some(particles) = &self.studio_particles {
                particles
                    .history
                    .as_ref()
                    .map(|h| (particles.emitters.as_ref(), h))
            } else {
                self.work
                    .as_ref()
                    .map(|work| work.definition.particles())
                    .zip(history)
            };
            if let Some((emitters, history)) = source {
                state.baseline(burst_counts(emitters, history, hand));
            }
        }
    }

    pub fn song_time(&self) -> f64 {
        self.song.time()
    }

    pub fn song_context(
        &self,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Option<scriptsaber_model::FrameContext> {
        self.song.context_masked(time, hand, speed, self.mask)
    }

    pub fn active_paints(
        &mut self,
        hand: FrameHand,
        time: f64,
        speed: f32,
        cache_capacity: Option<usize>,
    ) -> Result<&[ContentPaint], AppError> {
        let sample = (hand, time, speed);
        if self.active_sample == Some(sample) {
            return Ok(&self.active_paints);
        }

        let mut paints = std::mem::take(&mut self.pending_paints);
        paints.clear();
        let result = self.write_paints(hand, time, speed, false, &mut paints);
        self.pending_paints = paints;
        result?;

        // A short output buffer may need the new sample's size while the
        // mesh and trails still reuse a previously committed sample.
        if cache_capacity.is_some_and(|capacity| self.pending_paints.len() <= capacity) {
            std::mem::swap(&mut self.active_paints, &mut self.pending_paints);
            self.active_sample = Some(sample);
            Ok(&self.active_paints)
        } else {
            Ok(&self.pending_paints)
        }
    }

    pub fn preview_paints(
        &self,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Result<Vec<ContentPaint>, AppError> {
        let mut paints = Vec::new();
        self.write_paints(hand, time, speed, true, &mut paints)?;
        Ok(paints)
    }

    fn write_paints(
        &self,
        hand: FrameHand,
        time: f64,
        speed: f32,
        preview: bool,
        paints: &mut Vec<ContentPaint>,
    ) -> Result<(), AppError> {
        if !time.is_finite()
            || (!preview && time < self.song.time())
            || !speed.is_finite()
            || speed < 0.0
        {
            return Err(AppError::InvalidArgument);
        }
        let mut updates = [FrameUpdate::default(); MAX_FRAME_STEPS];
        for program in self.programs[..FramePart::Particles as usize]
            .iter()
            .flatten()
        {
            let history = if preview {
                &program.preview_history
            } else {
                &program.history
            };
            let count = history
                .evaluate(time, hand, speed, &mut updates)
                .map_err(|_| AppError::InvalidSource)?;
            for update in &updates[..count] {
                match update.target {
                    FrameTarget::Mesh(index) => {
                        paints.push((scriptsaber_abi::PAINT_MESH, index as u32, update.paint))
                    }
                    FrameTarget::Trail(index)
                        if !self.content.trails[index].definition.has_color_override =>
                    {
                        paints.push((scriptsaber_abi::PAINT_TRAIL, index as u32, update.paint));
                    }
                    FrameTarget::Trail(_) | FrameTarget::Particle(_) => {}
                }
            }
        }
        Ok(())
    }
}

use scriptsaber_abi::{ContentKind, ParticleCamera, ParticleCounts, ParticleVertex, TrailFrame};

fn burst_counts(
    emitters: &[ParticleEmitterDefinition],
    history: &FrameHistory<'_>,
    hand: FrameHand,
) -> [u64; MAX_PARTICLE_EMITTERS] {
    let mut counts = [0; MAX_PARTICLE_EMITTERS];
    for (count, e) in counts.iter_mut().zip(emitters) {
        *count = e
            .bursts
            .iter()
            .map(|b| u64::from(b.count) * u64::from(history.burst_firings(hand, b.on).unwrap_or(0)))
            .sum();
    }
    counts
}

impl crate::App {
    #[allow(clippy::too_many_arguments)]
    pub fn particle_geometry(
        &mut self,
        kind: ContentKind,
        hand: FrameHand,
        pose: Option<TrailFrame>,
        camera: ParticleCamera,
        speed: f32,
        player: [u8; 3],
        vertices: &mut [ParticleVertex],
        indices: &mut [u32],
        commit: bool,
    ) -> Result<ParticleCounts, AppError> {
        let (pose, speed, player, sample_time) = match pose {
            Some(frame) => {
                let last = self.assembly.song_time();
                let time = if kind == ContentKind::Active && frame.time == last as f32 {
                    last.max(f64::from(frame.time))
                } else {
                    f64::from(frame.time)
                };
                (frame, speed, player, time)
            }
            None if kind == ContentKind::Preview => {
                let studio = self.active_source();
                let placed = studio.map_or(&self.preview, |s| s.placed_preview());
                let Some((mut frame, speed)) = placed.particle_poses[hand as usize] else {
                    return Ok(ParticleCounts::default());
                };
                let time =
                    studio.map_or_else(|| self.assembly.trial_time(), |s| s.preview_time_s());
                frame.time = time as f32;
                (
                    frame,
                    speed,
                    self.preview_player_colors[hand as usize],
                    time,
                )
            }
            None => return Err(AppError::InvalidArgument),
        };
        if !speed.is_finite() || speed < 0. || !pose.time.is_finite() {
            return Err(AppError::InvalidArgument);
        }
        let preview = kind == ContentKind::Preview;
        let assembly = &mut self.assembly;
        let mut updates = [FrameUpdate::default(); MAX_FRAME_STEPS];
        let mut bursts = [0; MAX_PARTICLE_EMITTERS];
        let mut count = 0;
        let studio = preview && self.preview_is_studio;
        let emitters = if studio {
            assembly
                .studio_particles
                .as_ref()
                .map_or(&[][..], |p| p.emitters.as_ref())
        } else if !preview && !assembly.enabled {
            &[][..]
        } else {
            assembly
                .work
                .as_ref()
                .map_or(&[][..], |w| w.definition.particles())
        };
        if emitters.is_empty() {
            return Ok(ParticleCounts::default());
        }
        let history = if studio {
            assembly
                .studio_particles
                .as_ref()
                .and_then(|p| p.history.as_ref())
        } else {
            assembly.programs[FramePart::Particles as usize]
                .as_ref()
                .map(|p| {
                    if preview {
                        &p.preview_history
                    } else {
                        &p.history
                    }
                })
        };
        if let Some(history) = history {
            count = history
                .evaluate(sample_time, hand, speed, &mut updates)
                .map_err(|_| AppError::InvalidArgument)?;
            bursts = burst_counts(emitters, history, hand);
        }
        assembly.particles[usize::from(preview)][hand as usize]
            .render(
                scriptsaber_preview::ParticleSample {
                    emitters,
                    hand,
                    pose,
                    camera,
                    player,
                    updates: &updates[..count],
                    bursts,
                },
                vertices,
                indices,
                commit,
            )
            .ok_or(AppError::InvalidArgument)
    }
}

fn frame_error(error: scriptsaber_model::FrameEvaluationError) -> (AppError, String) {
    (AppError::InvalidSource, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, widgets::Widget};
    use scriptsaber_abi::Pane;
    use scriptsaber_model::FramePaint;
    use scriptsaber_views::{Page, UiAction};

    #[test]
    fn insufficient_frame_and_trail_outputs_preserve_the_active_sample() {
        use crate::ContentKind::Active;

        let mut app = App::new().unwrap();
        let hand = FrameHand::Left;
        assert_eq!(app.evaluate(Active, hand, 0.0, 0.0, 0).unwrap().len(), 0);
        assert_eq!(app.assembly.active_sample, Some((hand, 0.0, 0.0)));

        app.select_source("builtin/pulse-reactor").unwrap();
        let request = (hand, 2.0, 3.0);
        let ages = [0.0, 0.5, 1.0];
        for previous in [None, Some((hand, 1.0, 3.0))] {
            if let Some((hand, time, speed)) = previous {
                assert_eq!(app.evaluate(Active, hand, time, speed, 3).unwrap().len(), 3);
            }
            let previous_paints = app.assembly.active_paints.clone();
            for capacity in [0, 2] {
                assert_eq!(
                    app.evaluate(Active, hand, 2.0, 3.0, capacity)
                        .unwrap()
                        .len(),
                    3
                );
                assert_eq!(app.assembly.active_sample, previous);
                assert_eq!(app.assembly.active_paints, previous_paints);
                assert_eq!(
                    app.trail_colors(Active, 0, Some(request), [0; 3], &ages, capacity)
                        .unwrap()
                        .len(),
                    3
                );
                assert_eq!(app.assembly.active_sample, previous);
                assert_eq!(app.assembly.active_paints, previous_paints);
            }
        }
        assert_eq!(app.evaluate(Active, hand, 2.0, 3.0, 3).unwrap().len(), 3);
        assert_eq!(app.assembly.active_sample, Some(request));

        app.assembly.pending_paints.clear();
        assert_eq!(
            app.trail_colors(Active, 0, Some(request), [0; 3], &ages, 3)
                .unwrap()
                .len(),
            3
        );
        assert!(app.assembly.pending_paints.is_empty());
    }

    #[test]
    fn event_rows_and_paints_target_parts_of_the_loaded_work() {
        let mut app = App::new().unwrap();
        let work = Work::read(
            b"blade {
                event hit = when events.noteCut.count > 0
                let body = box(1mm, 1mm, 1mm)
            }
            grip {
                event hit = when events.bombCut.count > 0
                let handle = box(1mm, 1mm, 1mm).onFrame {
                    self.color(if events.combo == 100 { #FF0000 } else { #000000 })
                }
            }
            trail {
                event hit = when events.wrongHand.count > 0
                let ribbon = plane(bottom = 0mm, top = 1mm)
            }",
        )
        .unwrap();
        app.assembly.rebuild(Some(work), true, 31, false).unwrap();
        app.page = Page::Events;
        let combo = UiAction::TrialCombo(100);
        let indices: Vec<_> = app
            .widgets()
            .into_iter()
            .map(|row| {
                let Widget::Event(index) = row.widget else {
                    panic!("expected event row")
                };
                index
            })
            .collect();
        assert_eq!(indices, [0, 2, 3]);
        let meshes = app.assembly.content.meshes(FrameHand::Right);
        assert_eq!(meshes[1].name, "handle");
        assert_eq!(meshes[1].info.part, scriptsaber_abi::MESH_GRIP);
        assert!(app.layout(Pane::Main).action_rect(combo).is_some());
        app.assembly.set_trial_combo(100).unwrap();
        assert_eq!(
            app.assembly
                .preview_paints(FrameHand::Right, 0.0, 0.0)
                .unwrap(),
            [(
                scriptsaber_abi::PAINT_MESH,
                1,
                FramePaint::Solid([255, 0, 0])
            )],
        );
    }
}
