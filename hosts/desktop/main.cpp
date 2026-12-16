#include "pipe.h"

#include <imm.h>
#include <shellapi.h>
#include <windowsx.h>

#include <algorithm>
#include <chrono>

namespace desktop {
namespace {
enum class Mode { Gui, Live, Batch, AiGuide, Help };

struct Options {
    Mode mode = Mode::Gui;
    std::wstring pipe = L"desktop";
    fs::path folder;
    fs::path game;
    fs::path json;
    uint32_t width = 960;
    uint32_t height = 600;
    float dpi = 1.0f;
    bool hidden = false;
    JsonArray commands;
};

constexpr std::wstring_view usage = LR"(ScriptSaber.exe [gui] [--folder DIR | --beat-saber DIR] [--pipe NAME] [--size WIDTH HEIGHT] [--hidden]
ScriptSaber.exe live [--pipe NAME] [--json FILE] COMMAND [--then COMMAND ...]
ScriptSaber.exe batch [--folder DIR | --beat-saber DIR] [--size WIDTH HEIGHT] [--dpi SCALE] [--json FILE] COMMAND [--then COMMAND ...]
ScriptSaber.exe ai-guide [--pipe NAME]

Commands: list, folder DIR, beat-saber DIR, select ID,
          save NAME.scriptsaber INPUT_FILE, preview-colors LEFT RIGHT, notify EVENT SECONDS HAND_OR_COMBO,
          frame SECONDS SPEED, reset-song,
          studio open FILE, studio diagnostics, studio steps, studio step N|last,
          studio save|revert,
          ai get [--fields CSV], ai diagnostics, ai bounds [all|blade|grip|PART],
          ai new [NAME], ai save [NAME], ai write --stdin|--file FILE, ai complete LINE COL, ai step N|last|PART,
          ai rotate DEG, ai swing stop|play [BPM] [advance SECONDS], ai event EVENT [left|right],
          ai combo N, ai capture [focus all|blade|grip|PART|z=LENGTH|z=MIN..MAX] [zoom FACTOR] [hand both|left|right] [pitch DEG]
          [view front|side|top|bottom|iso] [angle DEG] [mode 3d|section|texture|material]
          [step N|last|PART] [swing BPM SECONDS] [highlight] [isolate] [size N|WxH] --out OUTPUT.png,
          click X Y, move X Y, press X Y, release X Y, scroll X Y DELTA, key KEY, text TEXT,
          text-file FILE, preedit TEXT, advance SECONDS, focus-lost, state, status, capture OUTPUT.png, quit (live only)
)";

uint32_t dimension(std::wstring_view value) {
    size_t parsed = 0;
    const auto size = std::stoul(std::wstring(value), &parsed);
    if (parsed != value.size() || size == 0 || size > 8192) throw std::runtime_error("Expected a size between 1 and 8192 pixels");
    return size;
}

std::string read_stdin() {
    const auto input = GetStdHandle(STD_INPUT_HANDLE);
    if (!input || input == INVALID_HANDLE_VALUE) throw std::runtime_error("Standard input is unavailable");
    std::string text;
    char buffer[8192];
    for (;;) {
        DWORD count = 0;
        if (!ReadFile(input, buffer, sizeof(buffer), &count, nullptr)) {
            const auto error = GetLastError();
            if (error != ERROR_BROKEN_PIPE && error != ERROR_HANDLE_EOF) win_error("Read standard input", error);
            break;
        }
        if (!count) break;
        if (text.size() + count > io_limit) throw std::runtime_error("Standard input exceeds 2 MiB");
        text.append(buffer, count);
    }
    return text;
}

JsonArray parse_ai_command(const std::vector<std::wstring>& values) {
    if (values.empty()) throw std::runtime_error("Expected an AI command");
    std::wstring command = values.front();
    if (command.empty() || command.find_first_of(L" \t\r\n\v\f") != std::wstring::npos) {
        throw std::runtime_error("Expected a single AI subcommand");
    }
    std::wstring source;
    std::wstring output;
    if (command == L"write") {
        if (values.size() == 2 && values[1] == L"--stdin") source = utf16(read_stdin());
        else if (values.size() == 3 && values[1] == L"--file") source = utf16(read_bytes(values[2], io_limit));
        else throw std::runtime_error("Use ai write --stdin or ai write --file FILE");
    } else if (command == L"new" || command == L"save") {
        if (values.size() > 2) throw std::runtime_error("Expected at most one filename");
        if (values.size() == 2) {
            const auto& filename = values[1];
            if (filename.empty() || filename.front() == L' ' || filename.back() == L' ' ||
                std::ranges::any_of(filename, [](wchar_t c) { return c < 32 || c == 127; })) {
                throw std::runtime_error("Expected a single .scriptsaber filename");
            }
            command += L" " + filename;
        }
    } else {
        const bool capture = command == L"capture";
        for (size_t i = 1; i < values.size(); ++i) {
            if (capture && values[i] == L"--out") {
                if (!output.empty() || i + 1 == values.size() || values[i + 1].empty() ||
                    values[i + 1].starts_with(L"--")) {
                    throw std::runtime_error("Expected one --out OUTPUT.png");
                }
                output = fs::absolute(values[++i]).native();
            } else {
                command += L" " + values[i];
            }
        }
        if (capture && output.empty()) throw std::runtime_error("Use ai capture with --out OUTPUT.png");
    }
    JsonArray args;
    for (const auto& value : {std::wstring(L"ai"), command, source, output}) {
        args.Append(JsonValue::CreateStringValue(value));
    }
    return args;
}

void parse(Options& options) {
    int argc = 0;
    auto raw = CommandLineToArgvW(GetCommandLineW(), &argc);
    if (!raw) win_error("Read command arguments");
    std::unique_ptr<LPWSTR, decltype(&LocalFree)> argv(raw, LocalFree);
    int index = 1;
    if (index < argc) {
        const std::wstring_view start = raw[index];
        if (start == L"live") options.mode = Mode::Live;
        else if (start == L"batch") options.mode = Mode::Batch;
        else if (start == L"ai-guide") options.mode = Mode::AiGuide;
        else if (start == L"--help" || start == L"help") options.mode = Mode::Help;
        else if (start != L"gui" && !start.starts_with(L"--")) throw std::runtime_error("Unknown mode; use --help");
        if (start == L"gui" || options.mode != Mode::Gui) ++index;
    }
    auto next = [&]() -> std::wstring_view {
        if (index >= argc) throw std::runtime_error("Missing option argument");
        return raw[index++];
    };
    while (index < argc && std::wstring_view(raw[index]).starts_with(L"--")) {
        const auto option = next();
        const bool workspace = options.mode == Mode::Gui || options.mode == Mode::Batch;
        if (option == L"--folder" && workspace) options.folder = next();
        else if (option == L"--beat-saber" && workspace) options.game = next();
        else if (option == L"--pipe" && options.mode != Mode::Batch) options.pipe = next();
        else if (option == L"--json" && (options.mode == Mode::Batch || options.mode == Mode::Live)) {
            options.json = fs::absolute(next());
        } else if (option == L"--size" && workspace) {
            options.width = dimension(next());
            options.height = dimension(next());
        } else if (option == L"--dpi" && options.mode == Mode::Batch) {
            const auto value = next();
            size_t length = 0;
            options.dpi = std::stof(std::wstring(value), &length);
            if (length != value.size() || !(options.dpi >= 0.5f && options.dpi <= 8.0f)) {
                throw std::runtime_error("Expected a DPI scale between 0.5 and 8");
            }
        } else if (option == L"--hidden" && options.mode == Mode::Gui) options.hidden = true;
        else throw std::runtime_error("Unknown option for this mode: " + utf8(option));
    }
    if (!options.folder.empty() && !options.game.empty()) throw std::runtime_error("Choose one starting folder");
    if (options.mode != Mode::Live && options.mode != Mode::Batch) {
        if (index != argc) throw std::runtime_error("Unexpected command arguments");
        return;
    }
    while (index < argc) {
        const auto op = next();
        if (op == L"--then") throw std::runtime_error("Expected a command before --then");
        std::vector<std::wstring> values;
        while (index < argc && std::wstring_view(raw[index]) != L"--then") values.emplace_back(next());
        if (op == L"save" && values.size() == 2) values[1] = utf16(read_bytes(values[1], source_limit));
        if ((op == L"capture" || op == L"folder" || op == L"beat-saber" || op == L"text-file") && values.size() == 1) {
            values[0] = fs::absolute(values[0]).native();
        }
        if (op == L"studio" && values.size() == 2 && values[0] == L"open") {
            values[1] = fs::absolute(values[1]).native();
        }
        if (op == L"ai") {
            options.commands.Append(parse_ai_command(values));
        } else {
            JsonArray command;
            command.Append(JsonValue::CreateStringValue(op));
            for (const auto& value : values) command.Append(JsonValue::CreateStringValue(value));
            options.commands.Append(command);
        }
        if (index < argc && ++index == argc) throw std::runtime_error("Expected another command after --then");
    }
}

void initialize(Desktop& desktop, const Options& options) {
    if (!options.folder.empty()) desktop.set_folder(options.folder);
    else {
        auto game = options.game.empty() ? default_game() : options.game;
        if (!game.empty()) desktop.set_game(game);
        else desktop.set_default_folder();
    }
    desktop.frame(0);
}

bool emit(std::wstring_view text) {
    const auto handle = GetStdHandle(STD_OUTPUT_HANDLE);
    if (!handle || handle == INVALID_HANDLE_VALUE) return false;
    DWORD mode = 0;
    DWORD written = 0;
    if (GetConsoleMode(handle, &mode)) {
        return WriteConsoleW(handle, text.data(), static_cast<DWORD>(text.size()), &written, nullptr) &&
            written == text.size();
    }
    auto data = utf8(text);
    return WriteFile(handle, data.data(), static_cast<DWORD>(data.size()), &written, nullptr) && written == data.size();
}

struct ImeContext {
    explicit ImeContext(HWND window) : window(window), value(ImmGetContext(window)) {}
    ~ImeContext() { if (value) ImmReleaseContext(window, value); }
    HWND window;
    HIMC value;
};

struct Window {
    Desktop* desktop = nullptr;
    std::exception_ptr error;
    POINT caret{};
    wchar_t high_surrogate = 0;
    bool repaint = false;
    bool tracking = false;
    bool pressed = false;
    bool ime_enabled = true;

