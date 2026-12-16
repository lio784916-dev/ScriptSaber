use scriptsaber_abi::PreviewScene;
use scriptsaber_authoring::{
    SaberView, Swing,
    content::{ContentPaint, HANDS, trail_paint},
};
use std::sync::{Arc, Weak};

use scriptsaber_abi::{PREVIEW_BOTH, PREVIEW_LEFT, PREVIEW_RIGHT, PreviewGridLine};
use scriptsaber_model::{FrameHand, FramePaint};
use scriptsaber_ui::{painter::Rect, theme::THEME};

use crate::{
    PreviewMesh, PreviewTrail,
    render_data::SaberContent,
    render_data::rgb,
    scene::{AxialDrag, Bounds, OrbitFit, PreviewFit, grid_lines},
};

#[derive(Default)]
pub struct PlacedPreview {
    pub scene: PreviewScene,
    pub meshes: Vec<PreviewMesh>,
    pub trails: Vec<PreviewTrail>,
    pub saber_visible: bool,
    pub grid: Vec<PreviewGridLine>,
    pub particle_poses: [Option<(scriptsaber_abi::TrailFrame, f32)>; 2],
    bounds: SweepBounds,
    fit: PreviewFit,
}

// Recover the forward quaternion from the inverse rows, choosing the largest
// component so half-turns remain well conditioned.
fn placement_rotation(inverse: scriptsaber_abi::PreviewRigidTransform) -> [f32; 4] {
    let m = [inverse.row_x, inverse.row_y, inverse.row_z];
    let [a, b, c] = [m[0][0], m[1][1], m[2][2]];
    let mut q = [
        1. + a - b - c,
        1. - a + b - c,
        1. - a - b + c,
        1. + a + b + c,
    ];
    let i = (0..4).max_by(|&i, &j| q[i].total_cmp(&q[j])).unwrap();
    if i == 3 {
        for (j, component) in q[..3].iter_mut().enumerate() {
            let k = (j + 1) % 3;
            let l = (j + 2) % 3;
            *component = m[k][l] - m[l][k];
        }
    } else {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        q[j] = m[i][j] + m[j][i];
        q[k] = m[i][k] + m[k][i];
        q[3] = m[j][k] - m[k][j];
    }
    let scale = 0.5 / q[i].sqrt();
    q.map(|x| x * scale)
}

pub enum Display {
    Viewer,
    Studio { visible: bool },
    Material { radius_m: f32 },
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HandSelection {
    #[default]
    Both = PREVIEW_BOTH,
    Right = PREVIEW_RIGHT,
    Left = PREVIEW_LEFT,
}

impl HandSelection {
    pub fn next(self) -> Self {
        match self {
            Self::Both => Self::Right,
            Self::Right => Self::Left,
            Self::Left => Self::Both,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Right => "right",
            Self::Left => "left",
        }
    }

    pub fn focus_hand(self) -> FrameHand {
        match self {
            Self::Left => FrameHand::Left,
            Self::Both | Self::Right => FrameHand::Right,
        }
    }

    fn shows(self, hand: FrameHand) -> bool {
        self == Self::Both || hand == self.focus_hand()
    }
}

pub struct PreviewSurface {
    pub clip: Rect,
    pub player_colors: [[u8; 3]; 2],
    pub world: bool,
}

pub struct Placement<'a> {
    pub display: Display,
    pub hands: [SaberView; 2],
    pub hand: HandSelection,
    pub swing: Swing,
    pub axial_drag: &'a AxialDrag,
    pub surface: PreviewSurface,
    pub blade_length: f64,
    pub fit_trails: bool,
    pub focus: &'a Focus,
    pub isolate: bool,
    pub highlight: Option<&'a str>,
}

impl PlacedPreview {
    pub fn orbit_fit(&self) -> Option<OrbitFit> {
        self.fit.orbit()
    }

