//! 共通アプリへの C ABI 窓口。入力、非同期 I/O、描画と Studio・演奏の操作を中継する。
//! ハンドルごとの操作を直列化し、捕捉したパニックでは該当セッションを破棄する。
//! 出力は呼出し側所有。容量不足時は必要量だけを返し、配列の一部だけを書き込まない。
//! 型と関数の正本は scriptsaber-abi、呼出し順とメモリの条件は docs/spec/abi.md。

mod buffer;
mod viewer;

use std::{
    alloc::{Layout, alloc_zeroed, dealloc},
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
    sync::{Mutex, OnceLock},
};

use buffer::Output;
use scriptsaber_abi::*;
use scriptsaber_app::{App, Input};
use scriptsaber_ui::{Direction, Key, Viewport};

type Result<T = ()> = std::result::Result<T, Status>;

#[derive(Default)]
struct Registry {
    last_handle: u32,
    apps: HashMap<u32, App>,
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Registry::default()))
}

fn run(f: impl FnOnce() -> Result) -> Status {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => Status::Ok,
        Ok(Err(error)) => error,
        Err(_) => Status::InternalError,
    }
}

fn session(handle: u32, f: impl FnOnce(&mut App) -> Result) -> Status {
    run(|| {
        let mut registry = registry().lock().map_err(|_| Status::InternalError)?;
        let app = registry.apps.get_mut(&handle).ok_or(Status::InvalidState)?;
        let call = catch_unwind(AssertUnwindSafe(|| f(app)));
        match call {
            Ok(result) => result,
            Err(_) => {
                registry.apps.remove(&handle);
                Err(Status::InternalError)
            }
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn scriptsaber_alloc_v1(bytes: u32) -> *mut u8 {
    if bytes == 0 {
        return ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(bytes as usize, ALLOC_ALIGN) else {
        return ptr::null_mut();
    };
    unsafe { alloc_zeroed(layout) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_free_v1(buffer: *mut u8, bytes: u32) -> Status {
    if buffer.is_null() && bytes == 0 {
        return Status::Ok;
    }
    if buffer.is_null() || bytes == 0 || !buffer.addr().is_multiple_of(ALLOC_ALIGN) {
        return Status::InvalidArgument;
    }
    let Ok(layout) = Layout::from_size_align(bytes as usize, ALLOC_ALIGN) else {
        return Status::InvalidArgument;
    };
    unsafe { dealloc(buffer, layout) };
    Status::Ok
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_create_v1(host: u32, out_handle: *mut u32) -> Status {
    run(|| {
        let host = HostKind::try_from(host).map_err(|_| Status::InvalidArgument)?;
        let out = unsafe { Output::new(out_handle, 1)? };
        let mut app = App::new()?;
        app.set_host(host);
        let mut registry = registry().lock().map_err(|_| Status::InternalError)?;
        let handle = registry
            .last_handle
            .checked_add(1)
            .ok_or(Status::InvalidState)?;
        registry.last_handle = handle;
        registry.apps.insert(handle, app);
        out.write(handle);
        Ok(())
    })
}

#[unsafe(no_mangle)]
extern "C" fn scriptsaber_destroy_v1(handle: u32) -> Status {
    run(|| {
        let mut registry = registry().lock().map_err(|_| Status::InternalError)?;
        registry.apps.remove(&handle).ok_or(Status::InvalidState)?;
        Ok(())
    })
}

fn pane(code: u32) -> Result<Pane> {
    Pane::try_from(code).map_err(|_| Status::InvalidArgument)
}

#[unsafe(no_mangle)]
extern "C" fn scriptsaber_set_viewport_v1(
    handle: u32,
    pane_code: u32,
    width: f32,
    height: f32,
    dpi_scale: f32,
) -> Status {
    session(handle, |app| {
        app.set_viewport(
            pane(pane_code)?,
            Viewport {
                width,
                height,
                dpi_scale,
            },
        )?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_sync_catalog_v1(
    handle: u32,
    json: *const u8,
    length: u32,
) -> Status {
    session(handle, |app| {
        app.sync_catalog(unsafe { buffer::bytes(json, length, MAX_IO_BYTES)? })?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_sync_adjusted_v1(
    handle: u32,
    json: *const u8,
    length: u32,
) -> Status {
    session(handle, |app| {
        app.sync_adjusted(unsafe { buffer::bytes(json, length, MAX_IO_BYTES)? })?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_load_state_v1(
    handle: u32,
    json: *const u8,
    length: u32,
) -> Status {
    session(handle, |app| {
        app.load_state(unsafe { buffer::bytes(json, length, MAX_IO_BYTES)? })?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_select_source_v1(
    handle: u32,
    id: *const u8,
    length: u32,
) -> Status {
    session(handle, |app| {
        let id = unsafe { buffer::bytes(id, length, MAX_ID_BYTES)? };
        app.select_source(std::str::from_utf8(id).map_err(|_| Status::InvalidArgument)?)?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_save_source_v1(
    handle: u32,
    id: *const u8,
    id_length: u32,
    source: *const u8,
    source_length: u32,
    out_action_id: *mut u32,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out_action_id, 1)? };
        let id = unsafe { buffer::bytes(id, id_length, MAX_ID_BYTES)? };
        let id = std::str::from_utf8(id).map_err(|_| Status::InvalidArgument)?;
        let source = unsafe { buffer::bytes(source, source_length, MAX_IO_BYTES)? };
        out.write(app.save_source(id, source)?);
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_complete_io_v1(
    handle: u32,
    action_id: u32,
    result: u32,
    data: *const u8,
    length: u32,
) -> Status {
    session(handle, |app| {
        let result = IoResult::try_from(result).map_err(|_| Status::InvalidArgument)?;
        app.complete_io(action_id, result, unsafe {
            buffer::bytes(data, length, MAX_IO_BYTES)?
        })?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_poll_action_v1(
    handle: u32,
    bytes: *mut u8,
    capacity: u32,
    out: *mut ActionInfo,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        let bytes = unsafe { Output::new(bytes, capacity)? };
        let action = app.next_action().ok_or(Status::NotFound)?;
        out.write(ActionInfo {
            id: action.id,
            kind: action.kind as u32,
            byte_count: action.payload.len() as u32,
        });
        if bytes.capacity < action.payload.len() {
            return Err(Status::BufferTooSmall);
        }
        bytes.copy(&action.payload);
        app.take_action();
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_push_input_v1(
    handle: u32,
    event: *const InputEvent,
    text: *const u8,
    text_length: u32,
) -> Status {
    session(handle, |app| {
        let event = unsafe { buffer::read(event)? };
        let pane = pane(event.pane)?;
        if !matches!(event.kind, INPUT_TEXT | INPUT_PREEDIT) && text_length != 0 {
            return Err(Status::InvalidArgument);
        }
        let point = [event.x, event.y];
        let input = match event.kind {
            INPUT_MOVE => Input::Move(point),
            INPUT_PRESS => Input::Press(point),
            INPUT_RELEASE => Input::Release(point),
            INPUT_SCROLL => Input::Scroll {
                position: point,
                delta_y: event.value,
            },
            INPUT_KEY => match event.code {
                KEY_BACKSPACE => Input::Key(Key::Backspace),
                KEY_DELETE => Input::Key(Key::Delete),
                KEY_LEFT => Input::Key(Key::Left),
                KEY_RIGHT => Input::Key(Key::Right),
                KEY_HOME => Input::Key(Key::Home),
                KEY_END => Input::Key(Key::End),
                KEY_ENTER => Input::Key(Key::Enter),
                KEY_ESCAPE => Input::Key(Key::Escape),
                KEY_EDIT_VALUE => Input::Key(Key::EditValue),
                KEY_COPY => Input::Key(Key::Copy),
                KEY_PASTE => Input::Key(Key::Paste),
                KEY_UP => Input::Key(Key::Up),
                KEY_DOWN => Input::Key(Key::Down),
                KEY_SELECT_ALL => Input::Key(Key::SelectAll),
                KEY_UNDO => Input::Key(Key::Undo),
                KEY_REDO => Input::Key(Key::Redo),
                KEY_COMPLETE => Input::Key(Key::Complete),
                KEY_TAB => Input::Key(Key::Tab),
                KEY_CUT => Input::Key(Key::Cut),
                KEY_SELECT_LEFT => Input::Select(Direction::Left),
                KEY_SELECT_RIGHT => Input::Select(Direction::Right),
                KEY_SELECT_UP => Input::Select(Direction::Up),
                KEY_SELECT_DOWN => Input::Select(Direction::Down),
                KEY_SELECT_HOME => Input::Select(Direction::Home),
                KEY_SELECT_END => Input::Select(Direction::End),
                _ => return Err(Status::InvalidArgument),
            },
            INPUT_TEXT | INPUT_PREEDIT => {
                let text = unsafe { buffer::bytes(text, text_length, MAX_SOURCE_BYTES as u32)? };
                let text = std::str::from_utf8(text)
                    .map_err(|_| Status::InvalidArgument)?
                    .to_owned();
                if event.kind == INPUT_TEXT {
                    Input::Text(text)
                } else {
                    Input::Preedit(text)
                }
            }
            INPUT_FOCUS_LOST => Input::FocusLost,
            INPUT_ROTATION_AXIS => Input::RotationAxis {
                position: point,
                axis: event.value,
            },
            INPUT_ZOOM_AXIS => Input::ZoomAxis {
                position: point,
                axis: event.value,
            },
            _ => return Err(Status::InvalidArgument),
        };
        let flags = if matches!(
            event.kind,
            INPUT_MOVE | INPUT_PRESS | INPUT_RELEASE | INPUT_SCROLL
        ) {
            event.code
        } else {
            0
        };
        app.push_modified_input(
            pane,
            input,
            scriptsaber_ui::Modifiers {
                ctrl: flags & POINTER_CTRL != 0,
                shift: flags & POINTER_SHIFT != 0,
            },
        )?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_step_v1(handle: u32, dt: f32, out: *mut StepInfo) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        let step = app.step(dt)?;
        out.write(StepInfo {
            flags: step.flags,
            mesh_generations: step.mesh_generations,
            atlas_generation: step.atlas_generation,
            scene_generation: step.scene_generation,
            atlas_pages: step.atlas_pages,
            pending_actions: step.pending_actions,
            text_focused: u32::from(step.text_focused),
            preview_content_generation: step.preview_content_generation,
            preview_handheld: u32::from(step.preview_handheld),
            preview_time_s: step.preview_time_s,
        });
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_ui_mesh_v1(
    handle: u32,
    pane_code: u32,
    batches: *mut UiDrawBatch,
    batch_capacity: u32,
    vertices: *mut UiVertex,
    vertex_capacity: u32,
    indices: *mut u32,
    index_capacity: u32,
    out: *mut UiMeshInfo,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        let batches = unsafe { Output::new(batches, batch_capacity)? };
        let vertices = unsafe { Output::new(vertices, vertex_capacity)? };
        let indices = unsafe { Output::new(indices, index_capacity)? };
        let mesh = app.ui_mesh(pane(pane_code)?)?;
        out.write(UiMeshInfo {
            batch_count: mesh.batches.len() as u32,
            vertex_count: mesh.vertices.len() as u32,
            index_count: mesh.indices.len() as u32,
        });
        if batches.capacity < mesh.batches.len()
            || vertices.capacity < mesh.vertices.len()
            || indices.capacity < mesh.indices.len()
        {
            return Err(Status::BufferTooSmall);
        }
        batches.copy(&mesh.batches);
        vertices.copy(&mesh.vertices);
        indices.copy(&mesh.indices);
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_ui_atlas_v1(
    handle: u32,
    page: u32,
    pixels: *mut u8,
    capacity: u32,
    out: *mut AtlasInfo,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        let pixels = unsafe { Output::new(pixels, capacity)? };
        let page = app.atlas_page(page).ok_or(Status::NotFound)?;
        out.write(AtlasInfo {
            generation: page.generation,
            width: ATLAS_SIZE as u32,
            height: ATLAS_SIZE as u32,
            byte_count: page.pixels.len() as u32,
        });
        if pixels.capacity < page.pixels.len() {
            return Err(Status::BufferTooSmall);
        }
        pixels.copy(&page.pixels);
        Ok(())
    })
}

#[unsafe(no_mangle)]
extern "C" fn scriptsaber_set_preview_player_colors_v1(
    handle: u32,
    left_color: u32,
    right_color: u32,
) -> Status {
    session(handle, |app| {
        let rgb = |color: u32| {
            let [r, g, b, _] = color.to_le_bytes();
            [r, g, b]
        };
        app.set_preview_player_colors(rgb(left_color), rgb(right_color));
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_preview_scene_v1(handle: u32, out: *mut PreviewScene) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        out.write(app.preview_scene());
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_preview_grid_lines_v1(
    handle: u32,
    lines: *mut PreviewGridLine,
    capacity: u32,
    count: *mut u32,
) -> Status {
    session(handle, |app| unsafe {
        buffer::copy_count(lines, capacity, count, app.preview_grid())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_preview_mesh_v1(
    handle: u32,
    index: u32,
    vertices: *mut MeshVertex,
    vertex_capacity: u32,
    indices: *mut u32,
    index_capacity: u32,
    out: *mut MeshInfo,
) -> Status {
    session(handle, |app| unsafe {
        copy_mesh(
            app.preview_mesh(index),
            vertices,
            vertex_capacity,
            indices,
            index_capacity,
            out,
        )
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_preview_material_v1(
    handle: u32,
    index: u32,
    out: *mut MaterialInfo,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        out.write(app.preview_mesh(index).ok_or(Status::NotFound)?.material);
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_preview_mesh_inverse_v1(
    handle: u32,
    index: u32,
    out: *mut PreviewRigidTransform,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        out.write(app.preview_mesh(index).ok_or(Status::NotFound)?.inverse);
        Ok(())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_preview_trail_vertices_v1(
    handle: u32,
    index: u32,
    vertices: *mut PreviewTrailVertex,
    vertex_capacity: u32,
    indices: *mut u32,
    index_capacity: u32,
    out: *mut PreviewTrailInfo,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(out, 1)? };
        let vertices = unsafe { Output::new(vertices, vertex_capacity)? };
        let indices = unsafe { Output::new(indices, index_capacity)? };
        let trail = app.preview_trail(index).ok_or(Status::NotFound)?;
        out.write(trail.info);
        if vertices.capacity < trail.vertices.len() || indices.capacity < trail.indices.len() {
            return Err(Status::BufferTooSmall);
        }
        vertices.copy(&trail.vertices);
        indices.copy(&trail.indices);
        Ok(())
    })
}

/// # Safety
/// The result and nonempty output arrays must be writable for their declared
/// lengths and disjoint from one another and the source mesh.
unsafe fn copy_mesh(
    mesh: Option<&scriptsaber_preview::PreviewMesh>,
    vertices: *mut MeshVertex,
    vertex_capacity: u32,
    indices: *mut u32,
    index_capacity: u32,
    out: *mut MeshInfo,
) -> Result {
    let out = unsafe { Output::new(out, 1)? };
    let vertices = unsafe { Output::new(vertices, vertex_capacity)? };
    let indices = unsafe { Output::new(indices, index_capacity)? };
    let mesh = mesh.ok_or(Status::NotFound)?;
    out.write(mesh.info);
    if vertices.capacity < mesh.vertices.len() || indices.capacity < mesh.indices.len() {
        return Err(Status::BufferTooSmall);
    }
    vertices.copy(&mesh.vertices);
    indices.copy(&mesh.indices);
    Ok(())
}

#[cfg(test)]
mod tests;