    void sync_ime(HWND window) {
        const bool enable = desktop->text_focused();
        if (enable == ime_enabled) return;
        ImmAssociateContextEx(window, nullptr, enable ? IACE_DEFAULT : 0);
        ime_enabled = enable;
    }

    void character(wchar_t code) {
        if (GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0) return;
        if (code < 0x20 || code == 0x7f) return;
        if (code >= 0xd800 && code <= 0xdbff) {
            high_surrogate = code;
            return;
        }
        if (code >= 0xdc00 && code <= 0xdfff) {
            if (high_surrogate) {
                const wchar_t pair[]{high_surrogate, code};
                desktop->input(SCRIPTSABER_INPUT_TEXT, 0, 0, 0, 0, utf8({pair, 2}));
            }
        } else {
            desktop->input(SCRIPTSABER_INPUT_TEXT, 0, 0, 0, 0, utf8({&code, 1}));
        }
        high_surrogate = 0;
    }

    void composition(HWND window, DWORD part, uint32_t kind) {
        ImeContext ime(window);
        if (!ime.value) return;
        auto length = ImmGetCompositionStringW(ime.value, part, nullptr, 0);
        if (length < 0) return;
        std::wstring wide(length / sizeof(wchar_t), L'\0');
        if (length && ImmGetCompositionStringW(ime.value, part, wide.data(), length) != length) return;
        if (wide.size() > 512) {
            wide.resize(512);
            if (wide.back() >= 0xd800 && wide.back() <= 0xdbff) wide.pop_back();
        }
        desktop->input(kind, 0, 0, 0, 0, utf8(wide));
    }

