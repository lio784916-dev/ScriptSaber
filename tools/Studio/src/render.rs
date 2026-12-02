use scriptsaber_core::SceneSection;
use scriptsaber_core::TrailBlend;
use studio_engine::{Camera, RenderScene, RenderTrail, Rotation, TrailPoints};

const WIDTH: usize = 1040;
const HEIGHT: usize = 384;
const MESH: Rect = Rect::new(16, 50, 680, 368);
const SECTION: Rect = Rect::new(696, 50, 1024, 368);
const XY_ORIGIN: Point = [860.0, 207.0];
const XY_PIXELS_PER_M: f64 = 5000.0;
const MESH_PIXELS_PER_M: f64 = 660.0;
const MESH_CENTER: Point = [
    (MESH.min[0] + MESH.max[0]) as f64 / 2.0,
    (MESH.min[1] + MESH.max[1]) as f64 / 2.0,
];
const MESH_SAMPLES: i32 = 2;
const MESH_WORK_BUDGET: usize = 48_000_000;
const MAX_COORDINATE_M: f32 = 1_000_000.0;

type Color = [u8; 3];
type Point = [f64; 2];
type Vector = [f64; 3];

const PANEL: Color = [16, 24, 34];
const BORDER: Color = [43, 56, 72];
const GRID: Color = [33, 46, 61];
const AXIS: Color = [61, 79, 98];
const LABEL: Color = [149, 171, 191];
const CURVE: Color = [100, 230, 224];
const CONTROL: Color = [255, 192, 111];

pub(super) fn png(scene: &RenderScene<'_>) -> Result<Vec<u8>, String> {
    let image = draw(scene)?;
    Ok(encode_png(&image.pixels))
}

fn draw(scene: &RenderScene<'_>) -> Result<Image, String> {
    validate_projection(scene)?;
    let mut image = Image::new();
    image.panel(MESH, "MESH");
    image.panel(SECTION, "SECTION XY");
    let camera = Projection::new(scene.camera);
    draw_mesh_grid(&mut image, &camera);
    let mut raster = MeshRaster::new();
    raster.draw_meshes(scene, &camera)?;
    raster.draw_trails(scene, &camera)?;
    raster.composite(&mut image);
    draw_section_grid(&mut image);
    if let Some(section) = scene.section {
        draw_section(&mut image, section);
    }
    Ok(image)
}

fn validate_projection(scene: &RenderScene<'_>) -> Result<(), String> {
    let mesh = scene
        .hands
        .iter()
        .filter(|hand| hand.pose.visible)
        .flat_map(|hand| &hand.meshes)
        .flat_map(|mesh| mesh.mesh.positions_m.iter().flatten());
    let section = scene.section.iter().flat_map(|section| {
        section
            .points_m
            .iter()
            .chain(section.handles.iter().map(|handle| &handle.position_m))
            .flatten()
    });
    // Limit the magnitude before projecting so opposing endpoints can be
    // intersected with the viewport without losing subpixel precision.
    if mesh
        .chain(section)
        .any(|coordinate| !(-MAX_COORDINATE_M..=MAX_COORDINATE_M).contains(coordinate))
    {
        return Err("Studio preview requires geometry coordinates within ±1,000,000 m".into());
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Rect {
    min: [i32; 2],
    max: [i32; 2],
}

impl Rect {
    const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            min: [left, top],
            max: [right, bottom],
        }
    }

    fn span(self, axis: usize, start: f64, end: f64) -> std::ops::Range<i32> {
        let clip = |edge: f64| ((edge - 0.5).ceil() as i32).clamp(self.min[axis], self.max[axis]);
        clip(start)..clip(end)
    }

    fn scaled(self, scale: i32) -> Self {
        Self {
            min: self.min.map(|value| value * scale),
            max: self.max.map(|value| value * scale),
        }
    }

    fn width(self) -> usize {
        (self.max[0] - self.min[0]) as usize
    }

    fn height(self) -> usize {
        (self.max[1] - self.min[1]) as usize
    }

    fn index(self, x: i32, y: i32) -> usize {
        (y - self.min[1]) as usize * self.width() + (x - self.min[0]) as usize
    }
}

struct Image {
    pixels: Vec<Color>,
}

impl Image {
    fn new() -> Self {
        Self {
            pixels: vec![[8, 13, 19]; WIDTH * HEIGHT],
        }
    }

    fn pixel(&mut self, x: i32, y: i32) -> &mut Color {
        &mut self.pixels[y as usize * WIDTH + x as usize]
    }

    fn fill(&mut self, rect: Rect, color: Color) {
        for y in rect.min[1]..rect.max[1] {
            let start = y as usize * WIDTH + rect.min[0] as usize;
            self.pixels[start..start + rect.width()].fill(color);
        }
    }

