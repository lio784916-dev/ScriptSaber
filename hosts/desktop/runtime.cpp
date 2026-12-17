#include "runtime.h"

namespace desktop {
namespace {
HMODULE load_runtime() {
    auto path = executable_path().parent_path() / L"scriptsaber.dll";
    auto dll = LoadLibraryExW(path.c_str(), nullptr,
                              LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dll) win_error("Load adjacent scriptsaber.dll");
    return dll;
}

template<typename Function>
Function symbol(HMODULE dll, const char* name) {
    auto address = GetProcAddress(dll, name);
    if (!address) win_error(std::string("Load runtime export ") + name);
    return reinterpret_cast<Function>(address);
}

void check(ScriptSaberStatus status, std::string_view operation) {
    if (status != SCRIPTSABER_OK) {
        throw std::runtime_error(std::string(operation) + " failed (ABI status " + std::to_string(status) + ")");
    }
}

void check_size(ScriptSaberStatus status, std::string_view operation) {
    if (status != SCRIPTSABER_BUFFER_TOO_SMALL) check(status, operation);
}

const uint8_t* bytes(std::string_view text) {
    return reinterpret_cast<const uint8_t*>(text.data());
}

uint32_t size(std::string_view text) {
    return static_cast<uint32_t>(text.size());
}
}

#define IMPORT(name, export_name) name##_(symbol<decltype(name##_)>(dll_.get(), "scriptsaber_" #export_name "_v1"))
Runtime::Runtime()
    : dll_(load_runtime()), IMPORT(create, create), IMPORT(destroy, destroy),
      IMPORT(set_viewport, set_viewport), IMPORT(sync_catalog, sync_catalog),
      IMPORT(sync_adjusted, sync_adjusted), IMPORT(load_state, load_state),
      IMPORT(select_source, select_source), IMPORT(save_source, save_source), IMPORT(poll_action, poll_action),
      IMPORT(complete_io, complete_io), IMPORT(push_input, push_input), IMPORT(step, step),
      IMPORT(ui_mesh, ui_mesh), IMPORT(ui_atlas, ui_atlas), IMPORT(preview_scene, preview_scene),
      IMPORT(preview_grid, preview_grid_lines), IMPORT(set_preview_player_colors, set_preview_player_colors),
      IMPORT(preview_mesh, preview_mesh), IMPORT(preview_material, preview_material),
      IMPORT(preview_mesh_inverse, preview_mesh_inverse), IMPORT(preview_trail, preview_trail_vertices),
      IMPORT(particle_geometry, particle_geometry),
      IMPORT(register_catalog_source, register_catalog_source),
      IMPORT(register_adjusted_source, register_adjusted_source),
      IMPORT(catalog_list, catalog_list), IMPORT(viewer_state, viewer_state),
      IMPORT(studio_command, studio_command),
      IMPORT(notify_game, notify_game), IMPORT(reset_song, reset_song), IMPORT(song_time, song_time),
      IMPORT(evaluate_frame, evaluate_frame), IMPORT(active_saber, saber) {
    check(create_(SCRIPTSABER_HOST_DESKTOP, &id_), "Create runtime session");
}
#undef IMPORT

Runtime::~Runtime() { destroy_(id_); }

void Runtime::viewport(float width, float height, float dpi) {
    check(set_viewport_(id_, SCRIPTSABER_PANE_MAIN, width, height, dpi), "Set viewport");
}

void Runtime::sync_adjusted(std::string_view json) {
    check(sync_adjusted_(id_, bytes(json), size(json)), "Sync adjusted sources");
}

void Runtime::catalog(std::string_view json) {
    check(sync_catalog_(id_, bytes(json), size(json)), "Sync catalog");
}

void Runtime::register_source(std::string_view id, std::string_view source) {
    const auto status = register_catalog_source_(id_, bytes(id), size(id), bytes(source), size(source));
    if (status != SCRIPTSABER_INVALID_SOURCE) check(status, "Read work metadata");
}

void Runtime::register_adjusted(std::string_view parent, std::string_view source) {
    const auto status = register_adjusted_source_(id_, bytes(parent), size(parent), bytes(source), size(source));
    if (status != SCRIPTSABER_INVALID_SOURCE) check(status, "Register adjusted source");
}

template<typename Read, typename... Args>
static std::wstring read_json(Read read, uint32_t handle, Args... args) {
    uint32_t length = 0;
    check_size(read(handle, args..., nullptr, 0, &length), "Size runtime JSON");
    std::string json(length, '\0');
    check(read(handle, args..., reinterpret_cast<uint8_t*>(json.data()), length, &length), "Read runtime JSON");
    return utf16(json);
}

JsonArray Runtime::sources() { return JsonArray::Parse(read_json(catalog_list_, id_)); }
JsonObject Runtime::viewer() { return JsonObject::Parse(read_json(viewer_state_, id_)); }

JsonValue Runtime::studio_command(std::string_view command, std::string_view source) {
    const auto reply = JsonObject::Parse(read_json(studio_command_, id_, bytes(command), size(command),
                                                   bytes(source), size(source)));
    if (!reply.GetNamedBoolean(L"ok")) throw std::runtime_error(utf8(reply.GetNamedString(L"error")));
    return reply.GetNamedValue(L"result");
}

void Runtime::notify(const ScriptSaberGameNotification& event) {
    check(notify_game_(id_, &event), "Send game notification");
}

void Runtime::reset_song() { check(reset_song_(id_), "Reset song"); }

double Runtime::song_time() {
    double time = 0;
    check(song_time_(id_, &time), "Read song time");
    return time;
}

std::vector<ScriptSaberEvaluatedPaint> Runtime::evaluate(ScriptSaberFrameSample sample) {
    uint32_t count = 0;
    const auto status = evaluate_frame_(id_, SCRIPTSABER_CONTENT_ACTIVE, &sample, nullptr, 0, &count);
    if (status == SCRIPTSABER_INVALID_SOURCE) return {};
    check_size(status, "Size evaluated paints");
    std::vector<ScriptSaberEvaluatedPaint> result(count);
    if (count) check(evaluate_frame_(id_, SCRIPTSABER_CONTENT_ACTIVE, &sample, result.data(), count, &count), "Read evaluated paints");
    return result;
}

ScriptSaberSaberInfo Runtime::saber() {
    ScriptSaberSaberInfo out{};
    check(active_saber_(id_, SCRIPTSABER_CONTENT_ACTIVE, SCRIPTSABER_HAND_RIGHT, &out), "Read active saber");
    return out;
}

void Runtime::load_state(std::string_view json) {
    check(load_state_(id_, bytes(json), size(json)), "Load settings");
}

void Runtime::select(std::string_view id) {
    check(select_source_(id_, bytes(id), size(id)), "Select source");
}

void Runtime::save(std::string_view id, std::string_view source) {
    uint32_t action_id = 0;
    check(save_source_(id_, bytes(id), size(id), bytes(source), size(source), &action_id), "Queue source save");
}

bool Runtime::poll(Action& action) {
    auto status = poll_action_(id_, nullptr, 0, &action.info);
    if (status == SCRIPTSABER_NOT_FOUND) return false;
    action.payload.resize(action.info.byte_count);
    if (status == SCRIPTSABER_BUFFER_TOO_SMALL) {
        status = poll_action_(id_, reinterpret_cast<uint8_t*>(action.payload.data()),
                              action.info.byte_count, &action.info);
    }
    check(status, "Poll I/O action");
    return true;
}

void Runtime::complete(const Action& action, uint32_t result, std::string_view data) {
    const auto status = complete_io_(id_, action.info.id, result, bytes(data), size(data));
    // A completed read can leave an invalid work open for diagnosis.
    if (action.info.kind == SCRIPTSABER_ACTION_READ_SOURCE && result == SCRIPTSABER_IO_SUCCESS &&
        status == SCRIPTSABER_INVALID_SOURCE) return;
    check(status, "Complete I/O action");
}

void Runtime::input(const ScriptSaberInputEvent& event, std::string_view text) {
    check(push_input_(id_, &event, bytes(text), size(text)), "Send input");
}

ScriptSaberStepInfo Runtime::step(float dt) {
    ScriptSaberStepInfo result{};
    check(step_(id_, dt, &result), "Step runtime session");
    return result;
}

UiData Runtime::ui() {
    UiData result;
    ScriptSaberUiMeshInfo info{};
    check_size(ui_mesh_(id_, SCRIPTSABER_PANE_MAIN, nullptr, 0, nullptr, 0, nullptr, 0, &info), "Size UI mesh");
    result.batches.resize(info.batch_count);
    result.vertices.resize(info.vertex_count);
    result.indices.resize(info.index_count);
    check(ui_mesh_(id_, SCRIPTSABER_PANE_MAIN, result.batches.data(), info.batch_count, result.vertices.data(), info.vertex_count,
                   result.indices.data(), info.index_count, &info), "Read UI mesh");
    return result;
}

AtlasPage Runtime::atlas(uint32_t index, uint32_t uploaded_generation) {
    AtlasPage result;
    auto& info = result.info;
    check_size(ui_atlas_(id_, index, nullptr, 0, &info), "Size font atlas");
    if (uploaded_generation != info.generation) {
        result.pixels.resize(info.byte_count);
        check(ui_atlas_(id_, index, result.pixels.data(), info.byte_count, &info), "Read font atlas");
    }
    return result;
}

std::vector<ScriptSaberPreviewGridLine> Runtime::preview_grid(uint32_t count) {
    std::vector<ScriptSaberPreviewGridLine> lines(count);
    uint32_t written = 0;
    check(preview_grid_(id_, lines.data(), count, &written), "Read preview grid");
    if (written != count) throw std::runtime_error("Preview grid changed after reading the scene");
    return lines;
}

ScriptSaberPreviewScene Runtime::preview() {
    ScriptSaberPreviewScene result{};
    check(preview_scene_(id_, &result), "Read preview scene");
    return result;
}

void Runtime::set_preview_colors(uint32_t left, uint32_t right) {
    check(set_preview_player_colors_(id_, left, right), "Set preview player colors");
}

MeshData Runtime::mesh(uint32_t index) {
    MeshData result;
    auto& info = result.info;
    check_size(preview_mesh_(id_, index, nullptr, 0, nullptr, 0, &info), "Size preview mesh");
    result.vertices.resize(info.vertex_count);
    result.indices.resize(info.index_count);
    check(preview_mesh_(id_, index, result.vertices.data(), info.vertex_count,
                       result.indices.data(), info.index_count, &info), "Read preview mesh");
    return result;
}
ScriptSaberMaterialInfo Runtime::preview_material(uint32_t index) {
    ScriptSaberMaterialInfo result{};
    check(preview_material_(id_, index, &result), "Read preview material");
    return result;
}

ScriptSaberPreviewRigidTransform Runtime::preview_mesh_inverse(uint32_t index) {
    ScriptSaberPreviewRigidTransform result{};
    check(preview_mesh_inverse_(id_, index, &result), "Read inverse placement");
    return result;
}

ScriptSaberParticleCounts Runtime::particles(uint32_t hand, const ScriptSaberParticleCamera& camera,
    ScriptSaberParticleVertex* vertices, uint32_t* indices, uint32_t capacity) {
    ScriptSaberParticleCounts counts{};
    check(particle_geometry_(id_, SCRIPTSABER_CONTENT_PREVIEW, hand, nullptr, &camera, 0, 0,
                             vertices, capacity * 4, indices, capacity * 6, &counts), "Read preview particles");
    return counts;
}

PreviewTrailData Runtime::preview_trail(uint32_t index) {
    PreviewTrailData result;
    auto& info = result.info;
    check_size(preview_trail_(id_, index, nullptr, 0, nullptr, 0, &info), "Size preview trail");
    result.vertices.resize(info.vertex_count);
    result.indices.resize(info.index_count);
    check(preview_trail_(id_, index, result.vertices.data(), info.vertex_count,
                        result.indices.data(), info.index_count, &info), "Read preview trail");
    return result;
}

}
