use scriptsaber_abi::*;
use scriptsaber_model::{FrameEvent, FrameHand, FrameNotification};

use crate::{
    Output, Result,
    buffer::{self, copy_count},
    session,
};

fn content_kind(code: u32) -> Result<ContentKind> {
    ContentKind::try_from(code).map_err(|_| Status::InvalidArgument)
}

fn hand(code: u32) -> Result<FrameHand> {
    match code {
        HAND_LEFT => Ok(FrameHand::Left),
        HAND_RIGHT => Ok(FrameHand::Right),
        _ => Err(Status::InvalidArgument),
    }
}

unsafe fn id<'a>(bytes: *const u8, length: u32) -> Result<&'a str> {
    std::str::from_utf8(unsafe { buffer::bytes(bytes, length, MAX_ID_BYTES)? })
        .map_err(|_| Status::InvalidArgument)
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_register_catalog_source_v1(
    handle: u32,
    source_id: *const u8,
    id_length: u32,
    bytes: *const u8,
    length: u32,
) -> Status {
    session(handle, |app| {
        app.register_catalog_source(unsafe { id(source_id, id_length)? }, unsafe {
            buffer::bytes(bytes, length, MAX_SOURCE_BYTES as u32)?
        })?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_register_adjusted_source_v1(
    handle: u32,
    parent_content_id: *const u8,
    id_length: u32,
    source: *const u8,
    length: u32,
) -> Status {
    session(handle, |app| {
        let parent =
            std::str::from_utf8(unsafe { buffer::bytes(parent_content_id, id_length, 64)? })
                .map_err(|_| Status::InvalidArgument)?;
        let source = unsafe { buffer::bytes(source, length, MAX_SOURCE_BYTES as u32)? };
        app.register_adjusted_source(parent, source)?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_catalog_list_v1(
    handle: u32,
    bytes: *mut u8,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let count = unsafe { Output::new(count, 1)? };
        let output = unsafe { Output::new(bytes, capacity)? };
        output.copy_results(count, &app.catalog_json()?)
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_viewer_state_v1(
    handle: u32,
    bytes: *mut u8,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let count = unsafe { Output::new(count, 1)? };
        let output = unsafe { Output::new(bytes, capacity)? };
        output.copy_results(count, &app.viewer_json()?)
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_studio_command_v1(
    handle: u32,
    command: *const u8,
    command_length: u32,
    source: *const u8,
    source_length: u32,
    json: *mut u8,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let command = unsafe { id(command, command_length)? };
        let source = std::str::from_utf8(unsafe {
            buffer::bytes(source, source_length, MAX_SOURCE_BYTES as u32)?
        })
        .map_err(|_| Status::InvalidArgument)?;
        let count = unsafe { Output::new(count, 1)? };
        let output = unsafe { Output::new(json, capacity)? };
        let mut result = Ok(());
        app.studio_command(command, source, |reply| {
            result = output.copy_results(count, reply.to_string().as_bytes());
            result.is_ok()
        });
        result
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_saber_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    out: *mut SaberInfo,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        out.write(app.saber(content_kind(kind)?, hand(hand_code)?));
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_saber_mesh_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    index: u32,
    vertices: *mut MeshVertex,
    vertex_capacity: u32,
    indices: *mut u32,
    index_capacity: u32,
    out: *mut MeshInfo,
) -> Status {
    session(handle, |app| unsafe {
        crate::copy_mesh(
            app.saber_mesh(content_kind(kind)?, hand(hand_code)?, index),
            vertices,
            vertex_capacity,
            indices,
            index_capacity,
            out,
        )
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_saber_material_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    index: u32,
    out: *mut MaterialInfo,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        out.write(
            app.saber_mesh(content_kind(kind)?, hand(hand_code)?, index)
                .ok_or(Status::NotFound)?
                .material,
        );
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_saber_trail_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    index: u32,
    out: *mut TrailInfo,
) -> Status {
    session(handle, |app| {
        hand(hand_code)?;
        let out = unsafe { Output::new(out, 1)? };
        out.write(
            app.saber_trail(content_kind(kind)?, index)
                .ok_or(Status::NotFound)?,
        );
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_saber_name_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    target: u32,
    index: u32,
    bytes: *mut u8,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let hand = hand(hand_code)?;
        let name = match target {
            PAINT_MESH => app
                .saber_mesh(content_kind(kind)?, hand, index)
                .map(|mesh| mesh.name.as_str()),
            PAINT_TRAIL => app.saber_trail_name(content_kind(kind)?, index),
            _ => return Err(Status::InvalidArgument),
        }
        .ok_or(Status::NotFound)?;
        unsafe { copy_count(bytes, capacity, count, name.as_bytes()) }
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_trail_pose_count_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    index: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let count = unsafe { Output::new(count, 1)? };
        count.write(
            app.trail_pose_count(content_kind(kind)?, hand(hand_code)?, index)
                .ok_or(Status::NotFound)?,
        );
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_notify_game_v1(
    handle: u32,
    notification: *const GameNotification,
) -> Status {
    session(handle, |app| {
        let notification = unsafe { buffer::read(notification)? };
        if notification.reserved != 0
            || (notification.kind != EVENT_COMBO && notification.value != 0)
        {
            return Err(Status::InvalidArgument);
        }
        let event = match notification.kind {
            EVENT_COMBO if notification.hand == HAND_SONG => {
                FrameNotification::Combo(notification.value)
            }
            EVENT_FULL_COMBO if notification.hand == HAND_SONG => FrameNotification::FullCombo,
            kind @ EVENT_NOTE_CUT..=EVENT_BOMB_CUT => FrameNotification::Cut {
                hand: hand(notification.hand)?,
                kind: FrameEvent::from_code(kind).ok_or(Status::InvalidArgument)?,
            },
            _ => return Err(Status::InvalidArgument),
        };
        app.notify(notification.time_s, event)?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) extern "C" fn scriptsaber_reset_song_v1(handle: u32) -> Status {
    session(handle, |app| Ok(app.reset_song()?))
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_song_time_v1(handle: u32, time_s: *mut f64) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(time_s, 1)? };
        out.write(app.song_time());
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_song_context_v1(
    handle: u32,
    frame: *const FrameSample,
    context: *mut SongContext,
) -> Status {
    session(handle, |app| {
        let frame = unsafe { buffer::read(frame)? };
        let out = unsafe { Output::new(context, 1)? };
        if !frame.speed_mps.is_finite() || frame.speed_mps < 0.0 {
            return Err(Status::InvalidArgument);
        }
        let context = app
            .song_context(hand(frame.hand)?, frame.time_s, frame.speed_mps)
            .ok_or(Status::InvalidArgument)?;
        out.write(SongContext {
            speed_mps: context.speed_mps,
            latest: context.latest().ok_or(Status::InvalidState)? as u32,
            combo: context.combo,
            reserved: 0,
            events: context.events.map(|state| FrameEventState {
                elapsed: state.elapsed,
                count: state.count,
                reserved: 0,
            }),
        });
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_evaluate_frame_v1(
    handle: u32,
    kind: u32,
    frame: *const FrameSample,
    paints: *mut EvaluatedPaint,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let frame = unsafe { buffer::read(frame)? };
        let count = unsafe { Output::new(count, 1)? };
        let output = unsafe { Output::new(paints, capacity)? };
        let paints_data = app.evaluate(
            content_kind(kind)?,
            hand(frame.hand)?,
            frame.time_s,
            frame.speed_mps,
            output.capacity,
        )?;
        output.write_results(count, paints_data)
    })
}

#[unsafe(no_mangle)]
pub(super) extern "C" fn scriptsaber_reset_trails_v1(handle: u32, kind: u32) -> Status {
    session(handle, |app| {
        app.reset_trails(content_kind(kind)?);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_particle_geometry_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    frame: *const TrailFrame,
    camera: *const ParticleCamera,
    speed: f32,
    player_color: u32,
    vertices: *mut ParticleVertex,
    vertex_capacity: u32,
    indices: *mut u32,
    index_capacity: u32,
    counts: *mut ParticleCounts,
) -> Status {
    session(handle, |app| {
        let frame = if frame.is_null() {
            None
        } else {
            Some(unsafe { *buffer::read(frame)? })
        };
        let camera = unsafe { *buffer::read(camera)? };
        let out = unsafe { Output::new(counts, 1)? };
        let v = unsafe { Output::new(vertices, vertex_capacity)? };
        let i = unsafe { Output::new(indices, index_capacity)? };
        let commit = !vertices.is_null() && !indices.is_null();
        let [r, g, b, _] = player_color.to_le_bytes();
        let mut verts = [ParticleVertex::default(); 4 * scriptsaber_model::MAX_PARTICLES];
        let mut ids = [0; 6 * scriptsaber_model::MAX_PARTICLES];
        let nv = verts.len().min(v.capacity);
        let ni = ids.len().min(i.capacity);
        let counts = app.particle_geometry(
            content_kind(kind)?,
            hand(hand_code)?,
            frame,
            camera,
            speed,
            [r, g, b],
            &mut verts[..nv],
            &mut ids[..ni],
            commit,
        )?;
        out.write(counts);
        let n = (counts.additive + counts.alpha) as usize;
        if nv < 4 * n || ni < 6 * n {
            return Err(Status::BufferTooSmall);
        }
        v.copy(&verts[..4 * n]);
        i.copy(&ids[..6 * n]);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_trail_geometry_v1(
    handle: u32,
    kind: u32,
    hand_code: u32,
    index: u32,
    frame: *const TrailFrame,
    projection: *const TrailProjection,
    sections: *mut TrailSection,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let frame = unsafe { *buffer::read(frame)? };
        let projection = if projection.is_null() {
            TrailProjection::default()
        } else {
            unsafe { *buffer::read(projection)? }
        };
        let count = unsafe { Output::new(count, 1)? };
        let output = unsafe { Output::new(sections, capacity)? };
        let commit = !sections.is_null();
        match app.trail_geometry(
            content_kind(kind)?,
            (hand(hand_code)?, index),
            frame,
            projection,
            output.capacity,
            commit,
        )? {
            Ok(data) => {
                count.write(data.len() as u32);
                output.copy(data);
                Ok(())
            }
            Err(required) => {
                count.write(required as u32);
                Err(Status::BufferTooSmall)
            }
        }
    })
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn scriptsaber_trail_colors_v1(
    handle: u32,
    kind: u32,
    index: u32,
    frame: *const FrameSample,
    player_color: u32,
    ages: *const f32,
    age_count: u32,
    colors: *mut TrailColorSample,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| {
        let frame = if frame.is_null() {
            None
        } else {
            let frame = unsafe { buffer::read(frame)? };
            Some((hand(frame.hand)?, frame.time_s, frame.speed_mps))
        };
        let ages = unsafe { buffer::read_slice(ages, age_count, MAX_TRAIL_AGES)? };
        let [r, g, b, _] = player_color.to_le_bytes();
        let count = unsafe { Output::new(count, 1)? };
        let output = unsafe { Output::new(colors, capacity)? };
        let colors_data = app.trail_colors(
            content_kind(kind)?,
            index,
            frame,
            [r, g, b],
            ages,
            output.capacity,
        )?;
        output.write_results(count, colors_data)
    })
}

#[cfg(test)]
mod tests {
    use std::ptr;

    use super::*;
    use crate::{scriptsaber_create_v1, scriptsaber_destroy_v1};

    #[test]
    fn trail_probe_and_short_copy_do_not_append_poses() {
        let mut handle = 0;
        unsafe {
            assert_eq!(scriptsaber_create_v1(1, &mut handle), Status::Ok);
        }
        assert_eq!(
            session(handle, |app| {
                app.sync_catalog(br#"[{"id":"p","name":"Plane"}]"#)?;
                app.select_source("p")?;
                app.register_catalog_source("p", b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let ribbon = plane(bottom = 0mm, top = 500mm) }")?;
                Ok(())
            }),
            Status::Ok
        );
        let mut count = 0;
        let mut buffer = [TrailSection::default(); 32];
        let frame = |time, x| TrailFrame {
            time,
            bottom: [x, 0.0, 0.0],
            rotation: [0., 0., 0., 1.],
        };
        let geometry = |frame: TrailFrame, samples, capacity, count| unsafe {
            scriptsaber_trail_geometry_v1(
                handle,
                0,
                1,
                0,
                &frame,
                ptr::null(),
                samples,
                capacity,
                count,
            )
        };
        assert_eq!(
            geometry(frame(0.0, 0.0), buffer.as_mut_ptr(), 0, &mut count),
            Status::Ok
        );
        assert_eq!(
            geometry(frame(0.04, 0.04), ptr::null_mut(), 0, &mut count),
            Status::BufferTooSmall
        );
        assert_eq!(count, 2);
        assert_eq!(
            geometry(frame(0.06, 0.06), buffer.as_mut_ptr(), 1, &mut count),
            Status::BufferTooSmall
        );
        assert_eq!(buffer[0], TrailSection::default());
        assert_eq!(
            geometry(frame(0.08, 0.08), buffer.as_mut_ptr(), 32, &mut count),
            Status::Ok
        );
        assert_eq!(count, 2);
        assert_eq!(
            (buffer[0].time, buffer[1].time, buffer[1].joins_previous),
            (0.0, 0.08, 1)
        );
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
    #[test]
    fn content_kind_and_hand_select_independent_trail_histories() {
        let mut handle = 0;
        assert_eq!(unsafe { scriptsaber_create_v1(1, &mut handle) }, Status::Ok);
        assert_eq!(
            session(handle, |app| {
                app.sync_catalog(br#"[{"id":"p","name":"Plane"}]"#)?;
                app.select_source("p")?;
                app.register_catalog_source(
                    "p",
                    b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let ribbon = plane(bottom = 0mm, top = 500mm) }",
                )?;
                app.step(0.0)?;
                Ok(())
            }),
            Status::Ok
        );
        let append = |kind, hand, time: f32| {
            let frame = TrailFrame {
                time,
                bottom: [time, 0.0, 0.0],
                rotation: [0., 0., 0., 1.],
            };
            let mut sections = [TrailSection::default(); 32];
            let mut count = 0;
            unsafe {
                scriptsaber_trail_geometry_v1(
                    handle,
                    kind,
                    hand,
                    0,
                    &frame,
                    ptr::null(),
                    sections.as_mut_ptr(),
                    32,
                    &mut count,
                )
            }
        };
        let poses = |kind, hand| {
            let mut count = 0;
            assert_eq!(
                unsafe { scriptsaber_trail_pose_count_v1(handle, kind, hand, 0, &mut count) },
                Status::Ok
            );
            count
        };
        assert_eq!(append(2, 1, 0.0), Status::InvalidArgument);
        assert_eq!(append(0, 1, 0.0), Status::Ok);
        assert_eq!(append(1, 1, 0.0), Status::Ok);
        assert_eq!(append(1, 1, 0.05), Status::Ok);
        assert_eq!(append(1, 0, 0.05), Status::Ok);
        assert_eq!(
            [poses(0, 0), poses(0, 1), poses(1, 0), poses(1, 1)],
            [0, 1, 1, 2]
        );
        assert_eq!(scriptsaber_reset_trails_v1(handle, 0), Status::Ok);
        assert_eq!([poses(0, 1), poses(1, 1)], [0, 2]);
        assert_eq!(append(0, 1, 0.15), Status::Ok);
        assert_eq!(scriptsaber_reset_trails_v1(handle, 1), Status::Ok);
        assert_eq!([poses(0, 1), poses(1, 0), poses(1, 1)], [1, 0, 0]);
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}
