use std::sync::{Arc, OnceLock, Weak};

use scriptsaber_core::{
    BladeColor, Mesh, MeshKind, PartialGeometry, SceneMaterial, SceneMesh, build_sphere,
};

use super::DisplayMode;
use crate::{
    MeshInfo, MeshVertex, PreviewMesh, PreviewScene, PreviewTrail,
    ai::Focus,
    authoring::{SaberView, Session, Swing, blade_length, preview_trail_settings},
    render_data::rgb,
    scene::{AxialDrag, Bounds, PreviewFit, PreviewGrid},
    ui::{Rect, theme::THEME},
};

#[derive(Default)]
pub(super) struct Preview {
    pub scene: PreviewScene,
    pub meshes: Vec<PreviewMesh>,
    pub trails: Vec<PreviewTrail>,
    pub frame_error: Option<String>,
    pub capture: Option<CaptureView>,
    pub highlight: bool,
    geometry: Weak<PartialGeometry>,
    poses: Option<[SaberView; 2]>,
    fit_trails: bool,
    bounds: Bounds,
    fit: PreviewFit,
}

pub(super) struct CaptureView {
    pub mode: DisplayMode,
    pub focus: Focus,
    pub isolated: bool,
}

pub(super) fn focus_points<'a>(
    focus: &'a Focus,
    mesh: &'a SceneMesh,
) -> impl Iterator<Item = [f64; 3]> + 'a {
    let range = match focus {
        Focus::Z { range, .. } => Some(*range),
        _ => None,
    };
    let named_match = focus.matches(&mesh.name);
    let vertices = mesh.positions_m.iter().copied().filter(move |point| {
        range.map_or(named_match, |[min, max]| (min..=max).contains(&point[2]))
    });
    // Intersect triangle edges with both slab planes so long, unsubdivided faces still frame.
    let intersections = range.into_iter().flat_map(move |range| {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(move |triangle| {
                let [a, b, c] =
                    triangle.map(|index| mesh.positions_m[index as usize].map(f64::from));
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

impl Preview {
    pub fn display_mode(&self, session: &Session) -> DisplayMode {
        self.capture
            .as_ref()
            .map_or_else(|| DisplayMode::for_step(session), |capture| capture.mode)
    }

    pub fn rebuild(
        &mut self,
        session: &Session,
        clip: Rect,
        isolate_step: bool,
        axial_drag: &AxialDrag,
        player_colors: [[u8; 3]; 2],
        fit_stopped_trails: bool,
    ) {
        let mode = self.display_mode(session);
        if mode == DisplayMode::Material
            && let Some(material) = session.step_material()
        {
            self.rebuild_material(material, clip, axial_drag, player_colors[1]);
            return;
        }
        let scene = session.render_scene_with_player_colors(player_colors);
        let right = &scene.hands[1];
        let framing = self
            .capture
            .as_ref()
            .filter(|view| view.mode == DisplayMode::Preview);
        let step_focus = if mode == DisplayMode::Preview
            && self.capture.is_none()
            && isolate_step
            && let Some(operation) = session.selected_operation()
            && right.pose.visible
            && right
                .meshes
                .iter()
                .any(|item| item.mesh.name == operation.target.as_ref())
        {
            Some(Focus::Part(operation.target.to_string()))
        } else {
            None
        };
        let focus = framing
            .map(|view| &view.focus)
            .or(step_focus.as_ref())
            .unwrap_or(&Focus::All);
        let camera = axial_drag.camera().fit_override();
        let focused = *focus != Focus::All;
        let isolated = step_focus.is_some() || framing.is_some_and(|view| view.isolated);
        let track_rendered_bounds = focused || camera.is_some();
        let show_hand = |index| !focused || index == 1;
        let mut bounds = if focused {
            let rotation = axial_drag.rotation(right.pose);
            let mut bounds = Bounds::default();
            for point in right
                .meshes
                .iter()
                .flat_map(|item| focus_points(focus, item.mesh))
            {
                let point = rotation.apply(point);
                bounds.include_point(std::array::from_fn(|axis| {
                    point[axis] + right.pose.position_m[axis]
                }));
            }
            bounds
        } else {
            self.update_bounds(session, fit_stopped_trails);
            self.bounds
        };
        if !focused && camera.is_none() {
            let settings = session.view_settings();
            bounds = bounds.with_grid(PreviewGrid::for_hands([settings.left, settings.right]));
        }
        let isolation = if isolated {
            step_focus
                .as_ref()
                .or_else(|| self.capture.as_ref().map(|view| &view.focus))
        } else {
            None
        };
        let mut rendered_bounds = Bounds::default();
        self.meshes.clear();
        self.trails.clear();
        self.frame_error = None;
        let highlight = scene
            .highlight
            .filter(|_| self.highlight)
            .map(|operation| operation.step.target.as_ref());
        let hands = || {
            scene
                .hands
                .iter()
                .enumerate()
                .filter(|(index, hand)| show_hand(*index) && hand.pose.visible)
                .map(|(_, hand)| hand)
        };
        for hand in hands() {
            let rotation = axial_drag.rotation(hand.pose);
            for item in &hand.meshes {
                let mesh = item.mesh;
                if isolation.is_some_and(|focus| focus_points(focus, mesh).next().is_none()) {
                    continue;
                }
                let vertices = mesh
                    .positions_m
                    .iter()
                    .zip(&mesh.normals)
                    .zip(&mesh.uvs)
                    .map(|((&position, &normal), &uv)| {
                        let position = rotation.apply(position.map(f64::from));
                        let position = std::array::from_fn(|axis| {
                            (position[axis] + hand.pose.position_m[axis]) as f32
                        });
                        if track_rendered_bounds {
                            rendered_bounds.include_point(position.map(f64::from));
                        }
                        MeshVertex {
                            position,
                            normal: rotation
                                .apply(normal.map(f64::from))
                                .map(|value| value as f32),
                            uv,
                        }
                    })
                    .collect();
                let part = if mesh.name.starts_with("blade.") {
                    MeshKind::Blade
                } else {
                    MeshKind::Grip
                };
                let mut color = item.color_srgb();
                if highlight == Some(mesh.name.as_str()) {
                    let accent = THEME.palette.accent.to_le_bytes();
                    color = std::array::from_fn(|axis| u8::midpoint(color[axis], accent[axis]));
                }
                let mut material = mesh.material;
                material.color = BladeColor::FixedSrgb(color);
                self.meshes.push(PreviewMesh {
                    name: mesh.name.clone(),
                    info: MeshInfo {
                        vertex_count: mesh.positions_m.len() as u32,
                        index_count: mesh.indices.len() as u32,
                        part: part as u32,
                        color: rgb(color),
                    },
                    material: material.into(),
                    vertices,
                    indices: mesh.indices.clone(),
                });
            }
            if let Some(error) = &hand.frame_error {
                self.frame_error = Some(error.to_string());
            }
        }
        let (eye, up) = axial_drag.camera().basis();
        let mut ribbons: Vec<_> = hands()
            .filter(|_| !isolated)
            .flat_map(|hand| &hand.trails)
            .collect();
        ribbons.sort_by_key(|trail| trail.order);
        self.trails.extend(
            ribbons
                .into_iter()
                .map(|ribbon| PreviewTrail::from_ribbon(ribbon, eye, up)),
        );
        if track_rendered_bounds {
            rendered_bounds.include_preview_trails(&self.trails);
        }
        let mut view = self.fit.view_from(bounds, rendered_bounds, clip, camera);
        view.mesh_count = self.meshes.len() as u32;
        view.visible =
            u32::from(mode == DisplayMode::Preview && clip.width() > 0.0 && clip.height() > 0.0);
        if view.visible == 0 {
            view.grid_y_ticks = [0; 2];
        }
        view.speed_mps = scene.hands[1].pose.speed_mps;
        view.studio = 1;
        view.trail_count = self.trails.len() as u32;
        self.scene = view;
    }

    fn rebuild_material(
        &mut self,
        material: &SceneMaterial,
        clip: Rect,
        axial_drag: &AxialDrag,
        player_color: [u8; 3],
    ) {
        const RADIUS_M: f32 = 0.05;
        static SPHERE: OnceLock<Mesh> = OnceLock::new();
        self.meshes.clear();
        self.trails.clear();
        self.frame_error = None;
        let bounds = Bounds::centered(RADIUS_M);
        let mut view = self
            .fit
            .view_from(bounds, bounds, clip, axial_drag.camera().fit_override());
        view.studio = 1;
        let sphere = SPHERE.get_or_init(|| build_sphere(RADIUS_M));
        let rotation = axial_drag.rotation(SaberView {
            visible: true,
            position_m: [0.0; 3],
            rotation_deg: [0.0; 3],
            speed_mps: 0.0,
        });
        let rotate = |point: [f32; 3]| rotation.apply(point.map(f64::from)).map(|v| v as f32);
        let vertices = sphere
            .positions
            .iter()
            .zip(&sphere.normals)
            .zip(&sphere.uvs)
            .map(|((&position, &normal), &uv)| MeshVertex {
                position: rotate(position),
                normal: rotate(normal),
                uv,
            })
            .collect();
        let color = match material.value.color {
            BladeColor::FixedSrgb(color) => color,
            BladeColor::PlayerColor => player_color,
        };
        let mut mesh_material = material.value;
        mesh_material.color = BladeColor::FixedSrgb(color);
        self.meshes.push(PreviewMesh {
            name: material.name.to_string(),
            info: MeshInfo {
                vertex_count: sphere.positions.len() as u32,
                index_count: sphere.indices.len() as u32,
                part: MeshKind::Blade as u32,
                color: rgb(color),
            },
            material: mesh_material.into(),
            vertices,
            indices: sphere.indices.clone(),
        });
        view.mesh_count = 1;
        view.visible = u32::from(clip.width() > 0.0 && clip.height() > 0.0);
        self.scene = view;
    }

    fn update_bounds(&mut self, session: &Session, fit_stopped_trails: bool) {
        let geometry = session.preview_geometry();
        let view = session.view_settings();
        let poses = [view.left, view.right].map(|pose| SaberView {
            speed_mps: 0.0,
            ..pose
        });
        let fit_trails = (fit_stopped_trails || matches!(view.swing, Swing::Playing(_)))
            && !geometry.scene.trails.is_empty();
        if self.geometry.as_ptr() == Arc::as_ptr(geometry)
            && self.poses == Some(poses)
            && self.fit_trails == fit_trails
        {
            return;
        }

        let mut bounds = Bounds::default();
        let scene = &geometry.scene;
        let length = blade_length(scene);
        for pose in poses.into_iter().filter(|pose| pose.visible) {
            // Left-hand mirroring preserves the radius and Z range.
            bounds.include_body(
                pose,
                scene
                    .meshes
                    .iter()
                    .flat_map(|mesh| mesh.positions_m.iter().copied()),
            );
            if fit_trails {
                for definition in scene.trails.iter().filter(|trail| trail.visible()) {
                    bounds.include_trail(
                        pose,
                        preview_trail_settings(definition, length, scene.adjustments()),
                        definition.width_m(),
                    );
                }
            }
        }
        self.geometry = Arc::downgrade(geometry);
        self.poses = Some(poses);
        self.fit_trails = fit_trails;
        self.bounds = bounds;
    }
}
