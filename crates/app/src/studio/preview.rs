use scriptsaber_abi::MeshVertex;
use scriptsaber_authoring::{
    SaberView, Session, Swing, blade_length,
    content::{FrameBindings, HANDS, SaberTrail},
};
use std::sync::{Arc, OnceLock, Weak};

use scriptsaber_geometry::build_sphere;
use scriptsaber_lang::{PartialGeometry, SceneMaterial};
use scriptsaber_model::{Mesh, MeshKind};

use super::DisplayMode;
use crate::{
    PreviewMesh,
    ai::Focus,
    preview::{
        Display, HandSelection, PlacedPreview, Placement, PreviewSurface,
        focus_points as mesh_focus_points,
    },
    render_data::SaberContent,
    scene::AxialDrag,
};

#[derive(Default)]
pub(super) struct Preview {
    pub placed: PlacedPreview,
    pub content: Arc<SaberContent>,
    pub frame_error: Option<String>,
    pub capture: Option<CaptureView>,
    pub highlight: bool,
    geometry: Weak<PartialGeometry>,
    material: Option<SceneMaterial>,
}

pub(super) struct CaptureView {
    pub mode: DisplayMode,
    pub framing: Option<CaptureFraming>,
}

pub(super) struct CaptureFraming {
    pub focus: Focus,
    pub isolated: bool,
}

pub(super) fn focus_points<'a>(
    focus: &'a Focus,
    mesh: &'a scriptsaber_lang::SceneMesh,
) -> impl Iterator<Item = [f64; 3]> + 'a {
    mesh_focus_points(
        focus,
        &mesh.name,
        |index| mesh.positions_m[index],
        mesh.positions_m.len(),
        &mesh.indices,
    )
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
        surface: PreviewSurface,
        isolate_step: bool,
        hand: HandSelection,
        axial_drag: &AxialDrag,
    ) {
        let mode = self.display_mode(session);
        let geometry = session.preview_geometry();
        let material = (mode == DisplayMode::Material)
            .then(|| session.step_material())
            .flatten();
        if self.geometry.as_ptr() != Arc::as_ptr(geometry) || self.material.as_ref() != material {
            self.content =
                Arc::new(material.map_or_else(|| step_content(session), material_content));
            self.geometry = Arc::downgrade(geometry);
            self.material = material.cloned();
        }

        let view = session.view_settings();
        let mut placement = Placement {
            display: Display::Studio {
                visible: mode == DisplayMode::Preview,
            },
            hands: [view.left, view.right],
            hand,
            swing: view.swing,
            axial_drag,
            fit_trails: surface.world || matches!(view.swing, Swing::Playing(_)),
            surface,
            blade_length: blade_length(&geometry.scene),
            focus: &Focus::All,
            isolate: false,
            highlight: None,
        };
        if material.is_some() {
            let pose = SaberView {
                visible: false,
                position_m: [0.0; 3],
                rotation_deg: [0.0; 3],
                speed_mps: 0.0,
            };
            placement.display = Display::Material {
                radius_m: MATERIAL_RADIUS_M,
            };
            placement.hands = [
                pose,
                SaberView {
                    visible: true,
                    ..pose
                },
            ];
            placement.swing = Swing::Stopped;
        }

        let operation = session.selected_operation();
        let framing = self
            .capture
            .as_ref()
            .filter(|capture| capture.mode == DisplayMode::Preview)
            .and_then(|capture| capture.framing.as_ref());
        let focus_hand = hand.focus_hand();
        let step_focus = if mode == DisplayMode::Preview
            && framing.is_none()
            && isolate_step
            && placement.hands[focus_hand as usize].visible
            && let Some(operation) = operation
            && self
                .content
                .meshes(focus_hand)
                .iter()
                .any(|mesh| mesh.name == operation.target.as_ref())
        {
            Some(Focus::Part(operation.target.to_string()))
        } else {
            None
        };
        placement.focus = framing
            .map(|view| &view.focus)
            .or(step_focus.as_ref())
            .unwrap_or(&Focus::All);
        placement.isolate = step_focus.is_some() || framing.is_some_and(|view| view.isolated);
        if self.highlight && material.is_none() {
            placement.highlight = operation.map(|operation| operation.target.as_ref());
        }
        self.frame_error = self
            .placed
            .rebuild(&self.content, placement, |hand, speed| {
                session.preview_paints(
                    self.content.frame.as_ref(),
                    &self.content.trails,
                    hand,
                    session.preview_time_s(),
                    speed,
                )
            })
            .map(|error| error.to_string());
    }
}

fn step_content(session: &Session) -> SaberContent {
    let geometry = session.preview_geometry();
    let scene = &geometry.scene;
    SaberContent {
        meshes: HANDS.map(|hand| {
            session
                .preview_meshes(hand)
                .iter()
                .map(|mesh| {
                    let part = if mesh.name.starts_with("blade.") {
                        MeshKind::Blade
                    } else {
                        MeshKind::Grip
                    };
                    PreviewMesh::from_local(
                        &mesh.name,
                        part,
                        mesh.material,
                        hand,
                        mesh.positions_m
                            .iter()
                            .zip(&mesh.normals)
                            .zip(&mesh.uvs)
                            .map(|((&position, &normal), &uv)| MeshVertex {
                                position,
                                normal,
                                uv,
                            })
                            .collect(),
                        mesh.indices.clone(),
                    )
                })
                .collect()
        }),
        trails: scene
            .trails
            .iter()
            .map(|trail| SaberTrail::new(trail, scene.adjustments()))
            .collect(),
        frame: geometry.frame.as_ref().map(|frame| FrameBindings {
            program: Arc::new(frame.program.clone()),
            meshes: frame
                .target_creation_stops
                .iter()
                .map(|&stop| {
                    scene
                        .meshes
                        .iter()
                        .position(|mesh| mesh.creation_stop == stop)
                })
                .collect(),
            trails: frame
                .trail_target_creation_stops
                .iter()
                .map(|&stop| {
                    scene
                        .trail_creation_stops
                        .iter()
                        .position(|&creation| creation == stop)
                })
                .collect(),
        }),
    }
}

const MATERIAL_RADIUS_M: f32 = 0.05;

fn material_content(material: &SceneMaterial) -> SaberContent {
    static SPHERE: OnceLock<Mesh> = OnceLock::new();
    let sphere = SPHERE.get_or_init(|| build_sphere(MATERIAL_RADIUS_M));
    let mesh = PreviewMesh::from_local(
        &material.name,
        MeshKind::Blade,
        material.value,
        scriptsaber_model::FrameHand::Right,
        sphere
            .positions
            .iter()
            .zip(&sphere.normals)
            .zip(&sphere.uvs)
            .map(|((&position, &normal), &uv)| MeshVertex {
                position,
                normal,
                uv,
            })
            .collect(),
        sphere.indices.clone(),
    );
    SaberContent {
        meshes: [Vec::new(), vec![mesh]],
        ..SaberContent::default()
    }
}
