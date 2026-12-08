use std::sync::{Arc, OnceLock, Weak};

use scriptsaber_core::{BladeColor, Mesh, MeshKind, PartialGeometry, SceneMaterial, build_sphere};

use super::DisplayMode;
use crate::{
    MeshInfo, MeshVertex, PreviewMesh, PreviewScene, PreviewTrail,
    authoring::{SaberView, Session, Swing, blade_length, preview_trail_settings},
    render_data::rgb,
    scene::{AxialDrag, Bounds, PreviewFit},
    ui::Rect,
};

#[derive(Default)]
pub(super) struct Preview {
    pub scene: PreviewScene,
    pub meshes: Vec<PreviewMesh>,
    pub trails: Vec<PreviewTrail>,
    pub frame_error: Option<String>,
    geometry: Weak<PartialGeometry>,
    poses: Option<[SaberView; 2]>,
    show_trails: bool,
    bounds: Bounds,
    fit: PreviewFit,
}

impl Preview {
    pub fn rebuild(
        &mut self,
        session: &Session,
        clip: Rect,
        mode: DisplayMode,
        axial_drag: &AxialDrag,
        player_colors: [[u8; 3]; 2],
    ) {
        if mode == DisplayMode::Material {
            self.rebuild_material(
                session.inspected_material(),
                clip,
                axial_drag,
                player_colors[1],
            );
            return;
        }
        self.update_bounds(session);
        let mut view = self.fit.view(self.bounds, clip);
        let scene = session.render_scene_with_player_colors(player_colors);
        let eye = view.eye.map(f64::from);
        let up = view.up.map(f64::from);
        self.meshes.clear();
        self.trails.clear();
        self.frame_error = None;
        for hand in scene.hands.iter().filter(|hand| hand.pose.visible) {
            let rotation = axial_drag.rotation(hand.pose);
            for item in &hand.meshes {
                let mesh = item.mesh;
                let vertices = mesh
                    .positions_m
                    .iter()
                    .zip(&mesh.normals)
                    .zip(&mesh.uvs)
                    .map(|((&position, &normal), &uv)| {
                        let position = rotation.apply(position.map(f64::from));
                        MeshVertex {
                            position: std::array::from_fn(|axis| {
                                (position[axis] + hand.pose.position_m[axis]) as f32
                            }),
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
                let color = item.color_srgb();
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
        let mut ribbons: Vec<_> = scene
            .hands
            .iter()
            .filter(|hand| hand.pose.visible)
            .flat_map(|hand| &hand.trails)
            .collect();
        ribbons.sort_by_key(|trail| trail.order);
        self.trails.extend(
            ribbons
                .into_iter()
                .map(|ribbon| PreviewTrail::from_ribbon(ribbon, eye, up)),
        );
        view.mesh_count = self.meshes.len() as u32;
        view.visible =
            u32::from(mode == DisplayMode::Preview && clip.width() > 0.0 && clip.height() > 0.0);
        view.speed_mps = scene.hands[1].pose.speed_mps;
        view.studio = 1;
        view.trail_count = self.trails.len() as u32;
        self.scene = view;
    }

    fn rebuild_material(
        &mut self,
        material: Option<&SceneMaterial>,
        clip: Rect,
        axial_drag: &AxialDrag,
        player_color: [u8; 3],
    ) {
        const RADIUS_M: f32 = 0.05;
        static SPHERE: OnceLock<Mesh> = OnceLock::new();
        self.meshes.clear();
        self.trails.clear();
        self.frame_error = None;
        let mut view = self.fit.view(Bounds::centered(RADIUS_M), clip);
        view.studio = 1;
        if let Some(material) = material {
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
        }
        self.scene = view;
    }

    fn update_bounds(&mut self, session: &Session) {
        let geometry = session.preview_geometry();
        let view = session.view_settings();
        let poses = [view.left, view.right].map(|pose| SaberView {
            speed_mps: 0.0,
            ..pose
        });
        let show_trails =
            matches!(view.swing, Swing::Playing(_)) && !geometry.scene.trails.is_empty();
        if self.geometry.as_ptr() == Arc::as_ptr(geometry)
            && self.poses == Some(poses)
            && self.show_trails == show_trails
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
            if show_trails {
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
        self.show_trails = show_trails;
        self.bounds = bounds;
    }
}
