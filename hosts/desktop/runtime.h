#pragma once

#include "common.h"
#include "scriptsaber.h"

namespace desktop {

struct UiData {
    std::vector<ScriptSaberUiDrawBatch> batches;
    std::vector<ScriptSaberUiVertex> vertices;
    std::vector<uint32_t> indices;
};

struct MeshData {
    ScriptSaberMeshInfo info{};
    std::vector<ScriptSaberMeshVertex> vertices;
    std::vector<uint32_t> indices;
};

struct PreviewTrailData {
    ScriptSaberPreviewTrailInfo info{};
    std::vector<ScriptSaberPreviewTrailVertex> vertices;
    std::vector<uint32_t> indices;
};

struct AtlasPage {
    ScriptSaberAtlasInfo info{};
    std::vector<uint8_t> pixels;
};

struct Action {
    ScriptSaberActionInfo info{};
    std::string payload;
};

class Runtime {
public:
    Runtime();
    ~Runtime();
    Runtime(const Runtime&) = delete;
    Runtime& operator=(const Runtime&) = delete;
    void swap_session(Runtime& other) { std::swap(id_, other.id_); }

    void viewport(float width, float height, float dpi);
    void catalog(std::string_view json);
    void sync_adjusted(std::string_view json);
    void register_source(std::string_view id, std::string_view source);
    void register_adjusted(std::string_view parent, std::string_view source);
    JsonArray sources();
    JsonObject viewer();
    JsonValue studio_command(std::string_view command, std::string_view source);
    void load_state(std::string_view json);
    void select(std::string_view id);
    void notify(const ScriptSaberGameNotification& event);
    void reset_song();
    double song_time();
    std::vector<ScriptSaberEvaluatedPaint> evaluate(ScriptSaberFrameSample sample);
    ScriptSaberSaberInfo saber();
    void save(std::string_view id, std::string_view source);
    bool poll(Action& action);
    void complete(const Action& action, uint32_t result, std::string_view data);
    void input(const ScriptSaberInputEvent& event, std::string_view text = {});
    ScriptSaberStepInfo step(float dt);
    UiData ui();
    AtlasPage atlas(uint32_t index, uint32_t uploaded_generation);
    ScriptSaberPreviewScene preview();
    std::vector<ScriptSaberPreviewGridLine> preview_grid(uint32_t count);
    void set_preview_colors(uint32_t left, uint32_t right);
    MeshData mesh(uint32_t index);
    ScriptSaberMaterialInfo preview_material(uint32_t index);
    ScriptSaberPreviewRigidTransform preview_mesh_inverse(uint32_t index);
    ScriptSaberParticleCounts particles(uint32_t hand, const ScriptSaberParticleCamera& camera,
        ScriptSaberParticleVertex* vertices, uint32_t* indices, uint32_t capacity);
    PreviewTrailData preview_trail(uint32_t index);

private:
    uint32_t id_ = 0;
    struct ModuleDeleter { void operator()(std::remove_pointer_t<HMODULE>* dll) const { FreeLibrary(dll); } };
    std::unique_ptr<std::remove_pointer_t<HMODULE>, ModuleDeleter> dll_;

    decltype(&scriptsaber_create_v1) create_;
    decltype(&scriptsaber_destroy_v1) destroy_;
    decltype(&scriptsaber_set_viewport_v1) set_viewport_;
    decltype(&scriptsaber_sync_catalog_v1) sync_catalog_;
    decltype(&scriptsaber_sync_adjusted_v1) sync_adjusted_;
    decltype(&scriptsaber_load_state_v1) load_state_;
    decltype(&scriptsaber_select_source_v1) select_source_;
    decltype(&scriptsaber_save_source_v1) save_source_;
    decltype(&scriptsaber_poll_action_v1) poll_action_;
    decltype(&scriptsaber_complete_io_v1) complete_io_;
    decltype(&scriptsaber_push_input_v1) push_input_;
    decltype(&scriptsaber_step_v1) step_;
    decltype(&scriptsaber_ui_mesh_v1) ui_mesh_;
    decltype(&scriptsaber_ui_atlas_v1) ui_atlas_;
    decltype(&scriptsaber_preview_scene_v1) preview_scene_;
    decltype(&scriptsaber_preview_grid_lines_v1) preview_grid_;
    decltype(&scriptsaber_set_preview_player_colors_v1) set_preview_player_colors_;
    decltype(&scriptsaber_preview_mesh_v1) preview_mesh_;
    decltype(&scriptsaber_preview_material_v1) preview_material_;
    decltype(&scriptsaber_preview_mesh_inverse_v1) preview_mesh_inverse_;
    decltype(&scriptsaber_particle_geometry_v1) particle_geometry_;
    decltype(&scriptsaber_preview_trail_vertices_v1) preview_trail_;
    decltype(&scriptsaber_register_catalog_source_v1) register_catalog_source_;
    decltype(&scriptsaber_register_adjusted_source_v1) register_adjusted_source_;
    decltype(&scriptsaber_catalog_list_v1) catalog_list_;
    decltype(&scriptsaber_viewer_state_v1) viewer_state_;
    decltype(&scriptsaber_studio_command_v1) studio_command_;
    decltype(&scriptsaber_notify_game_v1) notify_game_;
    decltype(&scriptsaber_reset_song_v1) reset_song_;
    decltype(&scriptsaber_song_time_v1) song_time_;
    decltype(&scriptsaber_evaluate_frame_v1) evaluate_frame_;
    decltype(&scriptsaber_saber_v1) active_saber_;
};
}
