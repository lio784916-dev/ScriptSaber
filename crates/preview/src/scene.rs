use scriptsaber_abi::TrailProjection;
use scriptsaber_abi::{
    MaterialInfo, MeshInfo, MeshVertex, PreviewGridLine, PreviewScene, PreviewTrailInfo,
    PreviewTrailVertex,
};
use scriptsaber_authoring::{RenderTrail, Rotation, SWING_HALF_ANGLE_DEG, SaberView};
use scriptsaber_geometry::{
    build_mesh, mirror_x,
    trail::{TrailSettings, project_centered},
};
use scriptsaber_model::{BladeColor, FrameHand, MeshDefinition, MeshMaterial, TrailKind};

use scriptsaber_ui::{
    painter::{Painter, Rect},
    theme::THEME,
};

use crate::{
    VIEWER_PLAYER_COLORS,
    render_data::{material_info, rgb},
};

#[derive(Clone, PartialEq)]
pub struct PreviewMesh {
    pub name: String,
    pub info: MeshInfo,
    pub material: MaterialInfo,
    pub inverse: scriptsaber_abi::PreviewRigidTransform,
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
}

pub fn build(definition: &MeshDefinition, hand: FrameHand) -> PreviewMesh {
    let mut mesh = build_mesh(definition);
    if hand == FrameHand::Left {
        mirror_x(&mut mesh.positions, &mut mesh.normals, &mut mesh.indices);
    }
    PreviewMesh::from_local(
        definition.name(),
        definition.kind(),
        definition.material(),
        hand,
        mesh.positions
            .into_iter()
            .zip(mesh.normals)
            .zip(mesh.uvs)
            .map(|((position, normal), uv)| MeshVertex {
                position,
                normal,
                uv,
            })
            .collect(),
        mesh.indices,
    )
}

impl PreviewMesh {
    pub fn from_local(
        name: &str,
        kind: scriptsaber_model::MeshKind,
        material: MeshMaterial,
        hand: FrameHand,
        vertices: Vec<MeshVertex>,
        indices: Vec<u32>,
    ) -> Self {
        let color = rgb(match material.color {
            BladeColor::FixedSrgb(color) => color,
            BladeColor::PlayerColor => VIEWER_PLAYER_COLORS[hand as usize],
        });
        Self {
            name: name.to_owned(),
            info: MeshInfo {
                vertex_count: vertices.len() as u32,
                index_count: indices.len() as u32,
                part: kind as u32,
                color,
            },
            material: material_info(material),
            inverse: scriptsaber_abi::PreviewRigidTransform {
                row_x: [1.0, 0.0, 0.0, 0.0],
                row_y: [0.0, 1.0, 0.0, 0.0],
                row_z: [0.0, 0.0, 1.0, 0.0],
            },
            vertices,
            indices,
        }
    }
}

pub fn project_grid(scene: PreviewScene, lines: &[PreviewGridLine]) -> Option<ProjectedGrid> {
    let clip = Rect(scene.clip_rect);
    if lines.is_empty() || !clip.has_area() {
        return None;
    }
    let projection = projection(scene, clip);
    let labels = std::array::from_fn(|index| {
        let mark = lines
            .iter()
            .find(|line| line.mark != 0 && line.end_m[2] == index as f32)?;
        let [x, y] = project_centered(&projection, mark.end_m)?;
        let point = [clip.left() + clip.width() * 0.5 + x, clip.center_y() - y];
        clip.contains(point).then_some(point)
    });
    Some(ProjectedGrid { clip, labels })
}

