pub const MAX_TRAIL_SAMPLES: usize = 240;
pub const MAX_TRAIL_DEPTH: u32 = 3;

abi_values! {
    enum Status as Status {
        Ok: OK = 0,
        BufferTooSmall: BUFFER_TOO_SMALL = 1,
        InvalidSource: INVALID_SOURCE = 2,
        InvalidState: INVALID_STATE = 3,
        InvalidArgument: INVALID_ARGUMENT = 4,
        InternalError: INTERNAL_ERROR = 5,
        NotFound: NOT_FOUND = 6,
    }
    enum HostKind as HostKind {
        Vr: HOST_VR = 0,
        Desktop: HOST_DESKTOP = 1,
        Web: HOST_WEB = 2,
        VrSolo: HOST_VR_SOLO = 3,
    }
    enum Pane as Pane {
        Main: PANE_MAIN = 0,
        Left: PANE_LEFT = 1,
        Right: PANE_RIGHT = 2,
    }
    enum InputKind as InputKind {
        Move: INPUT_MOVE = 0,
        Press: INPUT_PRESS = 1,
        Release: INPUT_RELEASE = 2,
        Scroll: INPUT_SCROLL = 3,
        Key: INPUT_KEY = 4,
        Text: INPUT_TEXT = 5,
        Preedit: INPUT_PREEDIT = 6,
        FocusLost: INPUT_FOCUS_LOST = 7,
        RotationAxis: INPUT_ROTATION_AXIS = 8,
        ZoomAxis: INPUT_ZOOM_AXIS = 9,
    }
    enum KeyCode {
        Backspace: KEY_BACKSPACE = 1,
        Delete: KEY_DELETE = 2,
        Left: KEY_LEFT = 3,
        Right: KEY_RIGHT = 4,
        Home: KEY_HOME = 5,
        End: KEY_END = 6,
        Enter: KEY_ENTER = 7,
        Escape: KEY_ESCAPE = 8,
        Copy: KEY_COPY = 9,
        Paste: KEY_PASTE = 10,
        Up: KEY_UP = 11,
        Down: KEY_DOWN = 12,
        SelectAll: KEY_SELECT_ALL = 13,
        Undo: KEY_UNDO = 14,
        Redo: KEY_REDO = 15,
        Complete: KEY_COMPLETE = 16,
        Tab: KEY_TAB = 17,
        Cut: KEY_CUT = 18,
        SelectLeft: KEY_SELECT_LEFT = 19,
        SelectRight: KEY_SELECT_RIGHT = 20,
        SelectUp: KEY_SELECT_UP = 21,
        SelectDown: KEY_SELECT_DOWN = 22,
        SelectHome: KEY_SELECT_HOME = 23,
        SelectEnd: KEY_SELECT_END = 24,
        EditValue: KEY_EDIT_VALUE = 25,
    }
    enum PointerModifier {
        Ctrl: POINTER_CTRL = 1,
        Shift: POINTER_SHIFT = 2,
    }
    enum ActionKind as ActionKind {
        ChooseFolder: ACTION_CHOOSE_FOLDER = 1,
        ReadSource: ACTION_READ_SOURCE = 2,
        SaveState: ACTION_SAVE_STATE = 3,
        ReadClipboard: ACTION_READ_CLIPBOARD = 4,
        WriteClipboard: ACTION_WRITE_CLIPBOARD = 5,
        SaveSource: ACTION_SAVE_SOURCE = 6,
        SaveAdjusted: ACTION_SAVE_ADJUSTED = 7,
        CapturePreview: ACTION_CAPTURE_PREVIEW = 8,
    }
    enum IoResult {
        Success: IO_SUCCESS = 0,
        Canceled: IO_CANCELED = 1,
        Failed: IO_FAILED = 2,
    }
    enum StepFlag as StepFlags {
        MainUi: STEP_UI_CHANGED = 1,
        Scene: STEP_SCENE_CHANGED = 2,
        LeftUi: STEP_LEFT_UI_CHANGED = 4,
        RightUi: STEP_RIGHT_UI_CHANGED = 8,
    }
    enum UiKind {
        Solid: UI_SOLID = 0,
        Sdf: UI_SDF = 1,
        Texture: UI_TEXTURE = 2,
        Panel: UI_PANEL = 3,
    }
    enum MeshKind as MeshKind {
        Blade: MESH_BLADE = 0,
        Grip: MESH_GRIP = 1,
    }
    enum PreviewHand {
        Both: PREVIEW_BOTH = 0,
        Right: PREVIEW_RIGHT = 1,
        Left: PREVIEW_LEFT = 2,
    }
    enum ContentKind as ContentKind {
        Active: CONTENT_ACTIVE = 0,
        Preview: CONTENT_PREVIEW = 1,
    }
    enum Hand {
        Left: HAND_LEFT = 0,
        Right: HAND_RIGHT = 1,
        Song: HAND_SONG = 2,
    }
    enum FrameEventCode as FrameEvent {
        None: LATEST_NONE = 0,
        NoteCut: EVENT_NOTE_CUT = 1,
        WrongDirection: EVENT_WRONG_DIRECTION = 2,
        WrongHand: EVENT_WRONG_HAND = 3,
        BombCut: EVENT_BOMB_CUT = 4,
        FullCombo: EVENT_FULL_COMBO = 5,
    }
    enum ColorSource as BladeColorSource {
        FixedSrgb: COLOR_FIXED = 0,
        PlayerColor: COLOR_PLAYER = 1,
    }
    enum TextureKind as ColorTextureKind {
        None: TEXTURE_NONE = 0,
        Stripes: TEXTURE_STRIPES = 1,
        Noise: TEXTURE_NOISE = 2,
    }
    enum TextureAxis {
        U: TEXTURE_U = 0,
        V: TEXTURE_V = 1,
    }
    enum PaintTarget {
        Mesh: PAINT_MESH = 0,
        Trail: PAINT_TRAIL = 1,
    }
    enum TrailKind as TrailKind {
        Stock: TRAIL_STOCK = 0,
        Plane: TRAIL_PLANE = 1,
        Line: TRAIL_LINE = 2,
    }
    enum TrailBlend as TrailBlend {
        Additive: BLEND_ADDITIVE = 0,
        Alpha: BLEND_ALPHA = 1,
    }

    const EVENT_COMBO: u32 = 0;
    const FRAME_EVENT_COUNT: usize = EVENT_FULL_COMBO as usize;
    const NO_ATLAS_PAGE: u32 = u32::MAX;
    const ALLOC_ALIGN: usize = 16;
    const MAX_SOURCE_BYTES: usize = 65_536;
    const MAX_IO_BYTES: u32 = 2 * 1024 * 1024;
    const MAX_CATALOG_ENTRIES: usize = 4096;
    const MAX_ID_BYTES: u32 = 4096;
    const MAX_TRAIL_AGES: u32 = 65_536;
    const MAX_TRAIL_SECTIONS: usize = 1 + (MAX_TRAIL_SAMPLES - 1) * (1 << MAX_TRAIL_DEPTH);
    const MAX_FRAME_STEPS: usize = 128;
    const VIEWER_LEFT_RGBA: u32 = u32::from_le_bytes([234, 71, 85, 255]);
    const VIEWER_RIGHT_RGBA: u32 = u32::from_le_bytes([95, 190, 255, 255]);
    const MAX_PENDING_ACTIONS: usize = 128;
    const MIN_CAPTURE_DIMENSION: u32 = 256;
    const MAX_CAPTURE_DIMENSION: u32 = 2048;
    const MAX_GRADIENT_STOPS: usize = 4;
    const ATLAS_SIZE: usize = 1024;
}

impl Pane {
    pub const ALL: [Self; 3] = [Self::Main, Self::Left, Self::Right];

    pub const fn flag(self) -> u32 {
        match self {
            Self::Main => STEP_UI_CHANGED,
            Self::Left => STEP_LEFT_UI_CHANGED,
            Self::Right => STEP_RIGHT_UI_CHANGED,
        }
    }
}
