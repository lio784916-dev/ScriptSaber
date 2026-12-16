/// Declares all native exports for a consumer that verifies or generates bindings.
#[macro_export]
macro_rules! abi_functions {
    ($consume:ident) => {
        $consume! {
            [] fn scriptsaber_alloc_v1 => Alloc [import_only](
                bytes: u32,
            ) -> *mut u8;
            [unsafe] fn scriptsaber_free_v1 => Free [import_only](
                buffer: *mut u8,
                bytes: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_create_v1 => Create(
                host: u32 => "HostKind",
                out_handle: *mut u32 => "out",
            ) -> Status;
            [] fn scriptsaber_destroy_v1 => Destroy(
                handle: u32,
            ) -> Status;
            [] fn scriptsaber_set_viewport_v1 => SetViewport(
                handle: u32,
                pane: u32 => "Pane",
                width: f32,
                height: f32,
                dpi_scale: f32,
            ) -> Status;
            [unsafe] fn scriptsaber_sync_catalog_v1 => SyncCatalog(
                handle: u32,
                json: *const u8,
                length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_sync_adjusted_v1 => SyncAdjusted(
                handle: u32,
                json: *const u8,
                length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_load_state_v1 => LoadState(
                handle: u32,
                json: *const u8,
                length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_select_source_v1 => SelectSource(
                handle: u32,
                id: *const u8,
                length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_save_source_v1 => SaveSource [import_only](
                handle: u32,
                id: *const u8,
                id_length: u32,
                source: *const u8,
                source_length: u32,
                out_action_id: *mut u32,
            ) -> Status;
            [unsafe] fn scriptsaber_complete_io_v1 => CompleteIo(
                handle: u32,
                action_id: u32,
                result: u32,
                data: *const u8,
                length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_poll_action_v1 => PollAction(
                handle: u32,
                bytes: *mut u8,
                capacity: u32,
                out: *mut ActionInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_push_input_v1 => PushInput(
                handle: u32,
                event: *const InputEvent => "in",
                text: *const u8,
                text_length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_step_v1 => Step(
                handle: u32,
                dt: f32,
                out: *mut StepInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_ui_mesh_v1 => UiMesh(
                handle: u32,
                pane: u32 => "Pane",
                batches: *mut UiDrawBatch,
                batch_capacity: u32,
                vertices: *mut UiVertex,
                vertex_capacity: u32,
                indices: *mut u32,
                index_capacity: u32,
                out: *mut UiMeshInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_ui_atlas_v1 => UiAtlas(
                handle: u32,
                page: u32,
                pixels: *mut u8,
                capacity: u32,
                out: *mut AtlasInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_preview_scene_v1 => PreviewScene(
                handle: u32,
                out: *mut PreviewScene => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_preview_grid_lines_v1 => PreviewGrid(
                handle: u32,
                lines: *mut PreviewGridLine,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [] fn scriptsaber_set_preview_player_colors_v1 => SetPreviewPlayerColors(
                handle: u32,
                left_color: u32,
                right_color: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_preview_mesh_v1 => PreviewMesh(
                handle: u32,
                index: u32,
                vertices: *mut MeshVertex,
                vertex_capacity: u32,
                indices: *mut u32,
                index_capacity: u32,
                out: *mut MeshInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_register_catalog_source_v1 => RegisterCatalogSource(
                handle: u32,
                id: *const u8,
                id_length: u32,
                source: *const u8,
                length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_register_adjusted_source_v1 => RegisterAdjustedSource(
                handle: u32,
                parent_content_id: *const u8,
                id_length: u32,
                source: *const u8,
                length: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_catalog_list_v1 => CatalogList(
                handle: u32,
                json: *mut u8,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_viewer_state_v1 => ViewerState(
                handle: u32,
                json: *mut u8,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_studio_command_v1 => StudioCommand(
                handle: u32,
                command: *const u8,
                command_length: u32,
                source: *const u8,
                source_length: u32,
                json: *mut u8,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_preview_material_v1 => PreviewMaterial(
                handle: u32,
                index: u32,
                out: *mut MaterialInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_preview_mesh_inverse_v1 => PreviewMeshInverse(
                handle: u32,
                index: u32,
                out: *mut PreviewRigidTransform => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_preview_trail_vertices_v1 => PreviewTrail(
                handle: u32,
                index: u32,
                vertices: *mut PreviewTrailVertex,
                vertex_capacity: u32,
                indices: *mut u32,
                index_capacity: u32,
                out: *mut PreviewTrailInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_saber_v1 => Saber(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                out: *mut SaberInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_saber_mesh_v1 => SaberMesh(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                index: u32,
                vertices: *mut MeshVertex,
                vertex_capacity: u32,
                indices: *mut u32,
                index_capacity: u32,
                out: *mut MeshInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_saber_material_v1 => SaberMaterial(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                index: u32,
                out: *mut MaterialInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_saber_trail_v1 => SaberTrail(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                index: u32,
                out: *mut TrailInfo => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_saber_name_v1 => SaberName(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                target: u32,
                index: u32,
                name: *mut u8,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_trail_pose_count_v1 => TrailPoseCount(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                index: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_notify_game_v1 => NotifyGame(
                handle: u32,
                notification: *const GameNotification => "in",
            ) -> Status;
            [] fn scriptsaber_reset_song_v1 => ResetSong(
                handle: u32,
            ) -> Status;
            [unsafe] fn scriptsaber_song_time_v1 => SongTime(
                handle: u32,
                time_s: *mut f64 => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_song_context_v1 => SongContext(
                handle: u32,
                frame: *const FrameSample => "in",
                out: *mut SongContext => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_evaluate_frame_v1 => EvaluateFrame(
                handle: u32,
                content_kind: u32 => "ContentKind",
                frame: *const FrameSample => "in",
                paints: *mut EvaluatedPaint,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [] fn scriptsaber_reset_trails_v1 => ResetTrails(
                handle: u32,
                content_kind: u32 => "ContentKind",
            ) -> Status;
            [unsafe] fn scriptsaber_particle_geometry_v1 => ParticleGeometry(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                frame: *const TrailFrame,
                camera: *const ParticleCamera => "in",
                speed: f32,
                player_color: u32,
                vertices: *mut ParticleVertex,
                vertex_capacity: u32,
                indices: *mut u32,
                index_capacity: u32,
                counts: *mut ParticleCounts => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_trail_geometry_v1 => TrailGeometry(
                handle: u32,
                content_kind: u32 => "ContentKind",
                hand: u32,
                index: u32,
                frame: *const TrailFrame => "in",
                projection: *const TrailProjection,
                sections: *mut TrailSection,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
            [unsafe] fn scriptsaber_trail_colors_v1 => TrailColors(
                handle: u32,
                content_kind: u32 => "ContentKind",
                index: u32,
                frame: *const FrameSample,
                player_color: u32,
                ages: *const f32,
                age_count: u32,
                colors: *mut TrailColorSample,
                capacity: u32,
                count: *mut u32 => "out",
            ) -> Status;
        }
    };
}