    pub fn rebuild<E>(
        &mut self,
        content: &Arc<SaberContent>,
        placement: Placement<'_>,
        mut evaluate: impl FnMut(FrameHand, f32) -> Result<Vec<ContentPaint>, E>,
    ) -> Option<E> {
        let Placement {
            display,
            mut hands,
            hand: selection,
            swing,
            axial_drag,
            surface:
                PreviewSurface {
                    clip,
                    player_colors,
                    world: world_preview,
                },
            blade_length,
            fit_trails,
            focus,
            isolate,
            highlight,
        } = placement;
        let material = match display {
            Display::Material { radius_m } => Some(Bounds::centered(radius_m)),
            _ => None,
        };
        let focused = *focus != Focus::All;
        let visible = clip.has_area() && !matches!(display, Display::Studio { visible: false });
        self.saber_visible = visible && material.is_none();
        let model = visible && world_preview && material.is_none();
        let still = AxialDrag::default();
        let axial_drag = if world_preview && material.is_some() {
            &still
        } else {
            axial_drag
        };
        let focus_hand = selection.focus_hand();
        if material.is_none() {
            for hand in HANDS {
                hands[hand as usize].visible &=
                    selection.shows(hand) && (!focused || hand == focus_hand);
            }
        }
        let mut bounds = match material {
            Some(bounds) => bounds,
            None if focused && (!model || isolate) => Bounds::default(),
            None => self.bounds.get(content, hands, blade_length)[usize::from(fit_trails)],
        };
        self.grid.clear();
        if material.is_none() && !focused && !isolate {
            self.grid.extend(grid_lines(hands, clip));
            bounds.include_grid(&self.grid, selection != HandSelection::Both);
            if !visible {
                self.grid.clear();
            }
        }
        let mut ribbons = Vec::new();
        let mut frame_error = None;
        self.meshes.clear();
        self.trails.clear();
        self.particle_poses = [None; 2];
        let poses = hands.map(|saber| swing.pose(saber, blade_length));
        for hand in HANDS {
            let index = hand as usize;
            let pose = poses[index];
            if !pose.visible {
                continue;
            }
            let paints = evaluate(hand, pose.speed_mps).unwrap_or_else(|error| {
                frame_error = Some(error);
                Vec::new()
            });
            let rotation = axial_drag.rotation(pose);
            // Rows of Rᵀ and -Rᵀt undo only placement, preserving the left-hand mirror.
            let inverse_row = |basis| {
                let [x, y, z] = rotation.apply(basis);
                let [a, b, c] = pose.position_m;
                [x, y, z, -(x * a + y * b + z * c)].map(|v| v as f32)
            };
            let inverse = scriptsaber_abi::PreviewRigidTransform {
                row_x: inverse_row([1.0, 0.0, 0.0]),
                row_y: inverse_row([0.0, 1.0, 0.0]),
                row_z: inverse_row([0.0, 0.0, 1.0]),
            };
            if self.saber_visible && !isolate {
                self.particle_poses[index] = Some((
                    scriptsaber_abi::TrailFrame {
                        time: 0.,
                        bottom: pose.position_m.map(|x| x as f32),
                        rotation: placement_rotation(inverse),
                    },
                    pose.speed_mps,
                ));
            }
            let place = |point: [f64; 3]| {
                let point = rotation.apply(point);
                std::array::from_fn(|axis| point[axis] + pose.position_m[axis])
            };
            for (index_in_hand, source) in content.meshes(hand).iter().enumerate() {
                if focused {
                    let mut points = focus_points(
                        focus,
                        &source.name,
                        |index| source.vertices[index].position,
                        source.vertices.len(),
                        &source.indices,
                    )
                    .peekable();
                    if isolate && points.peek().is_none() {
                        continue;
                    }
                    if !model {
                        for point in points {
                            bounds.include_point(place(point));
                        }
                    } else if isolate {
                        // A Z slab selects whole meshes for display, including vertices outside the slab.
                        bounds.include_body(
                            hands[index],
                            source.vertices.iter().map(|vertex| vertex.position),
                        );
                    }
                }
                let mut mesh = source.clone();
                mesh.inverse = inverse;
                for vertex in &mut mesh.vertices {
                    vertex.position = place(vertex.position.map(f64::from)).map(|v| v as f32);
                    vertex.normal = rotation
                        .apply(vertex.normal.map(f64::from))
                        .map(|v| v as f32);
                }
                let mut color = if mesh.material.color_source == scriptsaber_abi::COLOR_FIXED {
                    mesh.material.color
                } else {
                    rgb(player_colors[index])
                };
                if let Some((_, _, FramePaint::Solid(paint))) =
                    paints.iter().rfind(|&&(target, index, _)| {
                        target == scriptsaber_abi::PAINT_MESH && index as usize == index_in_hand
                    })
                {
                    color = rgb(*paint);
                }
                if highlight == Some(mesh.name.as_str()) {
                    let base = color.to_le_bytes();
                    let accent = THEME.palette.accent.to_le_bytes();
                    color = rgb(std::array::from_fn(|axis| {
                        u8::midpoint(base[axis], accent[axis])
                    }));
                }
                mesh.info.color = color;
                mesh.material.color = color;
                mesh.material.color_source = scriptsaber_abi::COLOR_FIXED;
                self.meshes.push(mesh);
            }
            if let Swing::Playing(cycle) = swing
                && !isolate
                && (!matches!(display, Display::Viewer) || visible)
            {
                ribbons.extend(content.trails.iter().enumerate().filter_map(
                    |(trail_index, trail)| {
                        let paint = trail_paint(&paints, trail_index as u32);
                        trail.ribbon(
                            cycle,
                            hands[index],
                            blade_length,
                            player_colors[index],
                            paint.as_ref(),
                        )
                    },
                ));
            }
        }
        let (mut scene, depth) = self.fit.update(bounds, clip).view(axial_drag, model);
        let eye = depth.eye;
        // The VR exhibit is positioned in the menu after this call and sorts against its own camera.
        if !model {
            let distance = |ribbon: &scriptsaber_authoring::RenderTrail| {
                ribbon
                    .center()
                    .into_iter()
                    .zip(eye)
                    .map(|(x, y)| (x - y).powi(2))
                    .sum::<f64>()
            };
            ribbons.sort_by_cached_key(|r| std::cmp::Reverse(distance(r).to_bits()));
        }
        self.trails.extend(
            ribbons
                .iter()
                .map(|ribbon| PreviewTrail::from_ribbon(ribbon, eye, model)),
        );
        let points = self
            .meshes
            .iter()
            .flat_map(|mesh| mesh.vertices.iter().map(|vertex| vertex.position))
            .chain(
                self.trails
                    .iter()
                    .flat_map(|trail| trail.vertices.iter().map(|vertex| vertex.position)),
            )
            .chain(self.grid.iter().flat_map(|line| [line.start_m, line.end_m]));
        depth.clip(&mut scene, points);
        scene.visible = u32::from(visible);
        scene.studio = u32::from(!matches!(display, Display::Viewer));
        scene.speed_mps = poses[focus_hand as usize].speed_mps;
        scene.mesh_count = self.meshes.len() as u32;
        scene.trail_count = self.trails.len() as u32;
        scene.grid_count = self.grid.len() as u32;
        scene.hand = selection as u32;
        self.scene = scene;
        frame_error
    }
}