pub fn projection(scene: PreviewScene, clip: Rect) -> TrailProjection {
    let eye = scene.eye_m.map(f64::from);
    let back = unit(std::array::from_fn(|axis| {
        eye[axis] - f64::from(scene.target_m[axis])
    }));
    let right = unit(cross(scene.up.map(f64::from), back));
    let up = cross(back, right);
    let focal = f64::from(scene.fov_y_radians * 0.5).tan().recip();
    let aspect = f64::from(clip.width()) / f64::from(clip.height());
    let [near, far] = [scene.near_m, scene.far_m].map(f64::from);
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

const GRID_STEP_M: f64 = 0.1;
const GRID_TOP: i32 = 10;

pub(crate) fn grid_lines(
    hands: [SaberView; 2],
    clip: Rect,
) -> impl Iterator<Item = PreviewGridLine> {
    let mut positions = hands
        .iter()
        .filter(|pose| pose.visible)
        .map(|pose| pose.position_m[1]);
    let range = positions.next().map(|first| {
        let [low, high] = positions.fold([first; 2], |[low, high], y| [low.min(y), high.max(y)]);
        [
            (low / GRID_STEP_M).floor() as i32 - 1,
            (high / GRID_STEP_M).ceil() as i32 + 1,
        ]
    });
    let line = |start_y, start_z, end_y, end_z, mark| {
        let point = |y, z| [0.0, y, z].map(|tick| (tick * GRID_STEP_M) as f32);
        PreviewGridLine {
            start_m: point(f64::from(start_y), f64::from(start_z)),
            end_m: point(f64::from(end_y), f64::from(end_z)),
            color: if mark {
                THEME.palette.preview_grid_mark
            } else {
                THEME.palette.preview_grid
            },
            mark: u32::from(mark),
        }
    };
    // A restored session can place the hands kilometres apart. Skip columns that would
    // merge into a solid fill even at maximum zoom, while retaining the horizontal ruler.
    let column_limit = (clip.width().clamp(1.0, 8192.0) * 16.0) as i32;
    range.into_iter().flat_map(move |[low, high]| {
        let columns = (high - low <= column_limit).then_some(low..=high);
        [0, GRID_TOP]
            .into_iter()
            .map(move |z| line(high, z, low, z, true))
            .chain(
                columns
                    .into_iter()
                    .flatten()
                    .map(move |y| line(y, 0, y, GRID_TOP, false)),
            )
            .chain((1..GRID_TOP).map(move |z| line(high, z, low, z, false)))
    })
}

#[derive(Clone, Copy, PartialEq)]
pub struct ProjectedGrid {
    clip: Rect,
    pub labels: [Option<[f32; 2]>; 2],
}

impl ProjectedGrid {
    pub fn draw(self, painter: &mut Painter<'_>) {
        let clip = self.clip.intersect(painter.clip);
        for (point, label) in self.labels.into_iter().zip(["0", "1 m"]) {
            let Some([x, y]) = point.filter(|&point| clip.contains(point)) else {
                continue;
            };
            let size = THEME.text.small;
            let width = painter.atlas.measure(label, size);
            if width + 8.0 <= clip.width() && size + 4.0 <= clip.height() {
                let x = (x + 4.0).min(clip.right() - width - 4.0);
                let baseline = (y - 3.0).max(clip.top() + size);
                painter.text(
                    label,
                    [x, baseline],
                    size,
                    THEME.palette.preview_grid_mark,
                    clip,
                );
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    low: [f64; 3],
    high: [f64; 3],
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            low: [f64::INFINITY; 3],
            high: [f64::NEG_INFINITY; 3],
        }
    }
}

impl Bounds {
    pub fn centered(radius: f32) -> Self {
        Self {
            low: [-f64::from(radius); 3],
            high: [f64::from(radius); 3],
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

    pub fn include_grid(&mut self, lines: &[PreviewGridLine], keep_center_y: bool) {
        let center_y = self.low[1].midpoint(self.high[1]);
        for point in lines
            .iter()
            .filter(|line| line.mark != 0)
            .flat_map(|line| [line.start_m, line.end_m])
        {
            self.include_point(point.map(f64::from));
        }
        if keep_center_y && center_y.is_finite() {
            let half = (center_y - self.low[1]).max(self.high[1] - center_y);
            self.low[1] = center_y - half;
            self.high[1] = center_y + half;
        }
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

    fn center_and_half_size(self) -> ([f64; 3], [f64; 3]) {
        self.extents().map_or(([0.0; 3], [0.0; 3]), |[low, high]| {
            (
                std::array::from_fn(|i| low[i].midpoint(high[i])),
                std::array::from_fn(|i| (high[i] - low[i]) * 0.5),
            )
        })
    }
}

const FOV_Y: f64 = 38.0_f64.to_radians();
const MIN_DISTANCE_M: f64 = 0.03;
const MIN_NEAR_M: f64 = 0.001;
const INNER_FRACTION: f64 = 0.84;
const MODEL_ZOOM: (f32, f32) = (0.5, 4.0);

fn fit_distance(half_size: [f64; 3], clip: Rect, camera: PreviewCamera) -> f64 {
    let (back, up) = camera.basis();
    let depth = dot(half_size, back.map(f64::abs));
    let height = dot(half_size, up.map(f64::abs));
    let aspect = if clip.has_area() {
        f64::from(clip.width()) / f64::from(clip.height())
    } else {
        1.0
    };
    depth + (half_size[1] / aspect).max(height) / ((FOV_Y * 0.5).tan() * INNER_FRACTION)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewCamera {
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
    pub const MAX_PITCH: f32 = 89.0;

    fn pitch_limit(angle: f32) -> f32 {
        angle.clamp(-Self::MAX_PITCH, Self::MAX_PITCH)
    }

    pub fn clamped(pitch: f32, zoom: f32, vr: bool) -> Self {
        let (min, max) = if vr { MODEL_ZOOM } else { (0.25, 16.0) };
        Self {
            pitch: Self::pitch_limit(pitch),
            zoom: zoom.clamp(min, max),
        }
    }

    pub fn basis(self) -> ([f64; 3], [f64; 3]) {
        let (sin, cos) = f64::from(self.pitch).to_radians().sin_cos();
        ([-cos, 0.0, sin], [sin, 0.0, cos])
    }
}

#[derive(Clone, Copy)]
pub struct OrbitFit {
    clip: Rect,
    center: [f64; 3],
    half_size: [f64; 3],
    base_distance: f64,
}

impl OrbitFit {
    fn distance(self, zoom: f32) -> f64 {
        (self.base_distance / f64::from(zoom)).max(MIN_DISTANCE_M)
    }

    fn limit_z(self, z: f64) -> f64 {
        z.clamp(
            self.center[2] - self.half_size[2],
            self.center[2] + self.half_size[2],
        )
    }

    pub(crate) fn view(self, drag: &AxialDrag, model: bool) -> (PreviewScene, ViewDepth) {
        let camera = if model {
            PreviewCamera::default()
        } else {
            drag.camera()
        };
        let (back, up) = camera.basis();
        let mut target = self.center;
        if !model {
            target[2] = self.limit_z(drag.target_z.unwrap_or(target[2]));
        }
        let distance = self.distance(camera.zoom);
        let eye: [f64; 3] = std::array::from_fn(|axis| target[axis] + back[axis] * distance);
        let model_scale = if model {
            let height = 2.0 * self.half_size[2];
            ((1.0_f64 / 3.0).min(0.5 / height) * f64::from(drag.camera().zoom)) as f32
        } else {
            0.0
        };
        (
            PreviewScene {
                clip_rect: self.clip.0,
                eye_m: eye.map(|value| value as f32),
                target_m: target.map(|value| value as f32),
                up: up.map(|value| value as f32),
                fov_y_radians: FOV_Y as f32,
                fit_center_m: self.center.map(|value| value as f32),
                fit_half_size_m: self.half_size.map(|value| value as f32),
                model_scale,
                model_zoom_min: if model { MODEL_ZOOM.0 } else { 0.0 },
                model_zoom_max: if model { MODEL_ZOOM.1 } else { 0.0 },
                ..PreviewScene::default()
            },
            ViewDepth {
                eye,
                back,
                distance,
            },
        )
    }
}

pub(crate) struct ViewDepth {
    pub eye: [f64; 3],
    back: [f64; 3],
    distance: f64,
}

impl ViewDepth {
    pub fn clip(self, scene: &mut PreviewScene, points: impl Iterator<Item = [f32; 3]>) {
        let Self {
            eye,
            back,
            distance,
        } = self;
        let [nearest, farthest] = points.fold([f64::INFINITY, MIN_NEAR_M], |[near, far], point| {
            let depth = dot(back, std::array::from_fn(|i| eye[i] - f64::from(point[i])));
            [near.min(depth), far.max(depth)]
        });
        let near = (nearest * 0.5).clamp(MIN_NEAR_M, distance * 0.5);
        scene.near_m = near as f32;
        scene.far_m = (farthest.max(near) + MIN_NEAR_M.max(farthest * 0.05)) as f32;
    }
}

impl OrbitFit {
    fn zoom_z(self, point: [f32; 2], z: f64, camera: PreviewCamera, next_zoom: f32) -> f64 {
        let distance = self.distance(camera.zoom);
        let next_distance = self.distance(next_zoom);
        let (back, up) = camera.basis();
        let vertical = 2.0 * f64::from(self.clip.center_y() - point[1])
            / f64::from(self.clip.height())
            * (FOV_Y * 0.5).tan();
        // The ray hits the target plane at depth distance. The ray's horizontal component
        // has no world Z component, so only its vertical component affects the new target.
        let hit_delta_z = vertical * distance * up[2];
        let keep_vertical = up[2] + vertical * back[2];
        let fraction = 1.0 - next_distance / distance;
        let shift = if keep_vertical > 0.0 {
            (vertical * (distance - next_distance) / keep_vertical)
                .clamp(hit_delta_z.min(0.0), hit_delta_z.max(0.0))
        } else {
            hit_delta_z * fraction
        };
        self.limit_z(z + shift)
    }
}

#[derive(Default)]
pub(crate) struct PreviewFit {
    key: Option<(Bounds, Rect)>,
    orbit: Option<OrbitFit>,
}

impl PreviewFit {
    pub fn update(&mut self, bounds: Bounds, clip: Rect) -> OrbitFit {
        let key = (bounds, clip);
        if self.key != Some(key) {
            let (center, half_size) = bounds.center_and_half_size();
            self.orbit = Some(OrbitFit {
                clip,
                center,
                half_size,
                base_distance: fit_distance(half_size, clip, PreviewCamera::default()),
            });
            self.key = Some(key);
        }
        self.orbit.unwrap()
    }

    pub fn orbit(&self) -> Option<OrbitFit> {
        self.orbit.filter(|fit| fit.clip.has_area())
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

#[derive(Clone, Copy)]
pub enum PointerPhase {
    Move,
    Press,
    Release,
}

#[derive(Default)]
pub struct AxialDrag {
    radians: f64,
    camera: PreviewCamera,
    target_z: Option<f64>,
    previous: Option<[f32; 2]>,
}

impl AxialDrag {
    pub fn pointer(
        &mut self,
        phase: PointerPhase,
        clip: Rect,
        point: [f32; 2],
        allow_pitch: bool,
    ) -> bool {
        let inside = clip.contains(point);
        if matches!(phase, PointerPhase::Press) {
            self.previous = inside.then_some(point);
            return false;
        }
        let previous = self.previous.take();
        if !clip.has_area() {
            return false;
        }
        const MIN_PITCH_DRAG_PX: f64 = 0.25;
        let released = matches!(phase, PointerPhase::Release);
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
        let pitched = allow_pitch && dy.abs() >= MIN_PITCH_DRAG_PX;
        if pitched {
            self.camera.pitch =
                PreviewCamera::pitch_limit(pitch + (dy / f64::from(clip.height()) * 180.0) as f32);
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

    pub fn wheel(&mut self, delta_y: f32, aiming: Option<(OrbitFit, [f32; 2])>, vr: bool) -> bool {
        let previous = self.camera;
        if !self.zoom_by(1.12_f64.powf(-f64::from(delta_y) / 120.0), vr) {
            return false;
        }
        if let Some((fit, point)) = aiming {
            let z = fit.limit_z(self.target_z.unwrap_or(fit.center[2]));
            let zoom = self.camera.zoom;
            self.target_z = if zoom > previous.zoom {
                Some(fit.zoom_z(point, z, previous, zoom))
            } else if zoom > 1.0 {
                let fraction = f64::from((zoom - 1.0) / (previous.zoom - 1.0));
                Some(fit.center[2] + (z - fit.center[2]) * fraction)
            } else {
                None
            };
        }
        true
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
        self.reset_aim();
        self.cancel();
    }

    pub fn reset_aim(&mut self) {
        self.target_z = None;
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

pub struct PreviewTrail {
    pub info: PreviewTrailInfo,
    pub vertices: Vec<PreviewTrailVertex>,
    pub indices: Vec<u32>,
}

impl PreviewTrail {
    pub(crate) fn from_ribbon(ribbon: &RenderTrail, eye: [f64; 3], model: bool) -> Self {
        let vertices = ribbon
            .vertices
            .iter()
            .map(|vertex| {
                let mut position = vertex.position_m;
                if !model && vertex.half_width_m != 0.0 {
                    let direction = vertex.direction.map(f64::from);
                    let side = line_side(direction, std::array::from_fn(|i| eye[i] - position[i]));
                    let width = f64::from(vertex.half_width_m);
                    position = std::array::from_fn(|i| position[i] + side[i] * width);
                }
                PreviewTrailVertex {
                    position: position.map(|v| v as f32),
                    color: rgb(vertex.color_srgb),
                    intensity: vertex.intensity,
                    direction: vertex.direction,
                    signed_half_width_m: vertex.half_width_m,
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

pub(super) fn line_side(direction: [f64; 3], sight: [f64; 3]) -> [f64; 3] {
    let mut side = cross(direction, sight);
    if dot(side, side) <= 1e-10 {
        side = cross(direction, [0.0, 1.0, 0.0]);
    }
    if dot(side, side) <= 1e-10 {
        return [1.0, 0.0, 0.0];
    }
    unit(side)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter().zip(b).map(|(a, b)| a * b).sum()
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