    void position_ime(HWND window) {
        ImeContext ime(window);
        if (!ime.value) return;
        COMPOSITIONFORM composition{};
        composition.dwStyle = CFS_POINT;
        composition.ptCurrentPos = caret;
        ImmSetCompositionWindow(ime.value, &composition);
        CANDIDATEFORM candidate{};
        candidate.dwStyle = CFS_CANDIDATEPOS;
        candidate.ptCurrentPos = {caret.x, caret.y + MulDiv(22, GetDpiForWindow(window), 96)};
        ImmSetCandidateWindow(ime.value, &candidate);
    }
};

uint32_t key_code(WPARAM virtual_key) {
    const bool shift = GetKeyState(VK_SHIFT) < 0;
    const bool control = GetKeyState(VK_CONTROL) < 0;
    switch (virtual_key) {
    case VK_BACK: return SCRIPTSABER_KEY_BACKSPACE;
    case VK_DELETE: return SCRIPTSABER_KEY_DELETE;
    case VK_LEFT: return shift ? SCRIPTSABER_KEY_SELECT_LEFT : SCRIPTSABER_KEY_LEFT;
    case VK_RIGHT: return shift ? SCRIPTSABER_KEY_SELECT_RIGHT : SCRIPTSABER_KEY_RIGHT;
    case VK_UP: return shift ? SCRIPTSABER_KEY_SELECT_UP : SCRIPTSABER_KEY_UP;
    case VK_DOWN: return shift ? SCRIPTSABER_KEY_SELECT_DOWN : SCRIPTSABER_KEY_DOWN;
    case VK_HOME: return shift ? SCRIPTSABER_KEY_SELECT_HOME : SCRIPTSABER_KEY_HOME;
    case VK_END: return shift ? SCRIPTSABER_KEY_SELECT_END : SCRIPTSABER_KEY_END;
    case VK_RETURN: return SCRIPTSABER_KEY_ENTER;
    case VK_F2: return SCRIPTSABER_KEY_EDIT_VALUE;
    case VK_ESCAPE: return SCRIPTSABER_KEY_ESCAPE;
    case VK_SPACE: return control ? SCRIPTSABER_KEY_COMPLETE : 0;
    case VK_TAB: return SCRIPTSABER_KEY_TAB;
    case 'A': return control ? SCRIPTSABER_KEY_SELECT_ALL : 0;
    case 'C': return control ? SCRIPTSABER_KEY_COPY : 0;
    case 'V': return control ? SCRIPTSABER_KEY_PASTE : 0;
    case 'X': return control ? SCRIPTSABER_KEY_CUT : 0;
    case 'Y': return control ? SCRIPTSABER_KEY_REDO : 0;
    case 'Z': return control ? (shift ? SCRIPTSABER_KEY_REDO : SCRIPTSABER_KEY_UNDO) : 0;
    default: return 0;
    }
}

LRESULT CALLBACK window_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_NCCREATE) {
        const auto creation = reinterpret_cast<const CREATESTRUCTW*>(lparam);
        SetWindowLongPtrW(window, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(creation->lpCreateParams));
    }
    auto state = reinterpret_cast<Window*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (message == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    if (!state || !state->desktop) return DefWindowProcW(window, message, wparam, lparam);
    auto& desktop = *state->desktop;
    try {
        switch (message) {
        case WM_PAINT: {
            PAINTSTRUCT paint{};
            BeginPaint(window, &paint);
            EndPaint(window, &paint);
            state->repaint = true;
            return 0;
        }
        case WM_ERASEBKGND: return 1;
        case WM_SIZE:
            if (wparam != SIZE_MINIMIZED) desktop.resize(LOWORD(lparam), HIWORD(lparam), GetDpiForWindow(window) / 96.0f);
            return 0;
        case WM_DPICHANGED: {
            const auto size = reinterpret_cast<const RECT*>(lparam);
            SetWindowPos(window, nullptr, size->left, size->top, size->right - size->left, size->bottom - size->top,
                         SWP_NOZORDER | SWP_NOACTIVATE);
            return 0;
        }
        case WM_MOUSEMOVE:
            if (!state->tracking) {
                TRACKMOUSEEVENT track{sizeof(TRACKMOUSEEVENT), TME_LEAVE, window, 0};
                state->tracking = TrackMouseEvent(&track) != FALSE;
            }
            desktop.pointer(SCRIPTSABER_INPUT_MOVE, GET_X_LPARAM(lparam), GET_Y_LPARAM(lparam));
            return 0;
        case WM_MOUSELEAVE:
            state->tracking = false;
            if (!state->pressed) desktop.input(SCRIPTSABER_INPUT_MOVE, 0, -1, -1);
            return 0;
        case WM_LBUTTONDOWN:
            SetFocus(window);
            SetCapture(window);
            state->pressed = true;
            state->caret = {GET_X_LPARAM(lparam), GET_Y_LPARAM(lparam)};
            desktop.pointer(SCRIPTSABER_INPUT_PRESS, state->caret.x, state->caret.y);
            return 0;
        case WM_LBUTTONUP:
            desktop.pointer(SCRIPTSABER_INPUT_RELEASE, GET_X_LPARAM(lparam), GET_Y_LPARAM(lparam));
            state->pressed = false;
            if (GetCapture() == window) ReleaseCapture();
            return 0;
        case WM_MOUSEWHEEL: {
            POINT point{GET_X_LPARAM(lparam), GET_Y_LPARAM(lparam)};
            ScreenToClient(window, &point);
            UINT lines = 3;
            SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &lines, 0);
            const auto logical = lines == WHEEL_PAGESCROLL ? 300.0f : static_cast<float>(lines) * 30.0f;
            desktop.pointer(SCRIPTSABER_INPUT_SCROLL, point.x, point.y,
                            -GET_WHEEL_DELTA_WPARAM(wparam) * logical / WHEEL_DELTA);
            return 0;
        }
        case WM_CAPTURECHANGED:
            if (!state->pressed) break;
            state->pressed = false;
            [[fallthrough]];
        case WM_KILLFOCUS:
            state->high_surrogate = 0;
            desktop.input(SCRIPTSABER_INPUT_FOCUS_LOST);
            return 0;
        case WM_KEYDOWN:
            if (auto key = key_code(wparam)) {
                desktop.input(SCRIPTSABER_INPUT_KEY, key);
                return 0;
            }
            break;
        case WM_CHAR:
            state->character(static_cast<wchar_t>(wparam));
            return 0;
        case WM_IME_SETCONTEXT:
            return DefWindowProcW(window, message, wparam, lparam & ~ISC_SHOWUICOMPOSITIONWINDOW);
        case WM_IME_STARTCOMPOSITION:
            state->position_ime(window);
            return 0;
        case WM_IME_COMPOSITION:
            if (lparam & GCS_RESULTSTR) {
                state->composition(window, GCS_RESULTSTR, SCRIPTSABER_INPUT_TEXT);
                desktop.input(SCRIPTSABER_INPUT_PREEDIT);
            }
            if (lparam & GCS_COMPSTR) state->composition(window, GCS_COMPSTR, SCRIPTSABER_INPUT_PREEDIT);
            return 0;
        case WM_IME_ENDCOMPOSITION:
            desktop.input(SCRIPTSABER_INPUT_PREEDIT);
            return 0;
        }
    } catch (...) {
        state->error = std::current_exception();
        PostQuitMessage(1);
        return 0;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

struct WindowOwner {
    HWND window;
    ~WindowOwner() {
        if (IsWindow(window)) {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            DestroyWindow(window);
        }
    }
};

int run_gui(const Options& options, HINSTANCE module) {
    constexpr wchar_t window_class[] = L"ScriptSaber.Desktop";
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    WNDCLASSW wc{};
    wc.lpfnWndProc = window_proc;
    wc.hInstance = module;
    wc.lpszClassName = window_class;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    if (!RegisterClassW(&wc)) win_error("Register ScriptSaber window");
    constexpr DWORD style = WS_OVERLAPPEDWINDOW;
    RECT size{0, 0, static_cast<LONG>(options.width), static_cast<LONG>(options.height)};
    if (!AdjustWindowRectExForDpi(&size, style, FALSE, 0, GetDpiForSystem())) win_error("Size ScriptSaber window");
    Window state;
    WindowOwner owner{CreateWindowExW(0, window_class, L"ScriptSaber", style, CW_USEDEFAULT, CW_USEDEFAULT,
                                      size.right - size.left, size.bottom - size.top, nullptr, nullptr, module, &state)};
    const auto window = owner.window;
    if (!window) win_error("Create ScriptSaber window");
    RECT bounds{};
    if (!GetClientRect(window, &bounds)) win_error("Measure window viewport");
    Desktop desktop(window, bounds.right, bounds.bottom, GetDpiForWindow(window) / 96.0f, !options.hidden, options.pipe);
    initialize(desktop, options);
    PipeServer pipe(options.pipe);
    state.desktop = &desktop;
    if (!options.hidden) ShowWindow(window, SW_SHOW);
    using Clock = std::chrono::steady_clock;
    auto previous = Clock::now();
    const auto completions = pipe.event();
    while (true) {
        MSG message{};
        for (int index = 0; index < 64 && PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE); ++index) {
            if (message.message == WM_QUIT) {
                state.desktop = nullptr;
                if (state.error) std::rethrow_exception(state.error);
                return static_cast<int>(message.wParam);
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        const auto now = Clock::now();
        desktop.frame(std::chrono::duration<float>(now - previous).count(), std::exchange(state.repaint, false));
        state.sync_ime(window);
        previous = now;
        const auto wake = MsgWaitForMultipleObjectsEx(1, &completions, 16, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        if (wake == WAIT_FAILED) win_error("Wait for window events");
        if ((wake == WAIT_OBJECT_0 && pipe.advance(desktop)) || pipe.check_timeout()) {
            state.desktop = nullptr;
            return 0;
        }
    }
}
}
}

int WINAPI wWinMain(HINSTANCE module, HINSTANCE, PWSTR, int) {
    using namespace desktop;
    // Preserve redirected stdout. In an interactive shell a GUI executable may have no console yet.
    if (!GetStdHandle(STD_OUTPUT_HANDLE)) AttachConsole(ATTACH_PARENT_PROCESS);
    winrt::init_apartment(winrt::apartment_type::single_threaded);
    Options options;
    JsonObject response;
    try {
        parse(options);
        if (options.mode == Mode::Help) {
            const auto help = std::wstring(usage) + L"Keys: " + key_names() + L"\n";
            if (!emit(help)) MessageBoxW(nullptr, help.c_str(), L"ScriptSaber commands", MB_OK);
            return 0;
        }
        if (options.mode == Mode::Gui) return run_gui(options, module);
        if (options.mode == Mode::AiGuide) {
            Runtime runtime;
            configure_ai_host(runtime, options.pipe);
            const auto guide = runtime.studio_command("ai-guide", "").GetObject().GetNamedString(L"guide");
            if (!emit(std::wstring(guide) + L"\n")) throw std::runtime_error("Write AI guide to standard output");
            return 0;
        }
        if (options.mode == Mode::Live) {
            response = send_commands(options.pipe, options.commands);
        } else {
            Desktop desktop(nullptr, options.width, options.height, options.dpi, false, options.pipe);
            initialize(desktop, options);
            bool quit = false;
            response = desktop.execute(options.commands, quit);
        }
        if (!options.json.empty()) write_bytes(options.json, utf8(response.Stringify()) + "\n");
    } catch (...) {
        response = error_response(failure_message());
        if (!options.json.empty()) {
            try {
                write_bytes(options.json, utf8(response.Stringify()) + "\n");
            } catch (...) {
                response.SetNamedValue(L"jsonError", JsonValue::CreateStringValue(utf16(failure_message())));
            }
        }
    }
    const bool ok = response.GetNamedBoolean(L"ok");
    if (!emit(std::wstring(response.Stringify()) + L"\n") && !ok && options.mode == Mode::Gui && !options.hidden) {
        MessageBoxW(nullptr, response.GetNamedString(L"error").c_str(), L"ScriptSaber", MB_ICONERROR | MB_OK);
    }
    return ok ? 0 : 1;
}
