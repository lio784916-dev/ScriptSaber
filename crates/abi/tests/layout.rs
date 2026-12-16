use scriptsaber_abi::*;
use std::mem::{align_of, offset_of, size_of};

#[test]
fn c_layout_uses_documented_widths() {
    assert_eq!((size_of::<UiVertex>(), align_of::<UiVertex>()), (48, 4));
    assert_eq!(
        (
            offset_of!(UiVertex, color),
            offset_of!(UiVertex, sdf_params),
            offset_of!(UiVertex, border_color),
            offset_of!(UiVertex, corner_radius),
            offset_of!(UiVertex, border_width),
            offset_of!(UiVertex, reserved),
        ),
        (16, 24, 32, 36, 40, 44)
    );
    assert_eq!(
        (size_of::<UiDrawBatch>(), offset_of!(UiDrawBatch, clip_rect)),
        (32, 16)
    );
    assert_eq!(
        (size_of::<InputEvent>(), offset_of!(InputEvent, pane)),
        (24, 20)
    );
    assert_eq!(
        (
            size_of::<StepInfo>(),
            offset_of!(StepInfo, mesh_generations)
        ),
        (56, 4)
    );
    assert_eq!(offset_of!(StepInfo, atlas_generation), 16);
    assert_eq!(offset_of!(StepInfo, preview_content_generation), 36);
    assert_eq!(offset_of!(StepInfo, preview_handheld), 40);
    assert_eq!(offset_of!(StepInfo, preview_time_s), 48);
    assert_eq!(
        (size_of::<SaberInfo>(), offset_of!(SaberInfo, enabled)),
        (24, 8)
    );
    assert_eq!(offset_of!(SaberInfo, stock_trail), 12);
    assert_eq!(size_of::<UiMeshInfo>(), 12);
    assert_eq!(size_of::<AtlasInfo>(), 16);
    assert_eq!(size_of::<ActionInfo>(), 12);
    assert_eq!(
        (
            size_of::<PreviewScene>(),
            offset_of!(PreviewScene, studio),
            offset_of!(PreviewScene, grid_count)
        ),
        (128, 112, 120)
    );
    assert_eq!(offset_of!(PreviewScene, model_zoom_min), 92);
    assert_eq!(offset_of!(PreviewScene, hand), 124);
    assert_eq!(size_of::<PreviewGridLine>(), 32);
    assert_eq!(offset_of!(PreviewGridLine, mark), 28);
    assert_eq!(size_of::<PreviewTrailInfo>(), 16);
    assert_eq!(size_of::<PreviewRigidTransform>(), 48);
    assert_eq!(offset_of!(PreviewRigidTransform, row_z), 32);
    assert_eq!(size_of::<PreviewTrailVertex>(), 40);
    assert_eq!(size_of::<MeshVertex>(), 32);
    assert_eq!(size_of::<MeshInfo>(), 16);
}

#[test]
fn song_context_uses_documented_widths() {
    assert_eq!(size_of::<FrameEventState>(), 16);
    assert_eq!(offset_of!(FrameEventState, count), 8);
    assert_eq!(offset_of!(FrameEventState, reserved), 12);
    assert_eq!(size_of::<SongContext>(), 96);
    assert_eq!(offset_of!(SongContext, latest), 4);
    assert_eq!(offset_of!(SongContext, combo), 8);
    assert_eq!(offset_of!(SongContext, reserved), 12);
    assert_eq!(offset_of!(SongContext, events), 16);
}

#[test]
fn gameplay_uses_documented_widths() {
    assert_eq!(size_of::<GameNotification>(), 24);
    assert_eq!(size_of::<FrameSample>(), 16);
    assert_eq!(size_of::<MaterialInfo>(), 84);
    assert_eq!(size_of::<EvaluatedPaint>(), 60);
    assert_eq!(size_of::<TrailInfo>(), 108);
    assert_eq!(size_of::<ParticleVertex>(), 44);
    assert_eq!(size_of::<ParticleCamera>(), 48);
    assert_eq!(size_of::<ParticleCounts>(), 8);
    assert_eq!(size_of::<TrailFrame>(), 32);
    assert_eq!(size_of::<TrailProjection>(), 72);
    assert_eq!(size_of::<TrailSection>(), 52);
    assert_eq!(size_of::<TrailColorSample>(), 8);
}