    fn panel(&mut self, rect: Rect, title: &str) {
        let [left, top] = rect.min;
        let [right, bottom] = rect.max;
        self.fill(Rect::new(left - 1, top - 34, right + 1, bottom + 1), BORDER);
        self.fill(Rect::new(left, top - 33, right, top - 1), [21, 31, 43]);
        self.fill(rect, PANEL);
        self.label(left + 15, top - 23, 2, title, LABEL);
    }

    fn label(&mut self, left: i32, top: i32, scale: i32, label: &str, color: Color) {
        for (character, byte) in label.bytes().enumerate() {
            let glyph = match byte {
                b'C' => [
                    0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
                ],
                b'E' => [
                    0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
                ],
                b'H' => [
                    0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
                ],
                b'I' => [
                    0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
                ],
                b'M' => [
                    0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001,
                ],
                b'N' => [
                    0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
                ],
                b'O' => [
                    0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
                ],
                b'S' => [
                    0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
                ],
                b'T' => [
                    0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
                ],
                b'X' => [
                    0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
                ],
                b'Y' => [
                    0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
                ],
                b'Z' => [
                    0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
                ],
                _ => continue,
            };
            for (row, pattern) in glyph.into_iter().enumerate() {
                for column in 0..5 {
                    if pattern & (0b10000 >> column) != 0 {
                        let x = left + (character as i32 * 6 + column) * scale;
                        let y = top + row as i32 * scale;
                        self.fill(Rect::new(x, y, x + scale, y + scale), color);
                    }
                }
            }
        }
    }

    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f64) {
        let coverage = coverage.clamp(0.0, 1.0);
        let pixel = self.pixel(x, y);
        for (channel, foreground) in pixel.iter_mut().zip(color) {
            *channel = (f64::from(*channel) * (1.0 - coverage) + f64::from(foreground) * coverage)
                .round() as u8;
        }
    }

    fn stroke(&mut self, rect: Rect, a: Point, b: Point, width: f64, color: Color, dashed: bool) {
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        let length = dx.hypot(dy);
        if length == 0.0 {
            self.marker(rect, a, width * 0.5, color, false);
            return;
        }
        let major = usize::from(dy.abs() > dx.abs());
        let minor = 1 - major;
        let direction = [dx / length, dy / length];
        let slope = (b[minor] - a[minor]) / (b[major] - a[major]);
        let radius = width * 0.5 + 0.5;
        let start = a[major].min(b[major]);
        let end = a[major].max(b[major]);
        for major_px in rect.span(major, start - radius, end + radius) {
            let major_center = f64::from(major_px) + 0.5;
            let at = major_center.clamp(start, end);
            let minor_at = slope.mul_add(at - a[major], a[minor]);
            let span = radius * std::f64::consts::SQRT_2;
            for minor_px in rect.span(minor, minor_at - span, minor_at + span) {
                let [x, y] = if major == 0 {
                    [major_px, minor_px]
                } else {
                    [minor_px, major_px]
                };
                let point = [f64::from(x) + 0.5, f64::from(y) + 0.5];
                let from_a = [point[0] - a[0], point[1] - a[1]];
                let along =
                    (from_a[0] * direction[0] + from_a[1] * direction[1]).clamp(0.0, length);
                let distance = if along == 0.0 {
                    from_a[0].hypot(from_a[1])
                } else if along == length {
                    (point[0] - b[0]).hypot(point[1] - b[1])
                } else {
                    (point[minor] - minor_at).abs() * direction[major].abs()
                };
                if distance < radius && (!dashed || along % 12.0 < 7.0) {
                    self.blend(x, y, color, radius - distance);
                }
            }
        }
    }

    fn marker(&mut self, rect: Rect, point: Point, size: f64, color: Color, diamond: bool) {
        let [cx, cy] = point;
        let extent = size + 0.8;
        for y in rect.span(1, cy - extent, cy + extent) {
            for x in rect.span(0, cx - extent, cx + extent) {
                let dx = (f64::from(x) + 0.5 - cx).abs();
                let dy = (f64::from(y) + 0.5 - cy).abs();
                let distance = if diamond {
                    (dx + dy - size) / std::f64::consts::SQRT_2
                } else {
                    dx.hypot(dy) - size
                };
                if distance < 0.5 {
                    self.blend(x, y, color, 0.5 - distance);
                }
            }
        }
    }
}

struct Projection {
    right: Vector,
    up: Vector,
    toward_viewer: Vector,
    target: Vector,
    scale: f64,
}

