#ifndef SCRIPTSABER_H
#define SCRIPTSABER_H

#include <stdint.h>

#ifdef _WIN32
#define SCRIPTSABER_CALL __cdecl
#else
#define SCRIPTSABER_CALL
#endif

#ifdef __cplusplus
extern "C" {
#endif

typedef uint32_t ScriptSaberStatus;
enum {
    SCRIPTSABER_OK = 0,
    SCRIPTSABER_BUFFER_TOO_SMALL = 1,
    SCRIPTSABER_INVALID_SOURCE = 2,
    SCRIPTSABER_INVALID_STATE = 3,
    SCRIPTSABER_INVALID_ARGUMENT = 4,
    SCRIPTSABER_INTERNAL_ERROR = 5,
    SCRIPTSABER_NOT_FOUND = 6
};

enum {
    SCRIPTSABER_HOST_VR = 0,
    SCRIPTSABER_HOST_DESKTOP = 1,
    SCRIPTSABER_HOST_WEB = 2,
    SCRIPTSABER_HOST_VR_SOLO = 3
};

enum {
    SCRIPTSABER_PANE_MAIN = 0,
    SCRIPTSABER_PANE_LEFT = 1,
    SCRIPTSABER_PANE_RIGHT = 2
};

enum {
    SCRIPTSABER_INPUT_MOVE = 0,
    SCRIPTSABER_INPUT_PRESS = 1,
    SCRIPTSABER_INPUT_RELEASE = 2,
    SCRIPTSABER_INPUT_SCROLL = 3,
    SCRIPTSABER_INPUT_KEY = 4,
    SCRIPTSABER_INPUT_TEXT = 5,
    SCRIPTSABER_INPUT_PREEDIT = 6,
    SCRIPTSABER_INPUT_FOCUS_LOST = 7,
    SCRIPTSABER_INPUT_ROTATION_AXIS = 8,
    SCRIPTSABER_INPUT_ZOOM_AXIS = 9
};

enum {
    SCRIPTSABER_KEY_BACKSPACE = 1,
    SCRIPTSABER_KEY_DELETE = 2,
    SCRIPTSABER_KEY_LEFT = 3,
    SCRIPTSABER_KEY_RIGHT = 4,
    SCRIPTSABER_KEY_HOME = 5,
    SCRIPTSABER_KEY_END = 6,
    SCRIPTSABER_KEY_ENTER = 7,
    SCRIPTSABER_KEY_ESCAPE = 8,
    SCRIPTSABER_KEY_COPY = 9,
    SCRIPTSABER_KEY_PASTE = 10,
    SCRIPTSABER_KEY_UP = 11,
    SCRIPTSABER_KEY_DOWN = 12,
    SCRIPTSABER_KEY_SELECT_ALL = 13,
    SCRIPTSABER_KEY_UNDO = 14,
    SCRIPTSABER_KEY_REDO = 15,
    SCRIPTSABER_KEY_COMPLETE = 16,
    SCRIPTSABER_KEY_TAB = 17,
    SCRIPTSABER_KEY_CUT = 18,
    SCRIPTSABER_KEY_SELECT_LEFT = 19,
    SCRIPTSABER_KEY_SELECT_RIGHT = 20,
    SCRIPTSABER_KEY_SELECT_UP = 21,
    SCRIPTSABER_KEY_SELECT_DOWN = 22,
    SCRIPTSABER_KEY_SELECT_HOME = 23,
    SCRIPTSABER_KEY_SELECT_END = 24
};

enum {
    SCRIPTSABER_ACTION_CHOOSE_FOLDER = 1,
    SCRIPTSABER_ACTION_READ_SOURCE = 2,
    SCRIPTSABER_ACTION_SAVE_STATE = 3,
    SCRIPTSABER_ACTION_READ_CLIPBOARD = 4,
    SCRIPTSABER_ACTION_WRITE_CLIPBOARD = 5,
    SCRIPTSABER_ACTION_SAVE_SOURCE = 6,
    /* UTF-8 JSON: {"parentContentId":"...","source":"..."}; empty source deletes. */
    SCRIPTSABER_ACTION_SAVE_ADJUSTED = 7,
    /* UTF-8 {"rect":[left,top,right,bottom]} in logical viewport coordinates.
       Render the preview, write its cropped PNG to the clipboard, and complete
       with success and optional UTF-8 {"width":W,"height":H} pixel dimensions. */
    SCRIPTSABER_ACTION_CAPTURE_PREVIEW = 8
};

enum {
    SCRIPTSABER_IO_SUCCESS = 0,
    SCRIPTSABER_IO_CANCELED = 1,
    SCRIPTSABER_IO_FAILED = 2
};

enum {
    SCRIPTSABER_STEP_UI_CHANGED = 1,
    SCRIPTSABER_STEP_SCENE_CHANGED = 2,
    SCRIPTSABER_STEP_LEFT_UI_CHANGED = 4,
    SCRIPTSABER_STEP_RIGHT_UI_CHANGED = 8
};

enum {
    SCRIPTSABER_UI_SOLID = 0,
    SCRIPTSABER_UI_SDF = 1,
    SCRIPTSABER_UI_TEXTURE = 2,
    SCRIPTSABER_UI_PANEL = 3
};

#define SCRIPTSABER_NO_ATLAS_PAGE UINT32_MAX

enum {
    SCRIPTSABER_MESH_BLADE = 0,
    SCRIPTSABER_MESH_GRIP = 1
};

typedef struct ScriptSaberInputEvent {
    uint32_t kind;
    uint32_t code;
    float x;
    float y;
    float value;
    uint32_t pane; /* Rotation axis applies only on Main. */
} ScriptSaberInputEvent;

typedef struct ScriptSaberStepInfo {
    uint32_t flags;
    uint32_t mesh_generations[3]; /* Main, Left, Right */
    uint32_t atlas_generation;
    uint32_t scene_generation;
    uint32_t atlas_pages;
    uint32_t pending_actions;
    uint32_t text_focused;
    uint32_t preview_content_generation;
    uint32_t preview_handheld; /* 1 when the dedicated VR screen requests handheld sabers */
    double preview_time_s; /* Trial/Studio time for Preview frame evaluation */
} ScriptSaberStepInfo;

typedef struct ScriptSaberActionInfo {
    uint32_t id;
    uint32_t kind;
    uint32_t byte_count;
} ScriptSaberActionInfo;

typedef struct ScriptSaberUiVertex {
    float pos[2];
    float uv[2];
    uint32_t color;
    uint32_t kind;
    float sdf_params[2];
    uint32_t border_color;
    float corner_radius;
    float border_width;
    uint32_t reserved;
} ScriptSaberUiVertex;

typedef struct ScriptSaberUiDrawBatch {
    uint32_t index_offset;
    uint32_t index_count;
    uint32_t atlas_page;
    uint32_t reserved;
    float clip_rect[4];
} ScriptSaberUiDrawBatch;

typedef struct ScriptSaberUiMeshInfo {
    uint32_t batch_count;
    uint32_t vertex_count;
    uint32_t index_count;
} ScriptSaberUiMeshInfo;

typedef struct ScriptSaberAtlasInfo {
    uint32_t generation;
    uint32_t width;
    uint32_t height;
    uint32_t byte_count;
} ScriptSaberAtlasInfo;

typedef uint32_t ScriptSaberPreviewHand;
enum {
    SCRIPTSABER_PREVIEW_BOTH = 0,
    SCRIPTSABER_PREVIEW_RIGHT = 1,
    SCRIPTSABER_PREVIEW_LEFT = 2
};

typedef struct ScriptSaberPreviewScene {
    float clip_rect[4];
    float eye_m[3];
    float target_m[3];
    float up[3];
    float fov_y_radians;
    float near_m;
    float far_m;
    float fit_center_m[3];
    float fit_half_size_m[3];
    // VR model scale including zoom, or zero for a pane preview. Limits are zoom multipliers.
    float model_scale;
    float model_zoom_min;
    float model_zoom_max;
    uint32_t mesh_count;
    uint32_t visible;
    float speed_mps;
    uint32_t studio;
    uint32_t trail_count;
    uint32_t grid_count;
    ScriptSaberPreviewHand hand;
} ScriptSaberPreviewScene;

typedef struct ScriptSaberPreviewGridLine {
    float start_m[3];
    float end_m[3];
    uint32_t color;
    uint32_t mark;
} ScriptSaberPreviewGridLine;

typedef struct ScriptSaberPreviewTrailVertex {
    float position[3];
    uint32_t color;
    float bloom_alpha;
} ScriptSaberPreviewTrailVertex;

typedef struct ScriptSaberPreviewTrailInfo {
    uint32_t vertex_count;
    uint32_t index_count;
    uint32_t blend;
    float emission;
} ScriptSaberPreviewTrailInfo;

typedef struct ScriptSaberMeshVertex {
    float position[3];
    float normal[3];
    float uv[2];
} ScriptSaberMeshVertex;

typedef struct ScriptSaberMeshInfo {
    uint32_t vertex_count;
    uint32_t index_count;
    uint32_t part;
    uint32_t color;
} ScriptSaberMeshInfo;

enum {
    SCRIPTSABER_CONTENT_ACTIVE = 0,
    SCRIPTSABER_CONTENT_PREVIEW = 1
};

enum {
    SCRIPTSABER_HAND_LEFT = 0,
    SCRIPTSABER_HAND_RIGHT = 1,
    SCRIPTSABER_HAND_SONG = 2
};

enum {
    /* Notification kind: 0 identifies a combo update. */
    SCRIPTSABER_EVENT_COMBO = 0,
    SCRIPTSABER_EVENT_NOTE_CUT = 1,
    SCRIPTSABER_EVENT_WRONG_DIRECTION = 2,
    SCRIPTSABER_EVENT_WRONG_HAND = 3,
    SCRIPTSABER_EVENT_BOMB_CUT = 4,
    SCRIPTSABER_EVENT_FULL_COMBO = 5
};

enum {
    SCRIPTSABER_COLOR_FIXED = 0,
    SCRIPTSABER_COLOR_PLAYER = 1,
    SCRIPTSABER_TEXTURE_NONE = 0,
    SCRIPTSABER_TEXTURE_STRIPES = 1,
    SCRIPTSABER_TEXTURE_NOISE = 2,
    SCRIPTSABER_TEXTURE_U = 0,
    SCRIPTSABER_TEXTURE_V = 1,
    SCRIPTSABER_PAINT_MESH = 0,
    SCRIPTSABER_PAINT_TRAIL = 1,
    SCRIPTSABER_TRAIL_STOCK = 0,
    SCRIPTSABER_TRAIL_PLANE = 1,
    SCRIPTSABER_TRAIL_LINE = 2,
    SCRIPTSABER_BLEND_ADDITIVE = 0,
    SCRIPTSABER_BLEND_ALPHA = 1
};

typedef struct ScriptSaberMaterialInfo {
    uint32_t color_source;
    uint32_t color;
    float emission;
    float metallic;
    float roughness;
    float fresnel;
    float bloom;
    uint32_t unlit; /* 1 = unlit, 0 = lit (default) */
    uint32_t texture;
    uint32_t stripe_axis;
    uint32_t stripe_repeat;
    uint32_t stripe_colors[2];
    float noise_scale;
    uint32_t noise_seed;
    float noise_range[2];
    uint32_t normal_map;
    float normal_scale;
    uint32_t normal_seed;
    float normal_height;
} ScriptSaberMaterialInfo;

typedef struct ScriptSaberColorStop {
    float age;
    uint32_t color_source;
    uint32_t color;
} ScriptSaberColorStop;

typedef struct ScriptSaberPaintInfo {
    uint32_t stop_count;
    ScriptSaberColorStop stops[4];
} ScriptSaberPaintInfo;

typedef struct ScriptSaberSaberInfo {
    uint32_t mesh_count;
    uint32_t trail_count;
    uint32_t enabled;     /* 1 = Mod ON, 0 = Mod OFF */
    uint32_t stock_trail; /* 1 = active script binds stock and showTrail=true */
    uint32_t event_mask;
    uint32_t reserved;
} ScriptSaberSaberInfo;

typedef struct ScriptSaberTrailInfo {
    uint32_t kind;
    uint32_t blend;
    uint32_t visible;
    float bottom_m;
    float top_m;
    float z_m;
    float width_m;
    float duration_s;
    float opacity;
    float emission;
    float length_scale;
    float duration_scale;
    float opacity_scale;
    uint32_t has_color_override;
    ScriptSaberPaintInfo paint;
} ScriptSaberTrailInfo;

typedef struct ScriptSaberEvaluatedPaint {
    uint32_t target;
    uint32_t index;
    ScriptSaberPaintInfo paint;
} ScriptSaberEvaluatedPaint;

typedef struct ScriptSaberGameNotification {
    double time_s;
    uint32_t kind;
    uint32_t hand;
    uint32_t value;
    uint32_t reserved;
} ScriptSaberGameNotification;

typedef struct ScriptSaberFrameSample {
    double time_s;
    float speed_mps;
    uint32_t hand;
} ScriptSaberFrameSample;

typedef struct ScriptSaberFrameEventState {
    double elapsed;
    uint32_t count;
    uint32_t reserved;
} ScriptSaberFrameEventState;

typedef struct ScriptSaberSongContext {
    float speed_mps;
    /* Latest event kind; 0 means no event (independent of notification kind values). */
    uint32_t latest;
    uint32_t combo;
    uint32_t reserved;
    ScriptSaberFrameEventState events[5];
} ScriptSaberSongContext;

typedef struct ScriptSaberTrailFrame {
    float time;
    float bottom[3];
    float tip[3];
} ScriptSaberTrailFrame;

typedef struct ScriptSaberTrailProjection {
    float matrix[4][4];
    float width;
    float height;
} ScriptSaberTrailProjection;

typedef struct ScriptSaberTrailSection {
    float time;
    float first[3];
    float second[3];
    float direction[3];
    float age;
    float intensity;
    uint32_t joins_previous;
} ScriptSaberTrailSection;

typedef struct ScriptSaberTrailColorSample {
    uint32_t color;
    float bloom_alpha;
} ScriptSaberTrailColorSample;

uint8_t *SCRIPTSABER_CALL scriptsaber_alloc_v1(uint32_t bytes);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_free_v1(uint8_t *buffer, uint32_t bytes);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_create_v1(uint32_t host, uint32_t *out_handle);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_destroy_v1(uint32_t handle);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_set_viewport_v1(
    uint32_t handle, uint32_t pane, float width, float height, float dpi_scale);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_sync_catalog_v1(
    uint32_t handle, const uint8_t *json, uint32_t length);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_load_state_v1(
    uint32_t handle, const uint8_t *json, uint32_t length);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_select_source_v1(
    uint32_t handle, const uint8_t *id, uint32_t length);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_save_source_v1(
    uint32_t handle, const uint8_t *id, uint32_t id_length,
    const uint8_t *source, uint32_t source_length, uint32_t *out_action_id);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_complete_io_v1(
    uint32_t handle, uint32_t action_id, uint32_t result,
    const uint8_t *data, uint32_t length);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_poll_action_v1(
    uint32_t handle, uint8_t *bytes, uint32_t capacity, ScriptSaberActionInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_push_input_v1(
    uint32_t handle, const ScriptSaberInputEvent *event,
    const uint8_t *text, uint32_t text_length);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_step_v1(
    uint32_t handle, float dt, ScriptSaberStepInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_ui_mesh_v1(
    uint32_t handle, uint32_t pane, ScriptSaberUiDrawBatch *batches, uint32_t batch_capacity,
    ScriptSaberUiVertex *vertices, uint32_t vertex_capacity,
    uint32_t *indices, uint32_t index_capacity, ScriptSaberUiMeshInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_ui_atlas_v1(
    uint32_t handle, uint32_t page, uint8_t *pixels, uint32_t capacity,
    ScriptSaberAtlasInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_preview_scene_v1(
    uint32_t handle, ScriptSaberPreviewScene *out);
/* Copies grid_count lines from the current scene; capacity is in lines. */
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_preview_grid_v1(
    uint32_t handle, ScriptSaberPreviewGridLine* lines, uint32_t capacity);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_set_preview_player_colors_v1(
    uint32_t handle, uint32_t left_color, uint32_t right_color);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_preview_mesh_v1(
    uint32_t handle, uint32_t index, ScriptSaberMeshVertex *vertices,
    uint32_t vertex_capacity, uint32_t *indices, uint32_t index_capacity,
    ScriptSaberMeshInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_register_catalog_source_v1(
    uint32_t handle, const uint8_t *id, uint32_t id_length, const uint8_t *source, uint32_t length);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_register_adjusted_source_v1(
    uint32_t handle, const uint8_t *parent_content_id, uint32_t id_length,
    const uint8_t *source, uint32_t length);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_catalog_list_v1(
    uint32_t handle, uint8_t *json, uint32_t capacity, uint32_t *count);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_viewer_state_v1(
    uint32_t handle, uint8_t *json, uint32_t capacity, uint32_t *count);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_studio_command_v1(
    uint32_t handle, const uint8_t *command, uint32_t command_length,
    const uint8_t *source, uint32_t source_length, uint8_t *json, uint32_t capacity, uint32_t *count);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_preview_material_v1(
    uint32_t handle, uint32_t index, ScriptSaberMaterialInfo* out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_preview_trail_v1(
    uint32_t handle, uint32_t index, ScriptSaberPreviewTrailVertex* vertices, uint32_t vertex_capacity,
    uint32_t* indices, uint32_t index_capacity, ScriptSaberPreviewTrailInfo* out);

ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_saber_v1(
    uint32_t handle, uint32_t content_kind, uint32_t hand, ScriptSaberSaberInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_saber_mesh_v1(
    uint32_t handle, uint32_t content_kind, uint32_t hand, uint32_t index, ScriptSaberMeshVertex *vertices,
    uint32_t vertex_capacity, uint32_t *indices, uint32_t index_capacity, ScriptSaberMeshInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_saber_material_v1(
    uint32_t handle, uint32_t content_kind, uint32_t hand, uint32_t index, ScriptSaberMaterialInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_saber_trail_v1(
    uint32_t handle, uint32_t content_kind, uint32_t hand, uint32_t index, ScriptSaberTrailInfo *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_saber_name_v1(
    uint32_t handle, uint32_t content_kind, uint32_t hand, uint32_t target, uint32_t index,
    uint8_t *name, uint32_t capacity, uint32_t *count);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_trail_pose_count_v1(
    uint32_t handle, uint32_t content_kind, uint32_t hand, uint32_t index, uint32_t *count);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_notify_game_v1(
    uint32_t handle, const ScriptSaberGameNotification *notification);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_reset_song_v1(uint32_t handle);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_song_time_v1(uint32_t handle, double *time_s);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_song_context_v1(
    uint32_t handle, const ScriptSaberFrameSample *frame, ScriptSaberSongContext *out);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_evaluate_frame_v1(
    uint32_t handle, uint32_t content_kind, const ScriptSaberFrameSample *frame, ScriptSaberEvaluatedPaint *paints,
    uint32_t capacity, uint32_t *count);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_reset_trails_v1(uint32_t handle, uint32_t content_kind);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_trail_geometry_v1(
    uint32_t handle, uint32_t content_kind, uint32_t hand, uint32_t index, const ScriptSaberTrailFrame *frame,
    const ScriptSaberTrailProjection *projection, ScriptSaberTrailSection *sections,
    uint32_t capacity, uint32_t *count);
ScriptSaberStatus SCRIPTSABER_CALL scriptsaber_trail_colors_v1(
    uint32_t handle, uint32_t content_kind, uint32_t index, const ScriptSaberFrameSample *frame, uint32_t player_color,
    const float *ages, uint32_t age_count, ScriptSaberTrailColorSample *colors,
    uint32_t capacity, uint32_t *count);

#ifdef __cplusplus
}
#endif

#endif