#[derive(Default)]
struct SweepBounds {
    content: Weak<SaberContent>,
    hands: Option<[SaberView; 2]>,
    blade_length: f64,
    bounds: [Bounds; 2],
}

impl SweepBounds {
    fn get(
        &mut self,
        content: &Arc<SaberContent>,
        hands: [SaberView; 2],
        blade_length: f64,
    ) -> [Bounds; 2] {
        let hands = hands.map(|pose| SaberView {
            speed_mps: 0.0,
            ..pose
        });
        if self.content.as_ptr() != Arc::as_ptr(content)
            || self.hands != Some(hands)
            || self.blade_length != blade_length
        {
            let mut body = Bounds::default();
            for hand in HANDS {
                let pose = hands[hand as usize];
                if pose.visible {
                    body.include_body(
                        pose,
                        content
                            .meshes(hand)
                            .iter()
                            .flat_map(|mesh| &mesh.vertices)
                            .map(|vertex| vertex.position),
                    );
                }
            }
            let mut with_trails = body;
            for pose in hands.into_iter().filter(|pose| pose.visible) {
                for trail in content
                    .trails
                    .iter()
                    .filter(|trail| trail.definition.visible)
                {
                    with_trails.include_trail(
                        pose,
                        trail.preview_settings(blade_length),
                        trail.definition.width,
                    );
                }
            }
            self.bounds = [body, with_trails];
            self.content = Arc::downgrade(content);
            self.hands = Some(hands);
            self.blade_length = blade_length;
        }
        self.bounds
    }
}

pub fn focus_points<'a>(
    focus: &'a Focus,
    name: &str,
    positions: impl Fn(usize) -> [f32; 3] + Copy + 'a,
    count: usize,
    indices: &'a [u32],
) -> impl Iterator<Item = [f64; 3]> + 'a {
    let range = match focus {
        Focus::Z { range, .. } => Some(*range),
        _ => None,
    };
    let named_match = focus.matches(name);
    let vertices = (0..count).map(positions).filter(move |point| {
        range.map_or(named_match, |[min, max]| (min..=max).contains(&point[2]))
    });
    // Intersect triangle edges with both slab planes so long, unsubdivided faces still frame.
    let intersections = range.into_iter().flat_map(move |range| {
        indices.as_chunks::<3>().0.iter().flat_map(move |triangle| {
            let [a, b, c] = triangle.map(|index| positions(index as usize).map(f64::from));
            [(a, b), (b, c), (c, a)]
                .into_iter()
                .flat_map(move |(a, b)| {
                    range.into_iter().map(f64::from).filter_map(move |z| {
                        if (a[2].min(b[2])..a[2].max(b[2])).contains(&z) {
                            let t = (z - a[2]) / (b[2] - a[2]);
                            Some([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), z])
                        } else {
                            None
                        }
                    })
                })
        })
    });
    vertices
        .map(|point| point.map(f64::from))
        .chain(intersections)
}

#[derive(Clone, Default, PartialEq)]
pub enum Focus {
    #[default]
    All,
    Blade,
    Grip,
    Part(String),
    Z {
        name: String,
        range: [f32; 2],
    },
}

impl Focus {
    pub fn name(&self) -> &str {
        match self {
            Self::All => "all",
            Self::Blade => "blade",
            Self::Grip => "grip",
            Self::Part(name) | Self::Z { name, .. } => name,
        }
    }

    pub fn matches(&self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Blade => name.starts_with("blade."),
            Self::Grip => name.starts_with("grip."),
            Self::Part(target) => target == name,
            Self::Z { .. } => false,
        }
    }
}