impl Projection {
    fn new(camera: Camera) -> Self {
        // Orthographic orbit: the target projects to the panel center and
        // distance controls scale. Larger depth is closer to the viewer.
        let (sy, cy) = camera.yaw_deg.to_radians().sin_cos();
        let (sp, cp) = camera.pitch_deg.to_radians().sin_cos();
        let (sr, cr) = camera.roll_deg.to_radians().sin_cos();
        let right = [-sy, 0.0, cy];
        let up = [sp * cy, cp, sp * sy];
        Self {
            right: std::array::from_fn(|i| cr * right[i] + sr * up[i]),
            up: std::array::from_fn(|i| cr * up[i] - sr * right[i]),
            toward_viewer: [-cp * cy, sp, -cp * sy],
            target: camera.target_m,
            scale: MESH_PIXELS_PER_M / camera.distance_m,
        }
    }

    fn project(&self, world: Vector) -> Vector {
        let relative = std::array::from_fn(|i| world[i] - self.target[i]);
        [
            MESH_CENTER[0] + self.scale * dot(self.right, relative),
            MESH_CENTER[1] - self.scale * dot(self.up, relative),
            self.scale * dot(self.toward_viewer, relative),
        ]
    }

    fn xy(&self, world: Vector) -> Point {
        let [x, y, _] = self.project(world);
        [x, y]
    }
}

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn srgb_to_linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f64) -> f64 {
    if value <= 0.0031308 {
        12.92 * value
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Composites premultiplied trail color over an opaque base and returns sRGB.
fn composite_trail(base: Color, color: Vector, alpha: f64) -> Color {
    std::array::from_fn(|channel| {
        let linear =
            srgb_to_linear(f64::from(base[channel]) / 255.0) * (1.0 - alpha) + color[channel];
        (linear_to_srgb(linear).clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

fn draw_mesh_grid(image: &mut Image, camera: &Projection) {
    for index in -4..=4 {
        let x = f64::from(index) * 0.05;
        let color = if index == 0 { AXIS } else { GRID };
        image.stroke(
            MESH,
            camera.xy([x, 0.0, -0.2]),
            camera.xy([x, 0.0, 0.8]),
            1.0,
            color,
            false,
        );
    }
    for index in -4..=16 {
        let z = f64::from(index) * 0.05;
        let color = if index == 0 { AXIS } else { GRID };
        image.stroke(
            MESH,
            camera.xy([-0.2, 0.0, z]),
            camera.xy([0.2, 0.0, z]),
            1.0,
            color,
            false,
        );
    }

    let origin = [59.0, 333.0];
    for (position, label) in [
        ([0.043, 0.0, 0.0], "X"),
        ([0.0, 0.043, 0.0], "Y"),
        ([0.0, 0.0, 0.043], "Z"),
    ] {
        let x = origin[0] + dot(camera.right, position) * MESH_PIXELS_PER_M;
        let y = origin[1] - dot(camera.up, position) * MESH_PIXELS_PER_M;
        image.stroke(MESH, origin, [x, y], 1.3, LABEL, false);
        let label_x = if label == "X" {
            x as i32 - 8
        } else {
            x as i32 + 4
        };
        image.label(label_x, y as i32 - 5, 1, label, LABEL);
    }
}

fn section_project([x, y]: [f32; 2]) -> Point {
    [
        XY_ORIGIN[0] + f64::from(x) * XY_PIXELS_PER_M,
        XY_ORIGIN[1] - f64::from(y) * XY_PIXELS_PER_M,
    ]
}

fn draw_section_grid(image: &mut Image) {
    let [cx, cy] = XY_ORIGIN;
    let [left, top] = SECTION.min.map(f64::from);
    let [right, bottom] = SECTION.max.map(f64::from);
    for index in -3..=3 {
        let shift = f64::from(index) * XY_PIXELS_PER_M * 0.01;
        let color = if index == 0 { AXIS } else { GRID };
        image.stroke(
            SECTION,
            [cx + shift, top],
            [cx + shift, bottom],
            1.0,
            color,
            false,
        );
        image.stroke(
            SECTION,
            [left, cy + shift],
            [right, cy + shift],
            1.0,
            color,
            false,
        );
    }
    image.label(1007, 213, 1, "X", LABEL);
    image.label(868, 61, 1, "Y", LABEL);
}

fn draw_section(image: &mut Image, section: &SceneSection) {
    let mut points: Vec<_> = section
        .points_m
        .iter()
        .copied()
        .map(section_project)
        .collect();
    if section.closed && points.len() >= 3 {
        points.push(points[0]);
        fill_section(image, &points);
    }

    let mut previous = None;
    for handles in section.handles.chunk_by(|a, b| a.step == b.step) {
        let role = |name| {
            handles
                .iter()
                .find(|handle| handle.role == name)
                .map(|handle| section_project(handle.position_m))
        };
        let end = role("end").or_else(|| role("start"));
        for (control, anchor) in [(role("control1"), previous), (role("control2"), end)] {
            if let (Some(control), Some(anchor)) = (control, anchor) {
                image.stroke(SECTION, anchor, control, 1.3, [191, 138, 82], true);
            }
        }
        previous = end.or(previous);
    }
    for pair in points.windows(2) {
        image.stroke(SECTION, pair[0], pair[1], 2.4, CURVE, false);
    }
    for handle in &section.handles {
        let point = section_project(handle.position_m);
        let control = matches!(handle.role.as_str(), "control1" | "control2");
        let (radius, color) = if control {
            (6.0, CONTROL)
        } else {
            (4.0, CURVE)
        };
        image.marker(SECTION, point, radius + 2.0, PANEL, control);
        image.marker(SECTION, point, radius, color, control);
    }
}

fn fill_section(image: &mut Image, points: &[Point]) {
    // The even-odd fill uses the sampled path, with a half-open scanline rule
    // at vertices so a closing edge never toggles the same boundary twice.
    let min = points
        .iter()
        .map(|point| point[1])
        .fold(f64::INFINITY, f64::min);
    let max = points
        .iter()
        .map(|point| point[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let mut crossings = Vec::with_capacity(points.len());
    for y in SECTION.span(1, min, max) {
        let center = f64::from(y) + 0.5;
        crossings.clear();
        crossings.extend(
            points
                .windows(2)
                .filter_map(|pair| edge_x(pair[0], pair[1], center)),
        );
        crossings.sort_unstable_by(f64::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            for x in SECTION.span(0, pair[0], pair[1]) {
                image.blend(x, y, CURVE, 0.13);
            }
        }
    }
}

fn edge_x(a: Point, b: Point, y: f64) -> Option<f64> {
    let (start, end) = if a[1] <= b[1] { (a, b) } else { (b, a) };
    if y < start[1] || y >= end[1] {
        return None;
    }
    let fraction = (y - start[1]) / (end[1] - start[1]);
    Some((end[0] - start[0]).mul_add(fraction, start[0]))
}

#[derive(Clone, Copy)]
struct Sample {
    depth: f64,
    color: Color,
}

struct MeshRaster {
    rect: Rect,
    samples: Vec<Sample>,
    /// Premultiplied Linear RGB accumulated by trail fragments in front of the mesh.
    trail_color: Vec<Vector>,
    /// Coverage accumulated by alpha-blended trail fragments.
    trail_alpha: Vec<f64>,
    remaining: usize,
}

impl MeshRaster {
    fn new() -> Self {
        let rect = MESH.scaled(MESH_SAMPLES);
        Self {
            rect,
            samples: vec![
                Sample {
                    depth: f64::NEG_INFINITY,
                    color: [0; 3]
                };
                rect.width() * rect.height()
            ],
            trail_color: vec![[0.0; 3]; rect.width() * rect.height()],
            trail_alpha: vec![0.0; rect.width() * rect.height()],
            remaining: MESH_WORK_BUDGET,
        }
    }

    fn spend(&mut self, work: usize) -> Result<(), String> {
        self.remaining = self
            .remaining
            .checked_sub(work)
            .ok_or("Studio preview exceeds the mesh rendering budget")?;
        Ok(())
    }

    fn draw_meshes(&mut self, scene: &RenderScene<'_>, camera: &Projection) -> Result<(), String> {
        let visible = scene
            .hands
            .iter()
            .filter(|hand| hand.pose.visible && !hand.meshes.is_empty());
        for hand in visible {
            let rotation = Rotation::new(hand.pose.rotation_deg);
            for part in &hand.meshes {
                let mesh = part.mesh;
                let color = part.color_srgb();
                self.spend(mesh.positions_m.len())?;
                let vertices: Vec<_> = mesh
                    .positions_m
                    .iter()
                    .map(|&position| {
                        let local = rotation.apply(position.map(f64::from));
                        let world = std::array::from_fn(|i| local[i] + hand.pose.position_m[i]);
                        camera.project(world)
                    })
                    .collect();
                let (triangles, remainder) = mesh.indices.as_chunks::<3>();
                if !remainder.is_empty() {
                    return Err("Studio mesh indices must describe triangles".into());
                }
                self.spend(triangles.len())?;
                for &[a, b, c] in triangles {
                    let vertex = |index: u32| {
                        vertices
                            .get(index as usize)
                            .copied()
                            .ok_or_else(|| "Studio mesh refers to an invalid vertex".to_owned())
                    };
                    self.triangle([vertex(a)?, vertex(b)?, vertex(c)?], color)?;
                }
            }
        }
        Ok(())
    }

    fn draw_trails(&mut self, scene: &RenderScene<'_>, camera: &Projection) -> Result<(), String> {
        let mut trails: Vec<&RenderTrail> = scene
            .hands
            .iter()
            .filter(|hand| hand.pose.visible)
            .flat_map(|hand| hand.trails.iter())
            .collect();
        trails.sort_by_key(|trail| trail.order);
        for trail in trails {
            let color = |index: usize| -> Vector {
                std::array::from_fn(|channel| {
                    srgb_to_linear(f64::from(trail.colors_srgb[index][channel]) / 255.0)
                        * f64::from(trail.emission)
                })
            };
            match &trail.points {
                TrailPoints::Ribbon { bottom_m, top_m } => {
                    let count = bottom_m
                        .len()
                        .min(top_m.len())
                        .min(trail.intensity.len())
                        .min(trail.colors_srgb.len());
                    for index in 0..count.saturating_sub(1) {
                        let [bottom, next_bottom] = [bottom_m[index], bottom_m[index + 1]]
                            .map(|point| camera.project(point));
                        let [top, next_top] =
                            [top_m[index], top_m[index + 1]].map(|point| camera.project(point));
                        let first = trail.intensity[index];
                        let second = trail.intensity[index + 1];
                        let first_color = color(index);
                        let second_color = color(index + 1);
                        self.trail_triangle(
                            [bottom, top, next_bottom],
                            [first, first, second],
                            [first_color, first_color, second_color],
                            trail.blend,
                        )?;
                        self.trail_triangle(
                            [next_bottom, top, next_top],
                            [second, first, second],
                            [second_color, first_color, second_color],
                            trail.blend,
                        )?;
                    }
                }
                TrailPoints::Line { center_m, width_m } => {
                    let count = center_m
                        .len()
                        .min(trail.intensity.len())
                        .min(trail.colors_srgb.len());
                    if count < 2 {
                        continue;
                    }
                    let mut vertices = Vec::with_capacity(count * 2);
                    for index in 0..count {
                        let point = center_m[index];
                        let before = if index > 0 {
                            center_m[index - 1]
                        } else {
                            point
                        };
                        let after = if index + 1 < count {
                            center_m[index + 1]
                        } else {
                            point
                        };
                        let mut direction = [
                            after[0] - before[0],
                            after[1] - before[1],
                            after[2] - before[2],
                        ];
                        if dot(direction, direction) <= 1e-10 {
                            direction = [0.0, 0.0, 1.0];
                        }
                        let mut side = cross(direction, camera.toward_viewer);
                        if dot(side, side) <= 1e-10 {
                            side = cross(direction, [0.0, 0.0, 1.0]);
                        }
                        if dot(side, side) <= 1e-10 {
                            side = [1.0, 0.0, 0.0];
                        }
                        let scale = width_m * 0.5 / dot(side, side).sqrt();
                        let side = side.map(|component| component * scale);
                        vertices.push(camera.project([
                            point[0] - side[0],
                            point[1] - side[1],
                            point[2] - side[2],
                        ]));
                        vertices.push(camera.project([
                            point[0] + side[0],
                            point[1] + side[1],
                            point[2] + side[2],
                        ]));
                    }
                    for index in 0..count - 1 {
                        let base = index * 2;
                        let [a, b, c] = [vertices[base], vertices[base + 1], vertices[base + 2]];
                        let d = vertices[base + 3];
                        let first = trail.intensity[index];
                        let second = trail.intensity[index + 1];
                        let first_color = color(index);
                        let second_color = color(index + 1);
                        self.trail_triangle(
                            [a, b, c],
                            [first, first, second],
                            [first_color, first_color, second_color],
                            trail.blend,
                        )?;
                        self.trail_triangle(
                            [c, b, d],
                            [second, first, second],
                            [second_color, first_color, second_color],
                            trail.blend,
                        )?;
                    }
                }
            }
        }
        Ok(())
    }

    fn trail_triangle(
        &mut self,
        vertices: [[f64; 3]; 3],
        intensity: [f64; 3],
        colors: [Vector; 3],
        blend: TrailBlend,
    ) -> Result<(), String> {
        let [a, b, c] = vertices.map(|v| v.map(|coordinate| coordinate * f64::from(MESH_SAMPLES)));
        if self
            .rect
            .span(0, a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]))
            .is_empty()
        {
            return Ok(());
        }
        let rows = self
            .rect
            .span(1, a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        if rows.is_empty() {
            return Ok(());
        }
        self.spend(rows.len())?;
        let u: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
        let v: [f64; 3] = std::array::from_fn(|i| c[i] - a[i]);
        let normal = cross(u, v);
        if normal[2] == 0.0 {
            return Ok(());
        }
        let dx = -normal[0] / normal[2];
        let dy = -normal[1] / normal[2];
        let [first, second, third] = intensity;
        let intensity_x = ((second - first) * v[1] - (third - first) * u[1]) / normal[2];
        let intensity_y = (u[0] * (third - first) - v[0] * (second - first)) / normal[2];
        let [first_color, second_color, third_color] = colors;
        let color_x: Vector = std::array::from_fn(|channel| {
            ((second_color[channel] - first_color[channel]) * v[1]
                - (third_color[channel] - first_color[channel]) * u[1])
                / normal[2]
        });
        let color_y: Vector = std::array::from_fn(|channel| {
            (u[0] * (third_color[channel] - first_color[channel])
                - v[0] * (second_color[channel] - first_color[channel]))
                / normal[2]
        });
        let as_point = |[x, y, _]: [f64; 3]| [x, y];
        let edges = [(a, b), (b, c), (c, a)].map(|(a, b)| (as_point(a), as_point(b)));
        for y in rows {
            let center = f64::from(y) + 0.5;
            let mut crossings = edges.iter().filter_map(|&(a, b)| edge_x(a, b, center));
            if let (Some(left), Some(right)) = (crossings.next(), crossings.next()) {
                let pixels = self.rect.span(0, left.min(right), left.max(right));
                self.spend(pixels.len())?;
                for x in pixels {
                    let px = f64::from(x) + 0.5;
                    let depth = dx.mul_add(px - a[0], dy.mul_add(center - a[1], a[2]));
                    let index = self.rect.index(x, y);
                    if !depth.is_finite() || depth <= self.samples[index].depth {
                        continue;
                    }
                    let weight = (first
                        + intensity_x.mul_add(px - a[0], intensity_y * (center - a[1])))
                    .clamp(0.0, 1.0);
                    let color = &mut self.trail_color[index];
                    for channel in 0..3 {
                        let value = first_color[channel]
                            + color_x[channel]
                                .mul_add(px - a[0], color_y[channel] * (center - a[1]));
                        let source = value * weight;
                        color[channel] = match blend {
                            TrailBlend::Additive => color[channel] + source,
                            TrailBlend::Alpha => source + color[channel] * (1.0 - weight),
                        };
                    }
                    if blend == TrailBlend::Alpha {
                        let alpha = &mut self.trail_alpha[index];
                        *alpha = weight + *alpha * (1.0 - weight);
                    }
                }
            }
        }
        Ok(())
    }

    fn triangle(&mut self, vertices: [[f64; 3]; 3], color: Color) -> Result<(), String> {
        let [a, b, c] = vertices.map(|v| v.map(|coordinate| coordinate * f64::from(MESH_SAMPLES)));
        if self
            .rect
            .span(0, a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]))
            .is_empty()
        {
            return Ok(());
        }
        let rows = self
            .rect
            .span(1, a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        if rows.is_empty() {
            return Ok(());
        }
        self.spend(rows.len())?;
        let u: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
        let v: [f64; 3] = std::array::from_fn(|i| c[i] - a[i]);
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if normal[2] == 0.0 {
            return Ok(());
        }
        let light = (-0.32 * normal[0] - 0.45 * normal[1] + 0.82 * normal[2]) * normal[2].signum()
            / normal[0].hypot(normal[1]).hypot(normal[2]);
        let shade = 0.50 + 0.50 * light.max(0.0);
        let color = color.map(|value| (f64::from(value) * shade).round() as u8);
        let as_point = |[x, y, _]: [f64; 3]| [x, y];
        let edges = [(a, b), (b, c), (c, a)].map(|(a, b)| (as_point(a), as_point(b)));
        let dx = -normal[0] / normal[2];
        let dy = -normal[1] / normal[2];
        for y in rows {
            let center = f64::from(y) + 0.5;
            let mut crossings = edges.iter().filter_map(|&(a, b)| edge_x(a, b, center));
            if let (Some(left), Some(right)) = (crossings.next(), crossings.next()) {
                let pixels = self.rect.span(0, left.min(right), left.max(right));
                self.spend(pixels.len())?;
                for x in pixels {
                    let depth =
                        dx.mul_add(f64::from(x) + 0.5 - a[0], dy.mul_add(center - a[1], a[2]));
                    let sample = &mut self.samples[self.rect.index(x, y)];
                    if depth.is_finite() && depth > sample.depth {
                        *sample = Sample { depth, color };
                    }
                }
            }
        }
        Ok(())
    }

    fn composite(&self, image: &mut Image) {
        let count = (MESH_SAMPLES * MESH_SAMPLES) as u16;
        for y in MESH.min[1]..MESH.max[1] {
            for x in MESH.min[0]..MESH.max[0] {
                let target = image.pixel(x, y);
                let mut sum = [0_u16; 3];
                for sub_y in 0..MESH_SAMPLES {
                    for sub_x in 0..MESH_SAMPLES {
                        let index = self
                            .rect
                            .index(x * MESH_SAMPLES + sub_x, y * MESH_SAMPLES + sub_y);
                        let sample = self.samples[index];
                        let base = if sample.depth.is_finite() {
                            sample.color
                        } else {
                            *target
                        };
                        let trail_color = self.trail_color[index];
                        let trail_alpha = self.trail_alpha[index];
                        let color = if trail_color == [0.0; 3] && trail_alpha == 0.0 {
                            base
                        } else {
                            composite_trail(base, trail_color, trail_alpha)
                        };
                        for (channel, value) in sum.iter_mut().zip(color) {
                            *channel += u16::from(value);
                        }
                    }
                }
                *target = sum.map(|value| ((value + count / 2) / count) as u8);
            }
        }
    }
}

fn encode_png(pixels: &[Color]) -> Vec<u8> {
    let mut scanlines = Vec::with_capacity(HEIGHT * (1 + WIDTH * 3));
    for row in pixels.as_chunks::<WIDTH>().0 {
        scanlines.push(0); // PNG filter: None
        scanlines.extend_from_slice(row.as_flattened());
    }

    // A zlib stream of stored DEFLATE blocks requires no platform codec and
    // gives byte-identical output for the same raster.
    let mut zlib = Vec::with_capacity(scanlines.len() + 6 + 5 * scanlines.len().div_ceil(65_535));
    zlib.extend_from_slice(&[0x78, 0x01]);
    let blocks = scanlines.chunks(65_535);
    let last = blocks.len() - 1;
    for (index, block) in blocks.enumerate() {
        let length = block.len() as u16;
        zlib.push(u8::from(index == last));
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for block in scanlines.chunks(5552) {
        for &byte in block {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 57);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut header = [0; 13];
    header[..4].copy_from_slice(&(WIDTH as u32).to_be_bytes());
    header[4..8].copy_from_slice(&(HEIGHT as u32).to_be_bytes());
    header[8..10].copy_from_slice(&[8, 2]); // 8-bit RGB
    png_chunk(&mut png, b"IHDR", &header);
    png_chunk(&mut png, b"IDAT", &zlib);
    png_chunk(&mut png, b"IEND", &[]);
    png
}

fn png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let mut crc = u32::MAX;
    for &byte in kind.iter().chain(data) {
        crc = (crc >> 8) ^ CRC32[((crc as u8) ^ byte) as usize];
    }
    png.extend_from_slice(&(data.len() as u32).to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    png.extend_from_slice(&(!crc).to_be_bytes());
}

const CRC32: [u32; 256] = crc_table();

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < table.len() {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                0xedb8_8320 ^ (crc >> 1)
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_engine::Session;

    const ETCHED: &str = include_str!("../../../examples/etched-saber.scriptsaber");

    fn session(source: &str, stop: usize) -> Session {
        let mut session = Session::new("test.scriptsaber", source).unwrap();
        session.step(Some(stop), |_| Ok(())).unwrap();
        session
    }

    fn pixel_at(image: &Image, [x, y]: Point) -> Color {
        image.pixels[y as usize * WIDTH + x as usize]
    }

    #[test]
    fn etched_open_section_draws_the_sampled_curve_and_moves_the_real_control() {
        let document = session(ETCHED, 4);
        let scene = document.render_scene();
        let before = draw(&scene).unwrap();
        let changed = ETCHED.replacen("control1 = (-15mm", "control1 = (-12mm", 1);
        let after = draw(&session(&changed, 4).render_scene()).unwrap();
        let empty = draw(&session(ETCHED, 0).render_scene()).unwrap();

        let section = scene.section.unwrap();
        let middle = section_project(section.points_m[section.points_m.len() / 2]);
        assert_eq!(pixel_at(&before, middle), CURVE);
        assert_eq!(pixel_at(&before, XY_ORIGIN), pixel_at(&empty, XY_ORIGIN));
        let old_control = section_project([-0.015, 0.008]);
        let new_control = section_project([-0.012, 0.008]);
        assert_eq!(pixel_at(&before, old_control), CONTROL);
        assert_ne!(pixel_at(&after, old_control), CONTROL);
        assert_eq!(pixel_at(&after, new_control), CONTROL);
        for row in 0..HEIGHT {
            let start = row * WIDTH;
            let end = start + MESH.max[0] as usize;
            assert_eq!(&before.pixels[start..end], &after.pixels[start..end]);
        }
    }

    #[test]
    fn etched_guide_removal_reveals_the_tapered_blade_in_the_same_projection() {
        let document = session(ETCHED, 13);
        let before_scene = document.render_scene();
        let before = draw(&before_scene).unwrap();
        let after = draw(&session(ETCHED, 14).render_scene()).unwrap();
        let projection = Projection::new(before_scene.camera);
        let y = before_scene.hands[0].pose.position_m[1];
        let origin = projection.xy([0.0, y, 0.05]);
        let tip = projection.xy([0.0, y, 0.66]);
        for point in [origin, tip] {
            let [r, g, b] = pixel_at(&before, point);
            assert!(r > g && r > b, "left-hand guide pixel was {r}, {g}, {b}");
        }
        let [r, g, b] = pixel_at(&after, origin);
        assert!(r < g && g < b, "steel blade pixel was {r}, {g}, {b}");
        assert_ne!(pixel_at(&before, tip), pixel_at(&after, tip));
    }

    #[test]
    fn oversized_geometry_reports_projection_error_instead_of_writing_a_blank_png() {
        let path = "blade {
            let section = path2(-100000000000000000m, -100000000000000000m)
                .lineTo(100000000000000000m, 100000000000000000m)
                .lineTo(-100000000000000000m, 100000000000000000m).close()
            let body = box(10mm, 10mm, 10mm)
        }";
        let mesh = "blade { let body = box(10m, 10m, 10m).move(z = 2000000m) }";
        for source in [path, mesh] {
            let document = session(source, 2);
            assert_eq!(
                png(&document.render_scene()).unwrap_err(),
                "Studio preview requires geometry coordinates within ±1,000,000 m"
            );
        }
    }

    #[test]
    fn offscreen_section_endpoints_preserve_the_clipped_crossing_inside_the_view() {
        let source = "blade {
            let section = path2(-1000000m, -1000000m)
                .lineTo(1000000m, 1000000m).lineTo(-1000000m, 1000000m).close()
            let body = box(10mm, 10mm, 10mm)
        }";
        let image = draw(&session(source, 2).render_scene()).unwrap();
        let [x, y] = XY_ORIGIN;
        assert_eq!(pixel_at(&image, [x + 20.0, y - 21.0]), CURVE);
        assert_eq!(pixel_at(&image, [x - 21.0, y + 20.0]), CURVE);
    }

    #[test]
    fn camera_target_stays_centered_when_orbiting_in_yaw_and_pitch() {
        let target = [3.0, -2.0, 1.0];
        let camera = Projection::new(Camera {
            target_m: target,
            yaw_deg: 90.0,
            pitch_deg: 30.0,
            roll_deg: 0.0,
            distance_m: 2.0,
        });
        assert_eq!(
            camera.project(target),
            [MESH_CENTER[0], MESH_CENTER[1], 0.0]
        );
        let [x, y, depth] = camera.project([4.0, -1.0, 0.0]);
        assert!((x - (MESH_CENTER[0] - 330.0)).abs() < 1e-9);
        assert!((y - (MESH_CENTER[1] - 330.0 * (3.0_f64.sqrt() - 1.0) / 2.0)).abs() < 1e-9);
        assert!((depth - 330.0 * (3.0_f64.sqrt() + 1.0) / 2.0).abs() < 1e-9);
    }

    #[test]
    fn saber_euler_rotation_applies_local_x_then_y_then_z() {
        let rotated = Rotation::new([90.0, 90.0, 90.0]).apply([1.0, 2.0, 3.0]);
        assert!(
            rotated
                .into_iter()
                .zip([3.0, 2.0, -1.0])
                .all(|(actual, expected)| (actual - expected).abs() < 1e-9),
            "rotated point was {rotated:?}"
        );
    }

    #[test]
    fn the_mesh_budget_counts_scanline_work_before_pixel_coverage() {
        let mut raster = MeshRaster::new();
        raster.remaining = 10;
        let offscreen = [[-10.0, 50.0, 0.0], [-4.0, 50.0, 0.0], [-7.0, 350.0, 0.0]];
        raster.triangle(offscreen, CURVE).unwrap();
        assert_eq!(raster.remaining, 10);
        let crossing = offscreen.map(|[x, y, z]| [x + 50.0, y, z]);
        assert_eq!(
            raster.triangle(crossing, CURVE).unwrap_err(),
            "Studio preview exceeds the mesh rendering budget"
        );
    }

    #[test]
    fn overlapping_triangles_use_depth_and_clip_to_the_mesh_panel() {
        let near = [
            [-2000.0, 20.0, 2.0],
            [2000.0, 20.0, 2.0],
            [300.0, 800.0, 2.0],
        ];
        let far = near.map(|[x, y, _]| [x, y, 1.0]);
        let render = |reverse| {
            let mut raster = MeshRaster::new();
            let mut parts = [(near, CURVE), (far, CONTROL)];
            if reverse {
                parts.reverse();
            }
            for (triangle, color) in parts {
                raster.triangle(triangle, color).unwrap();
            }
            let mut image = Image::new();
            raster.composite(&mut image);
            image
        };
        let image = render(false);
        assert_eq!(image.pixels, render(true).pixels);
        let [r, g, b] = pixel_at(&image, [200.0, 60.0]);
        assert!(g > r && b > r);
        assert_eq!(pixel_at(&image, [200.0, 49.0]), [8, 13, 19]);
        assert_eq!(pixel_at(&image, [680.0, 60.0]), [8, 13, 19]);
    }
}
