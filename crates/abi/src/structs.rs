use crate::{FRAME_EVENT_COUNT, MAX_GRADIENT_STOPS};

abi_structs! {
    #[derive(Clone, Copy, Default)]
    struct InputEvent {
        kind: u32 => "Kind" as InputKind,
        code: u32,
        x: f32,
        y: f32,
        value: f32,
        pane: u32 => "Pane" as Pane,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct StepInfo {
        flags: u32 => "Flags" as StepFlags,
        mesh_generations: [u32; 3],
        atlas_generation: u32,
        scene_generation: u32,
        atlas_pages: u32,
        pending_actions: u32,
        text_focused: u32,
        preview_content_generation: u32,
        preview_handheld: u32,
        preview_time_s: f64 => "PreviewTime",
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct ActionInfo {
        id: u32,
        kind: u32 => "Kind" as ActionKind,
        byte_count: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct UiVertex {
        pos: [f32; 2] => "X Y",
        uv: [f32; 2] => "U V",
        color: u32,
        kind: u32,
        sdf_params: [f32; 2] => "SdfRange SdfEdge",
        border_color: u32,
        corner_radius: f32,
        border_width: f32,
        reserved: u32,
    }

    #[managed(UiBatch)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct UiDrawBatch {
        index_offset: u32,
        index_count: u32,
        atlas_page: u32,
        reserved: u32,
        clip_rect: [f32; 4] => "Left Top Right Bottom",
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct UiMeshInfo {
        batch_count: u32,
        vertex_count: u32,
        index_count: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct AtlasInfo {
        generation: u32,
        width: u32,
        height: u32,
        byte_count: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct PreviewScene {
        clip_rect: [f32; 4] => "Left Top Right Bottom",
        eye_m: [f32; 3] => "EyeXM EyeYM EyeZM",
        target_m: [f32; 3] => "TargetXM TargetYM TargetZM",
        up: [f32; 3] => "UpX UpY UpZ",
        fov_y_radians: f32 => "Fov",
        near_m: f32,
        far_m: f32,
        fit_center_m: [f32; 3] => "FitCenterXM FitCenterYM FitCenterZM",
        fit_half_size_m: [f32; 3] => "FitHalfSizeXM FitHalfSizeYM FitHalfSizeZM",
        model_scale: f32,
        model_zoom_min: f32,
        model_zoom_max: f32,
        mesh_count: u32,
        visible: u32,
        speed_mps: f32 => "Speed",
        studio: u32,
        trail_count: u32,
        grid_count: u32,
        hand: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct PreviewRigidTransform {
        row_x: [f32; 4] => "M00 M01 M02 M03",
        row_y: [f32; 4] => "M10 M11 M12 M13",
        row_z: [f32; 4] => "M20 M21 M22 M23",
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct PreviewGridLine {
        start_m: [f32; 3] => "StartX StartY StartZ",
        end_m: [f32; 3] => "EndX EndY EndZ",
        color: u32,
        mark: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct PreviewTrailVertex {
        position: [f32; 3] => "X Y Z",
        color: u32,
        bloom_alpha: f32,
        intensity: f32,
        direction: [f32; 3] => "DirectionX DirectionY DirectionZ",
        signed_half_width_m: f32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct PreviewTrailInfo {
        vertex_count: u32,
        index_count: u32,
        blend: u32 => "Blend" as TrailBlend,
        emission: f32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct MeshVertex {
        position: [f32; 3] => "X Y Z",
        normal: [f32; 3] => "NormalX NormalY NormalZ",
        uv: [f32; 2] => "U V",
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct MeshInfo {
        vertex_count: u32,
        index_count: u32,
        part: u32 => "Part" as MeshKind,
        color: u32,
    }

    #[managed(MeshMaterial)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct MaterialInfo {
        color_source: u32 => "ColorSource" as BladeColorSource,
        color: u32,
        emission: f32,
        metallic: f32,
        roughness: f32,
        fresnel: f32,
        bloom: f32,
        unlit: u32,
        texture: u32 => "TextureKind" as ColorTextureKind,
        stripe_axis: u32,
        stripe_repeat: u32,
        stripe_colors: [u32; 2] => "StripeColorA StripeColorB",
        noise_scale: f32 => "ColorNoiseScale",
        noise_seed: u32 => "ColorNoiseSeed",
        noise_range: [f32; 2] => "NoiseRangeMin NoiseRangeMax",
        normal_map: u32 => "NormalKind",
        normal_scale: f32 => "NormalNoiseScale",
        normal_seed: u32 => "NormalNoiseSeed",
        normal_height: f32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct ColorStop {
        age: f32,
        color_source: u32 => "Source" as BladeColorSource,
        color: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct PaintInfo {
        stop_count: u32,
        stops: [ColorStop; MAX_GRADIENT_STOPS] => "First Second Third Fourth",
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct SaberInfo {
        mesh_count: u32,
        trail_count: u32,
        enabled: u32,
        stock_trail: u32,
        event_mask: u32,
        reserved: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct TrailInfo {
        kind: u32 => "Kind" as TrailKind,
        blend: u32 => "Blend" as TrailBlend,
        visible: u32,
        bottom_m: f32 => "Bottom",
        top_m: f32 => "Top",
        z_m: f32 => "Z",
        width_m: f32 => "Width",
        duration_s: f32 => "Duration",
        opacity: f32,
        emission: f32,
        length_scale: f32,
        duration_scale: f32,
        opacity_scale: f32,
        has_color_override: u32,
        paint: PaintInfo,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct EvaluatedPaint {
        target: u32,
        index: u32,
        paint: PaintInfo,
    }

    #[derive(Clone, Copy)]
    struct GameNotification {
        time_s: f64 => "Time",
        kind: u32 => "Kind" as FrameEvent,
        hand: u32,
        value: u32,
        reserved: u32,
    }

    #[derive(Clone, Copy)]
    struct FrameSample {
        time_s: f64 => "Time",
        speed_mps: f32 => "Speed",
        hand: u32,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct FrameEventState {
        elapsed: f64,
        count: u32,
        reserved: u32,
    }

    #[managed(FrameContext)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct SongContext {
        speed_mps: f32 => "Speed",
        latest: u32 => "Latest" as FrameEvent,
        combo: u32,
        reserved: u32,
        events: [FrameEventState; FRAME_EVENT_COUNT] => "FrameEvent",
    }

    #[derive(Clone, Copy, Debug, Default)]
    struct ParticleCamera {
        position: [f32; 3] => "PositionX PositionY PositionZ",
        right: [f32; 3] => "RightX RightY RightZ",
        up: [f32; 3] => "UpX UpY UpZ",
        forward: [f32; 3] => "ForwardX ForwardY ForwardZ",
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct ParticleVertex {
        position: [f32; 3] => "PositionX PositionY PositionZ",
        uv: [f32; 2] => "U V",
        rgb: [f32; 3] => "R G B",
        intensity: f32,
        bloom: f32,
        shape: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct ParticleCounts {
        additive: u32,
        alpha: u32,
    }

    #[derive(Clone, Copy, Debug, Default)]
    struct TrailFrame {
        time: f32,
        bottom: [f32; 3] => "BottomX BottomY BottomZ",
        rotation: [f32; 4] => "RotationX RotationY RotationZ RotationW",
    }

    #[derive(Clone, Copy, Debug, Default)]
    struct TrailProjection {
        matrix: [[f32; 4]; 4],
        width: f32,
        height: f32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct TrailSection {
        time: f32,
        first: [f32; 3] => "FirstX FirstY FirstZ",
        second: [f32; 3] => "SecondX SecondY SecondZ",
        direction: [f32; 3] => "DirectionX DirectionY DirectionZ",
        age: f32,
        intensity: f32,
        joins_previous: u32,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct TrailColorSample {
        color: u32,
        bloom_alpha: f32,
    }
}
