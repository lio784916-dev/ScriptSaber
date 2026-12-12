//! ScriptSaber's C ABI. See include/scriptsaber.h and docs/unified-runtime-abi.md.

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
use scriptsaber_app::{
    App, AppError, HostKind, Input, IoResult, MaterialInfo, MeshInfo, MeshVertex, Pane,
    PreviewGridLine, PreviewScene, PreviewTrailInfo, PreviewTrailVertex,
};
use scriptsaber_model::MAX_SOURCE_BYTES;
use scriptsaber_ui::{
    Direction, Key, Viewport,
    font::ATLAS_SIZE,
    painter::{UiDrawBatch, UiVertex},
};

const MAX_IO_BYTES: u32 = 2 * 1024 * 1024;
const ALLOC_ALIGN: usize = 16;

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Ok = 0,
    BufferTooSmall = 1,
    InvalidSource = 2,
    InvalidState = 3,
    InvalidArgument = 4,
    InternalError = 5,
    NotFound = 6,
}

impl From<AppError> for Status {
    fn from(error: AppError) -> Self {
        match error {
            AppError::InvalidSource => Self::InvalidSource,
            AppError::InvalidState => Self::InvalidState,
            AppError::InvalidArgument => Self::InvalidArgument,
            AppError::Internal => Self::InternalError,
            AppError::NotFound => Self::NotFound,
        }
    }
}

type Result<T = ()> = std::result::Result<T, Status>;

#[repr(u32)]
enum InputKind {
    ZoomAxis = 9,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InputEvent {
    kind: u32,
    code: u32,
    x: f32,
    y: f32,
    value: f32,
    pane: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StepInfo {
    flags: u32,
    mesh_generations: [u32; 3],
    atlas_generation: u32,
    scene_generation: u32,
    atlas_pages: u32,
    pending_actions: u32,
    text_focused: u32,
    preview_content_generation: u32,
    preview_handheld: u32,
    preview_time_s: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct UiMeshInfo {
    batch_count: u32,
    vertex_count: u32,
    index_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct AtlasInfo {
    generation: u32,
    width: u32,
    height: u32,
    byte_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ActionInfo {
    id: u32,
    kind: u32,
    byte_count: u32,
}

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
        let host = match host {
            0 => HostKind::Vr,
            1 => HostKind::Desktop,
            2 => HostKind::Web,
            3 => HostKind::VrSolo,
            _ => return Err(Status::InvalidArgument),
        };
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
    match code {
        0 => Ok(Pane::Main),
        1 => Ok(Pane::Left),
        2 => Ok(Pane::Right),
        _ => Err(Status::InvalidArgument),
    }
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
        let id = unsafe { buffer::bytes(id, length, 4096)? };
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
        let id = unsafe { buffer::bytes(id, id_length, 4096)? };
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
        let result = match result {
            0 => IoResult::Success,
            1 => IoResult::Canceled,
            2 => IoResult::Failed,
            _ => return Err(Status::InvalidArgument),
        };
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
            // ActionKind discriminants are shared with ScriptSaberActionKind, including capture.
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
        if !matches!(event.kind, 5 | 6) && text_length != 0 {
            return Err(Status::InvalidArgument);
        }
        let point = [event.x, event.y];
        let input = match event.kind {
            0 => Input::Move(point),
            1 => Input::Press(point),
            2 => Input::Release(point),
            3 => Input::Scroll {
                position: point,
                delta_y: event.value,
            },
            4 => {
                let key = match event.code {
                    1 => Key::Backspace,
                    2 => Key::Delete,
                    3 => Key::Left,
                    4 => Key::Right,
                    5 => Key::Home,
                    6 => Key::End,
                    7 => Key::Enter,
                    8 => Key::Escape,
                    9 => Key::Copy,
                    10 => Key::Paste,
                    11 => Key::Up,
                    12 => Key::Down,
                    13 => Key::SelectAll,
                    14 => Key::Undo,
                    15 => Key::Redo,
                    16 => Key::Complete,
                    17 => Key::Tab,
                    18 => Key::Cut,
                    19..=24 => {
                        let directions = [
                            Direction::Left,
                            Direction::Right,
                            Direction::Up,
                            Direction::Down,
                            Direction::Home,
                            Direction::End,
                        ];
                        return app
                            .push_input(pane, Input::Select(directions[(event.code - 19) as usize]))
                            .map_err(Into::into);
                    }
                    _ => return Err(Status::InvalidArgument),
                };
                Input::Key(key)
            }
            5 | 6 => {
                let text = unsafe { buffer::bytes(text, text_length, MAX_SOURCE_BYTES as u32)? };
                let text = std::str::from_utf8(text)
                    .map_err(|_| Status::InvalidArgument)?
                    .to_owned();
                if event.kind == 5 {
                    Input::Text(text)
                } else {
                    Input::Preedit(text)
                }
            }
            7 => Input::FocusLost,
            8 => Input::RotationAxis {
                position: point,
                axis: event.value,
            },
            kind if kind == InputKind::ZoomAxis as u32 => Input::ZoomAxis {
                position: point,
                axis: event.value,
            },
            _ => return Err(Status::InvalidArgument),
        };
        app.push_input(pane, input)?;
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
unsafe extern "C" fn scriptsaber_preview_grid_v1(
    handle: u32,
    lines: *mut PreviewGridLine,
    capacity: u32,
) -> Status {
    session(handle, |app| {
        let out = unsafe { Output::new(lines, capacity)? };
        let grid = app.preview_grid();
        if out.capacity < grid.len() {
            return Err(Status::BufferTooSmall);
        }
        out.copy(grid);
        Ok(())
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
    session(handle, |app| {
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
unsafe extern "C" fn scriptsaber_preview_trail_v1(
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

fn copy_mesh(
    mesh: Option<&scriptsaber_app::PreviewMesh>,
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
