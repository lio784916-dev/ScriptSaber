use scriptsaber_core::{
    BladeColor, FrameHand, MeshDefinition, TrailKind, build_mesh, mirror_x,
    trail::{TrailProjection, TrailSettings},
};

use crate::{
    Input,
    authoring::{RenderTrail, Rotation, SWING_HALF_ANGLE_DEG, SaberView},
    render_data::{MaterialInfo, rgb},
    ui::{Painter, Rect, theme::THEME},
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshInfo {
    pub vertex_count: u32,
    pub index_count: u32,
    pub part: u32,
    pub color: u32,
}

#[derive(Clone)]
pub struct PreviewMesh {
    pub name: String,
    pub info: MeshInfo,
    pub material: MaterialInfo,
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
}

pub(crate) fn build(definition: &MeshDefinition, hand: FrameHand) -> PreviewMesh {
    let mut mesh = build_mesh(definition);
    if hand == FrameHand::Left {
        mirror_x(&mut mesh.positions, &mut mesh.normals, &mut mesh.indices);
    }
    let vertices: Vec<_> = mesh
        .positions
        .into_iter()
        .zip(mesh.normals)
        .zip(mesh.uvs)
        .map(|((position, normal), uv)| MeshVertex {
            position,
            normal,
            uv,
        })
        .collect();
    let material = definition.material();
    let color = rgb(match material.color {
        BladeColor::FixedSrgb(color) => color,
        BladeColor::PlayerColor if hand == FrameHand::Left => {
            crate::runtime::VIEWER_PLAYER_COLORS[0]
        }
        BladeColor::PlayerColor => crate::runtime::VIEWER_PLAYER_COLORS[1],
    });
    PreviewMesh {
        name: definition.name().to_owned(),
        info: MeshInfo {
            vertex_count: vertices.len() as u32,
            index_count: mesh.indices.len() as u32,
            part: definition.kind() as u32,
            color,
        },
        material: material.into(),
        vertices,
        indices: mesh.indices,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreviewScene {
    pub clip_rect: [f32; 4],
    pub eye: [f32; 3],
    pub up: [f32; 3],
    pub center_m: [f32; 3],
    pub scale_from_meters: f32,
    pub fov_y_radians: f32,
    pub near: f32,
    pub far: f32,
    pub mesh_count: u32,
    pub visible: u32,
    pub speed_mps: f32,
    pub studio: u32,
    pub trail_count: u32,
    pub grid_y_ticks: [i32; 2],
}

impl PreviewScene {
    pub(crate) fn project_grid(self) -> Option<ProjectedGrid> {
        let [min_y, max_y] = self.grid_y_ticks;
        let clip = Rect(self.clip_rect);
        if min_y >= max_y || !clip.has_area() {
            return None;
        }
        let projection = self.projection(clip);
        let screen = |y: i32, z: i32| {
            let point = [0.0, f64::from(y) * GRID_STEP_M, f64::from(z) * GRID_STEP_M];
            let normalized = std::array::from_fn(|axis| {
                (point[axis] as f32 - self.center_m[axis]) * self.scale_from_meters
            });
            let [x, y] = projection.project_centered(normalized)?;
            Some([clip.left() + clip.width() * 0.5 + x, clip.center_y() - y])
        };
        let [a, bottom] = screen(min_y, 0)?;
        let [b, top] = screen(max_y, GRID_TOP)?;
        Some(ProjectedGrid {
            clip,
            area: Rect::new(a.min(b), top, a.max(b), bottom),
            columns: max_y - min_y,
        })
    }

    fn projection(self, clip: Rect) -> TrailProjection {
        let eye = self.eye.map(f64::from);
        let back = unit(eye);
        let right = unit(cross(self.up.map(f64::from), back));
        let up = cross(back, right);
        let focal = f64::from(self.fov_y_radians * 0.5).tan().recip();
        let aspect = f64::from(clip.width()) / f64::from(clip.height());
        let [near, far] = [self.near, self.far].map(f64::from);
        let depth = (far + near) / (near - far);
        let row = |axis: [f64; 3], scale: f64, bias: f64| {
            let offset = axis.into_iter().zip(eye).map(|(a, b)| a * b).sum::<f64>();
            let [x, y, z] = axis.map(|value| value * scale);
            [x, y, z, bias - offset * scale].map(|value| value as f32)
        };
        TrailProjection {
            matrix: [
                row(right, focal / aspect, 0.0),
                row(up, focal, 0.0),
                row(back, depth, 2.0 * near * far / (near - far)),
                row(back, -1.0, 0.0),
            ],
            width: clip.width(),
            height: clip.height(),
        }
    }
}

const GRID_STEP_M: f64 = 0.1;
const GRID_TOP: i32 = 10;

#[derive(Clone, Copy)]
pub(crate) struct PreviewGrid {
    y_ticks: [i32; 2],
}

impl PreviewGrid {
    pub fn for_hands(hands: [SaberView; 2]) -> Self {
        let [left, right] = hands.map(|pose| pose.position_m[1] / GRID_STEP_M);
        Self {
            y_ticks: [
                left.min(right).min(0.0).floor() as i32 - 1,
                left.max(right).max(0.0).ceil() as i32 + 1,
            ],
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ProjectedGrid {
    clip: Rect,
    area: Rect,
    columns: i32,
}

impl ProjectedGrid {
    pub fn draw(self, painter: &mut Painter<'_>) {
        let previous = painter.clip;
        let clip = self.clip.intersect(previous);
        painter.clip = clip;
        let [left, top, right, bottom] = self.area.0;
        let dx = self.area.width() / self.columns as f32;
        let dy = self.area.height() / GRID_TOP as f32;
        let p = &THEME.palette;
        // At very small scales the 10 cm lines would merge into a solid fill.
        if dx.min(dy) >= 2.0 {
            for column in 0..=self.columns {
                let x = left + column as f32 * dx;
                painter.line([x, top], [x, bottom], 1.0, p.preview_grid);
            }
            for row in 1..GRID_TOP {
                let y = top + row as f32 * dy;
                painter.line([left, y], [right, y], 1.0, p.preview_grid);
            }
        }
        for (y, label) in [(top, "1 m"), (bottom, "0")] {
            painter.line([left, y], [right, y], 2.0, p.preview_grid_mark);
            let size = THEME.text.small;
            let width = painter.atlas.measure(label, size);
            if width + 8.0 <= clip.width() && size + 4.0 <= clip.height() {
                let x = (right + 4.0).min(clip.right() - width - 4.0);
                let baseline = (y - 3.0).max(clip.top() + size);
                painter.text(label, [x, baseline], size, p.preview_grid_mark, clip);
            }
        }
        painter.clip = previous;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds {
    low: [f64; 3],
    high: [f64; 3],
    grid_y_ticks: [i32; 2],
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            low: [f64::INFINITY; 3],
            high: [f64::NEG_INFINITY; 3],
            grid_y_ticks: [0; 2],
        }
    }
}

impl Bounds {
    pub fn centered(radius: f32) -> Self {
        Self {
            low: [-f64::from(radius); 3],
            high: [f64::from(radius); 3],
            grid_y_ticks: [0; 2],
        }
    }

    pub fn include_body(&mut self, saber: SaberView, points: impl Iterator<Item = [f32; 3]>) {
        let mut radius: f64 = 0.0;
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for [x, y, z] in points.map(|point| point.map(f64::from)) {
            radius = radius.max(x.hypot(y));
            low = low.min(z);
            high = high.max(z);
        }
        if low <= high {
            self.include_sweep(saber, [low, high], radius);
        }
    }

    pub fn include_point(&mut self, point: [f64; 3]) {
        for (axis, value) in point.into_iter().enumerate() {
            self.low[axis] = self.low[axis].min(value);
            self.high[axis] = self.high[axis].max(value);
        }
    }

    pub fn extents(self) -> Option<[[f64; 3]; 2]> {
        self.low[0].is_finite().then_some([self.low, self.high])
    }

    pub fn include_preview_trails(&mut self, trails: &[PreviewTrail]) {
        for vertex in trails.iter().flat_map(|trail| &trail.vertices) {
            self.include_point(vertex.position.map(f64::from));
        }
    }

    pub fn include_trail(&mut self, saber: SaberView, settings: TrailSettings, width: f32) {
        if settings.kind == TrailKind::Line as u32 {
            self.include_sweep(saber, [f64::from(settings.z); 2], f64::from(width) * 0.5);
        } else {
            self.include_sweep(
                saber,
                [f64::from(settings.bottom), f64::from(settings.top)],
                0.0,
            );
        }
    }

    pub fn with_grid(mut self, grid: PreviewGrid) -> Self {
        self.grid_y_ticks = grid.y_ticks;
        let [left, right] = grid.y_ticks.map(|tick| f64::from(tick) * GRID_STEP_M);
        for (axis, [low, high]) in [
            [0.0, 0.0],
            [left, right],
            [0.0, f64::from(GRID_TOP) * GRID_STEP_M],
        ]
        .into_iter()
        .enumerate()
        {
            self.low[axis] = self.low[axis].min(low);
            self.high[axis] = self.high[axis].max(high);
        }
        self
    }

    fn include_sweep(&mut self, saber: SaberView, endpoints: [f64; 2], radius: f64) {
        let rotation = Rotation::new(saber.rotation_deg);
        for z in endpoints {
            // The capsule around the local Z interval contains the rotation-invariant cylinder.
            // Its endpoint centers follow arcs with fixed cosine and sine coefficients.
            let cosine = rotation.apply([0.0, 0.0, z]);
            let sine = rotation.apply([0.0, -z, 0.0]);
            for axis in 0..3 {
                let [min, max] = orbit_extent(cosine[axis], sine[axis]);
                let origin = saber.position_m[axis];
                self.low[axis] = self.low[axis].min(origin + min - radius);
                self.high[axis] = self.high[axis].max(origin + max + radius);
            }
        }
    }

    fn fit(self, scene: Self, clip: Rect, camera: Option<PreviewCamera>) -> PreviewScene {
        const INNER_FRACTION: f64 = 0.84;
        const MIN_NEAR: f64 = 1e-3;
        const MIN_HALF_FOV: f64 = 1e-4;
        let fov = 38.0_f64.to_radians();
        let tangent = (fov * 0.5).tan() * INNER_FRACTION;
        let aspect = f64::from(clip.width()) / f64::from(clip.height());
        let (center, half_spans) = if self.low[0].is_finite() {
            (
                std::array::from_fn(|i| self.low[i].midpoint(self.high[i])),
                std::array::from_fn(|i| (self.high[i] - self.low[i]) * 0.5),
            )
        } else {
            ([0.0; 3], [0.0; 3])
        };
        let extent = half_spans.into_iter().fold(1e-6_f64, f64::max);
        let [x, width, z] = half_spans.map(|half| half / extent);
        let camera = camera.unwrap_or_default();
        let (back, up) = camera.basis();
        let zoom = f64::from(camera.zoom);
        let depth = x * back[0].abs() + z * back[2].abs();
        let height = x * up[0].abs() + z * up[2].abs();
        let clearance = if aspect > 0.0 && aspect.is_finite() {
            (width / aspect).max(height).max(1e-6) / tangent
        } else {
            1.0
        };
        let depth_at = |high: bool| {
            (0..3)
                .map(|axis| {
                    let edge = if high == (back[axis] >= 0.0) {
                        scene.high[axis]
                    } else {
                        scene.low[axis]
                    };
                    (edge - center[axis]) * back[axis] / extent
                })
                .sum::<f64>()
        };
        let (front_depth, back_depth) = if scene.extents().is_some() {
            (depth.max(depth_at(true)), depth.max(-depth_at(false)))
        } else {
            (depth, depth)
        };
        let base_distance = depth + clearance;
        let min_clearance = (2.0 * MIN_NEAR).max(front_depth * 8.0 * f64::from(f32::EPSILON));
        let distance = base_distance.max(front_depth + min_clearance);
        let half_fov = ((fov * 0.5).tan() / zoom * (base_distance / distance))
            .atan()
            .max(MIN_HALF_FOV);
        // Keep the camera and clip planes in the same scaled units as the model.
        PreviewScene {
            clip_rect: clip.0,
            eye: back.map(|component| (component * distance * zoom) as f32),
            up: up.map(|component| component as f32),
            center_m: center.map(|value| value as f32),
            scale_from_meters: (zoom / extent) as f32,
            fov_y_radians: (2.0 * half_fov) as f32,
            near: (((distance - front_depth) * 0.5).max(MIN_NEAR) * zoom) as f32,
            far: ((distance + back_depth + 1.0) * zoom) as f32,
            grid_y_ticks: if clip.has_area() && camera == PreviewCamera::default() {
                self.grid_y_ticks
            } else {
                [0; 2]
            },
            ..PreviewScene::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PreviewCamera {
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for PreviewCamera {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            zoom: 1.0,
        }
    }
}

impl PreviewCamera {
    pub fn clamped(pitch: f32, zoom: f32, vr: bool) -> Self {
        let (min, max) = if vr { (0.5, 4.0) } else { (0.25, 16.0) };
        Self {
            pitch: pitch.clamp(-89.0, 89.0),
            zoom: zoom.clamp(min, max),
        }
    }

    pub fn fit_override(self) -> Option<Self> {
        (self != Self::default()).then_some(self)
    }

    pub fn basis(self) -> ([f64; 3], [f64; 3]) {
        let (sin, cos) = f64::from(self.pitch).to_radians().sin_cos();
        ([-cos, 0.0, sin], [sin, 0.0, cos])
    }
}

#[derive(Default)]
pub(crate) struct PreviewFit {
    key: Option<(Bounds, Bounds, Rect, Option<PreviewCamera>)>,
    view: PreviewScene,
}

impl PreviewFit {
    pub fn view(&mut self, bounds: Bounds, clip: Rect) -> PreviewScene {
        self.view_from(bounds, bounds, clip, None)
    }

    pub fn view_from(
        &mut self,
        bounds: Bounds,
        scene: Bounds,
        clip: Rect,
        camera: Option<PreviewCamera>,
    ) -> PreviewScene {
        let key = Some((bounds, scene, clip, camera));
        if self.key != key {
            self.key = key;
            self.view = bounds.fit(scene, clip, camera);
        }
        self.view
    }
}

fn orbit_extent(a: f64, b: f64) -> [f64; 2] {
    let angle = SWING_HALF_ANGLE_DEG.to_radians();
    let (sin, cos) = angle.sin_cos();
    let midpoint = a * cos;
    let half_span = (b * sin).abs();
    let radius = a.hypot(b);
    let max = if b.abs().atan2(a) <= angle {
        radius
    } else {
        midpoint + half_span
    };
    let min = if b.abs().atan2(-a) <= angle {
        -radius
    } else {
        midpoint - half_span
    };
    [min, max]
}

#[derive(Default)]
pub(crate) struct AxialDrag {
    radians: f64,
    camera: PreviewCamera,
    previous: Option<[f32; 2]>,
}

impl AxialDrag {
    pub fn pointer(&mut self, input: &Input, clip: Rect, point: [f32; 2]) -> bool {
        let inside = clip.contains(point);
        if matches!(input, Input::Press(_)) {
            self.previous = inside.then_some(point);
            return false;
        }
        let previous = self.previous.take();
        if !clip.has_area() {
            return false;
        }
        const MIN_PITCH_DRAG_PX: f64 = 0.25;
        let released = matches!(input, Input::Release(_));
        if released && !inside {
            return false;
        }
        let Some([x, y]) = previous else {
            return false;
        };
        let dx = f64::from(point[0]) - f64::from(x);
        let dy = f64::from(point[1]) - f64::from(y);
        let pitch = self.camera.pitch;
        if dx != 0.0 {
            self.turn(dx / f64::from(clip.width()));
        }
        // Ignore sub-pixel vertical raycast jitter from curved VR panels while preserving slow drags.
        let pitched = dy.abs() >= MIN_PITCH_DRAG_PX;
        if pitched {
            self.camera.pitch =
                (pitch + (dy / f64::from(clip.height()) * 180.0) as f32).clamp(-89.0, 89.0);
        }
        if !released {
            self.previous = Some([point[0], if pitched { point[1] } else { y }]);
        }
        dx != 0.0 || self.camera.pitch != pitch
    }

    pub fn axis(&mut self, axis: f32, dt: f32) -> bool {
        let amount = Self::axis_amount(axis) * f64::from(dt);
        if amount == 0.0 {
            return false;
        }
        self.turn(0.5 * amount);
        true
    }

    fn axis_amount(axis: f32) -> f64 {
        const DEAD_ZONE: f32 = 0.2;
        let amount = (axis.abs().clamp(DEAD_ZONE, 1.0) - DEAD_ZONE) / (1.0 - DEAD_ZONE);
        f64::from(amount * axis.signum())
    }

    pub fn zoom_axis(&mut self, axis: f32, dt: f32) -> bool {
        self.zoom_by(
            2.0_f64.powf(1.2 * Self::axis_amount(axis) * f64::from(dt)),
            true,
        )
    }

    pub fn wheel(&mut self, delta_y: f32, vr: bool) -> bool {
        self.zoom_by(1.12_f64.powf(-f64::from(delta_y) / 120.0), vr)
    }

    fn zoom_by(&mut self, factor: f64, vr: bool) -> bool {
        let previous = self.camera;
        self.camera = PreviewCamera::clamped(
            previous.pitch,
            (f64::from(previous.zoom) * factor) as f32,
            vr,
        );
        self.camera != previous
    }

    pub fn camera(&self) -> PreviewCamera {
        self.camera
    }

    pub fn set_camera(&mut self, camera: PreviewCamera) {
        self.camera = camera;
        self.cancel();
    }

    fn turn(&mut self, turns: f64) {
        let full = std::f64::consts::TAU;
        self.radians = (self.radians + turns * full).rem_euclid(full);
    }

    pub fn set_angle(&mut self, degrees: f32) {
        self.radians = f64::from(degrees).to_radians();
        self.cancel();
    }

    pub fn angle(&self) -> f64 {
        self.radians.to_degrees()
    }

    pub fn cancel(&mut self) {
        self.previous = None;
    }

    pub fn rotation(&self, pose: SaberView) -> Rotation {
        Rotation::new(pose.rotation_deg).with_local_z(self.radians)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreviewTrailVertex {
    pub position: [f32; 3],
    pub color: u32,
    pub bloom_alpha: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreviewTrailInfo {
    pub vertex_count: u32,
    pub index_count: u32,
    pub blend: u32,
    pub emission: f32,
}

pub struct PreviewTrail {
    pub info: PreviewTrailInfo,
    pub vertices: Vec<PreviewTrailVertex>,
    pub indices: Vec<u32>,
}

impl PreviewTrail {
    pub(crate) fn from_ribbon(ribbon: &RenderTrail, eye: [f64; 3], up: [f64; 3]) -> Self {
        let vertices = ribbon
            .vertices
            .iter()
            .map(|vertex| {
                let direction = vertex.direction.map(f64::from);
                let mut side = cross(direction, eye);
                let mut length = magnitude(side);
                if length <= f64::EPSILON {
                    side = cross(direction, up);
                    length = magnitude(side);
                }
                let width = f64::from(vertex.half_width_m) / length.max(f64::EPSILON);
                PreviewTrailVertex {
                    position: std::array::from_fn(|axis| {
                        (vertex.position_m[axis] + side[axis] * width) as f32
                    }),
                    color: rgb(vertex.color_srgb) & 0x00ffffff
                        | ((vertex.intensity.clamp(0.0, 1.0) * 255.0).round() as u32) << 24,
                    bloom_alpha: vertex.bloom_alpha,
                }
            })
            .collect();
        Self {
            info: PreviewTrailInfo {
                vertex_count: ribbon.vertices.len() as u32,
                index_count: ribbon.indices.len() as u32,
                blend: ribbon.blend as u32,
                emission: ribbon.emission,
            },
            vertices,
            indices: ribbon.indices.clone(),
        }
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| {
        a[(axis + 1) % 3] * b[(axis + 2) % 3] - a[(axis + 2) % 3] * b[(axis + 1) % 3]
    })
}

fn magnitude(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let length = magnitude(v);
    v.map(|value| value / length)
}
