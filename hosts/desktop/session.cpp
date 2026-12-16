#include "session.h"

#include <shobjidl.h>
#include <shlobj.h>

#include <algorithm>
#include <charconv>
#include <cmath>
#include <exception>
#include <optional>

namespace desktop {
namespace {
constexpr wchar_t state_file[] = L"runtime-state.json";
constexpr wchar_t adjusted_dir[] = L"adjusted";
constexpr std::string_view default_state = R"({"version":1})";

bool same_name(std::wstring_view a, std::wstring_view b) {
    return CompareStringOrdinal(a.data(), static_cast<int>(a.size()), b.data(), static_cast<int>(b.size()), TRUE)
        == CSTR_EQUAL;
}

bool source_name(const fs::path& path) { return same_name(path.extension().native(), L".scriptsaber"); }

bool valid_parent(std::wstring_view id) {
    return id.size() == 64 && std::ranges::all_of(id, [](wchar_t c) {
        return (c >= L'0' && c <= L'9') || (c >= L'a' && c <= L'f');
    });
}

fs::path checked_source(std::wstring_view id) {
    if (id.empty() || id.size() > 255 || id.back() == L'.' || id.back() == L' ' ||
        std::ranges::any_of(id, [](wchar_t c) { return c < 32 || std::wstring_view(L"<>:\"/\\|?*").find(c) != std::wstring_view::npos; }) ||
        !source_name(id)) throw std::runtime_error("Expected a single .scriptsaber filename in the selected folder");

    const auto device = id.substr(0, id.find(L'.'));
    for (auto name : {L"CON", L"PRN", L"AUX", L"NUL", L"CONIN$", L"CONOUT$"}) {
        if (same_name(device, name)) throw std::runtime_error("Reserved Windows filename");
    }
    if (device.size() == 4 && (same_name(device.substr(0, 3), L"COM") || same_name(device.substr(0, 3), L"LPT")) &&
        std::wstring_view(L"123456789\u00b9\u00b2\u00b3").find(device[3]) != std::wstring_view::npos) {
        throw std::runtime_error("Reserved Windows filename");
    }
    return id;
}

std::wstring pretty(const fs::path& path) {
    const auto& name = path.native();
    if (name.starts_with(L"\\\\?\\UNC\\")) return L"\\\\" + name.substr(8);
    if (name.starts_with(L"\\\\?\\")) return name.substr(4);
    return name;
}

std::optional<std::string> saved_state(const fs::path& folder) {
    const auto path = folder / state_file;
    if (GetFileAttributesW(path.c_str()) == INVALID_FILE_ATTRIBUTES) {
        auto error = GetLastError();
        if (error == ERROR_FILE_NOT_FOUND) return std::nullopt;
        win_error("Inspect settings file", error);
    }
    return read_bytes(path, io_limit);
}

void ensure_subdirectory(const fs::path& path) {
    if (!CreateDirectoryW(path.c_str(), nullptr) && GetLastError() != ERROR_ALREADY_EXISTS) {
        win_error("Create " + utf8(path.native()));
    }
}

std::optional<SourceDirectory> adjusted_directory(const fs::path& folder, bool create = false) {
    const auto path = folder / adjusted_dir;
    if (create) ensure_subdirectory(path);
    if (GetFileAttributesW(path.c_str()) == INVALID_FILE_ATTRIBUTES) {
        const auto error = GetLastError();
        if (!create && error == ERROR_FILE_NOT_FOUND) return std::nullopt;
        win_error("Inspect adjusted source folder", error);
    }
    return std::optional<SourceDirectory>(std::in_place, path, false);
}

void save_in_folder(const fs::path& path, std::string_view bytes) {
    const auto attributes = GetFileAttributesW(path.c_str());
    if (attributes == INVALID_FILE_ATTRIBUTES) {
        const auto error = GetLastError();
        if (error != ERROR_FILE_NOT_FOUND) win_error("Inspect save destination", error);
    } else if (attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) {
        throw std::runtime_error("Expected a regular destination file in the selected folder");
    }
    write_bytes(path, bytes);
}

std::optional<fs::path> pick_folder(HWND owner) {
    winrt::com_ptr<IFileOpenDialog> dialog;
    check_hresult(CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER,
                                  IID_PPV_ARGS(dialog.put())), "Create folder picker");
    FILEOPENDIALOGOPTIONS options{};
    check_hresult(dialog->GetOptions(&options), "Read folder picker options");
    check_hresult(dialog->SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST),
                  "Configure folder picker");
    const auto result = dialog->Show(owner);
    if (result == HRESULT_FROM_WIN32(ERROR_CANCELLED)) return std::nullopt;
    check_hresult(result, "Choose a folder");
    winrt::com_ptr<IShellItem> item;
    check_hresult(dialog->GetResult(item.put()), "Get selected folder");
    PWSTR raw = nullptr;
    check_hresult(item->GetDisplayName(SIGDN_FILESYSPATH, &raw), "Resolve selected folder");
    std::unique_ptr<wchar_t, decltype(&CoTaskMemFree)> path(raw, CoTaskMemFree);
    return fs::path(path.get());
}

struct Clipboard {
    explicit Clipboard(HWND owner) { if (!OpenClipboard(owner)) win_error("Open clipboard"); }
    ~Clipboard() { CloseClipboard(); }
};

std::string read_clipboard(HWND owner) {
    Clipboard clipboard(owner);
    if (!IsClipboardFormatAvailable(CF_UNICODETEXT)) return {};
    auto data = GetClipboardData(CF_UNICODETEXT);
    if (!data) win_error("Read clipboard");
    auto text = static_cast<const wchar_t*>(GlobalLock(data));
    if (!text) win_error("Lock clipboard text");
    try {
        const auto capacity = std::min(GlobalSize(data) / sizeof(wchar_t), size_t{io_limit + 1});
        const auto length = wcsnlen(text, capacity);
        if (length > io_limit) throw std::runtime_error("Clipboard text exceeds 2 MiB");
        auto result = utf8({text, length});
        if (result.size() > io_limit) throw std::runtime_error("Clipboard text exceeds 2 MiB");
        GlobalUnlock(data);
        return result;
    } catch (...) {
        GlobalUnlock(data);
        throw;
    }
}

class ClipboardData {
public:
    explicit ClipboardData(size_t size) : data_(GlobalAlloc(GMEM_MOVEABLE, size), GlobalFree) {
        if (!data_) win_error("Allocate clipboard data");
    }

    template<class Fill>
    void fill(Fill copy) {
        auto bytes = static_cast<uint8_t*>(GlobalLock(data_.get()));
        if (!bytes) win_error("Lock clipboard data");
        copy(bytes);
        GlobalUnlock(data_.get());
    }

    void publish(UINT format) {
        if (!SetClipboardData(format, data_.get())) win_error("Write clipboard");
        data_.release();
    }

private:
    std::unique_ptr<void, decltype(&GlobalFree)> data_;
};

void write_clipboard(HWND owner, const std::string& text) {
    const auto wide = utf16(text);
    const auto bytes = (wide.size() + 1) * sizeof(wchar_t);
    ClipboardData data(bytes);
    data.fill([&](uint8_t* dest) { memcpy(dest, wide.c_str(), bytes); });
    Clipboard clipboard(owner);
    if (!EmptyClipboard()) win_error("Empty clipboard");
    data.publish(CF_UNICODETEXT);
}

void write_clipboard_image(HWND owner, const std::string& png_bytes, const BgraImage& image) {
    const auto png_format = RegisterClipboardFormatW(L"PNG");
    if (!png_format) win_error("Register PNG clipboard format");
    ClipboardData png(png_bytes.size());
    png.fill([&](uint8_t* dest) { memcpy(dest, png_bytes.data(), png_bytes.size()); });

    BITMAPINFOHEADER header{};
    header.biSize = sizeof(header);
    header.biWidth = static_cast<LONG>(image.width);
    header.biHeight = static_cast<LONG>(image.height);
    header.biPlanes = 1;
    header.biBitCount = 32;
    header.biCompression = BI_RGB;
    header.biSizeImage = static_cast<DWORD>(image.pixels.size());
    ClipboardData dib(sizeof(header) + image.pixels.size());
    dib.fill([&](uint8_t* dest) {
        memcpy(dest, &header, sizeof(header));
        const size_t stride = static_cast<size_t>(image.width) * 4;
        for (uint32_t y = 0; y < image.height; ++y) {
            memcpy(dest + sizeof(header) + y * stride,
                   image.pixels.data() + (image.height - 1 - y) * stride, stride);
        }
    });
    Clipboard clipboard(owner);
    if (!EmptyClipboard()) win_error("Empty clipboard");
    png.publish(png_format);
    dib.publish(CF_DIB);
}

std::array<double, 4> preview_rect(const JsonArray& rect) {
    if (rect.Size() != 4) throw std::runtime_error("Expected a four-edge preview rectangle");
    return {rect.GetNumberAt(0), rect.GetNumberAt(1), rect.GetNumberAt(2), rect.GetNumberAt(3)};
}

std::optional<std::array<uint32_t, 2>> capture_size(const JsonObject& reply, std::wstring_view key) {
    if (!reply.HasKey(key)) return std::nullopt;
    const auto size = reply.GetNamedArray(key);
    if (size.Size() != 2) throw std::runtime_error("Expected two capture dimensions");
    std::array<uint32_t, 2> dimensions{};
    for (uint32_t i = 0; i < dimensions.size(); ++i) {
        const auto value = size.GetNumberAt(i);
        if (!std::isfinite(value) || value < SCRIPTSABER_MIN_CAPTURE_DIMENSION || value > SCRIPTSABER_MAX_CAPTURE_DIMENSION || std::floor(value) != value) {
            throw std::runtime_error("Invalid capture dimensions");
        }
        dimensions[i] = static_cast<uint32_t>(value);
    }
    return dimensions;
}

std::wstring arg(const JsonArray& args, uint32_t index) { return std::wstring(args.GetStringAt(index)); }

double number(const JsonArray& args, uint32_t index) {
    const auto text = arg(args, index);
    size_t parsed = 0;
    const auto value = std::stod(text, &parsed);
    if (parsed != text.size() || !std::isfinite(value)) throw std::runtime_error("Expected a finite number");
    return value;
}

uint32_t preview_color(std::wstring_view text) {
    auto digits = utf8(text.starts_with(L"#") ? text.substr(1) : text);
    uint32_t rgb = 0;
    const auto end = digits.data() + digits.size();
    const auto parsed = std::from_chars(digits.data(), end, rgb, 16);
    if (digits.size() != 6 || parsed.ec != std::errc{} || parsed.ptr != end) {
        throw std::runtime_error("Expected a preview color in RRGGBB format");
    }
    return 0xff000000 | ((rgb & 0xff) << 16) | (rgb & 0xff00) | (rgb >> 16);
}

void count(const JsonArray& args, uint32_t expected) {
    if (args.Size() != expected) throw std::runtime_error("Invalid argument count for " + utf8(arg(args, 0)));
}

struct Key { std::wstring_view name; uint32_t code; };
constexpr Key keys[]{
    {L"backspace", SCRIPTSABER_KEY_BACKSPACE},
    {L"delete", SCRIPTSABER_KEY_DELETE},
    {L"left", SCRIPTSABER_KEY_LEFT},
    {L"right", SCRIPTSABER_KEY_RIGHT},
    {L"home", SCRIPTSABER_KEY_HOME},
    {L"end", SCRIPTSABER_KEY_END},
    {L"enter", SCRIPTSABER_KEY_ENTER},
    {L"escape", SCRIPTSABER_KEY_ESCAPE},
    {L"f2", SCRIPTSABER_KEY_EDIT_VALUE},
    {L"copy", SCRIPTSABER_KEY_COPY},
    {L"paste", SCRIPTSABER_KEY_PASTE},
    {L"up", SCRIPTSABER_KEY_UP},
    {L"down", SCRIPTSABER_KEY_DOWN},
    {L"select-all", SCRIPTSABER_KEY_SELECT_ALL},
    {L"undo", SCRIPTSABER_KEY_UNDO},
    {L"redo", SCRIPTSABER_KEY_REDO},
    {L"complete", SCRIPTSABER_KEY_COMPLETE},
    {L"tab", SCRIPTSABER_KEY_TAB},
    {L"cut", SCRIPTSABER_KEY_CUT},
    {L"select-left", SCRIPTSABER_KEY_SELECT_LEFT},
    {L"select-right", SCRIPTSABER_KEY_SELECT_RIGHT},
    {L"select-up", SCRIPTSABER_KEY_SELECT_UP},
    {L"select-down", SCRIPTSABER_KEY_SELECT_DOWN},
    {L"select-home", SCRIPTSABER_KEY_SELECT_HOME},
    {L"select-end", SCRIPTSABER_KEY_SELECT_END},
};

uint32_t key(std::wstring_view name) {
    const auto match = std::ranges::find(keys, name, &Key::name);
    if (match == std::end(keys)) throw std::runtime_error("Unknown key name");
    return match->code;
}
}

std::wstring key_names() {
    std::wstring names;
    for (const auto& key : keys) {
        if (!names.empty()) names += L", ";
        names += key.name;
    }
    return names;
}

SourceDirectory::SourceDirectory(const fs::path& source, bool follow_links) {
    auto flags = FILE_FLAG_BACKUP_SEMANTICS;
    if (!follow_links) flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    handle.reset(CreateFileW(source.c_str(), FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                             OPEN_EXISTING, flags, nullptr));
    if (!handle) {
        const auto error = GetLastError();
        win_error("Open source folder " + utf8(source.native()), error);
    }
    BY_HANDLE_FILE_INFORMATION attributes{};
    if (!GetFileInformationByHandle(handle.get(), &attributes)) win_error("Inspect source folder");
    if (!(attributes.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) throw std::runtime_error("Expected a directory");
    if (!follow_links && attributes.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) {
        throw std::runtime_error("Expected a regular game subdirectory: " + utf8(source.native()));
    }
    const auto required = GetFinalPathNameByHandleW(handle.get(), nullptr, 0, FILE_NAME_NORMALIZED);
    if (!required) win_error("Measure source folder path");
    std::wstring buffer(required, L'\0');
    const auto written = GetFinalPathNameByHandleW(handle.get(), buffer.data(), required, FILE_NAME_NORMALIZED);
    if (!written || written >= required) win_error("Resolve source folder path");
    buffer.resize(written);
    path = std::move(buffer);
}

fs::path default_game() {
    auto path = executable_path().parent_path();
    if (same_name(path.filename().native(), L"Native") && same_name(path.parent_path().filename().native(), L"Libs")) {
        path = path.parent_path().parent_path();
    }
    std::error_code error;
    if (fs::is_regular_file(path / L"Beat Saber.exe", error) || fs::is_directory(path / L"UserData" / L"ScriptSaber", error)) {
        return path;
    }
    return {};
}

void configure_ai_host(Runtime& runtime, std::wstring_view pipe) {
    JsonObject host;
    field(host, L"exe", pretty(executable_path()));
    field(host, L"pipe", pipe == L"desktop" ? std::wstring_view{} : pipe);
    runtime.studio_command("ai-host", utf8(host.Stringify()));
}

Desktop::Desktop(HWND window, uint32_t width, uint32_t height, float dpi, bool visible, std::wstring_view pipe)
    : window_(window), visible_(visible), pipe_(pipe), renderer_(window) {
    resize(width, height, dpi);
}

void Desktop::set_default_folder() {
    PWSTR local_data = nullptr;
    check_hresult(SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr, &local_data), "Locate local app data");
    std::unique_ptr<wchar_t, decltype(&CoTaskMemFree)> path(local_data, CoTaskMemFree);
    const auto directory = fs::path(path.get()) / L"ScriptSaber";
    ensure_subdirectory(directory);
    activate(std::make_unique<SourceDirectory>(directory, false));
}

void Desktop::set_game(const fs::path& path) {
    SourceDirectory game(path);
    auto user_data = game.path / L"UserData";
    ensure_subdirectory(user_data);
    SourceDirectory data(user_data, false);
    const auto scripts = data.path / L"ScriptSaber";
    ensure_subdirectory(scripts);
    activate(std::make_unique<SourceDirectory>(scripts, false));
}

void Desktop::set_folder(const fs::path& path) {
    activate(std::make_unique<SourceDirectory>(path));
}

void Desktop::activate(std::unique_ptr<SourceDirectory> selected, const Action* choose) {
    const auto state = saved_state(selected->path);
    auto prepare = [&](Runtime& runtime) {
        sync(runtime, *selected);
        try {
            runtime.load_state(state ? std::string_view(*state) : default_state);
        } catch (const std::runtime_error&) {
            if (!state) throw;
            runtime.load_state(default_state);
        }
        configure_ai_host(runtime, pipe_);
    };
    if (directory_ && directory_->path != selected->path) {
        // A different folder owns a separate workspace and settings.
        Runtime next;
        next.viewport(width_ / dpi_, height_ / dpi_, dpi_);
        prepare(next);
        if (choose) runtime_.complete(*choose, SCRIPTSABER_IO_SUCCESS, {});
        runtime_.swap_session(next);
        renderer_.invalidate_session();
        preview_time_ = 0;
        preview_speed_ = -1;
        dirty_ = true;
    } else {
        prepare(runtime_);
        if (choose) runtime_.complete(*choose, SCRIPTSABER_IO_SUCCESS, {});
    }
    directory_ = std::move(selected);
}

const fs::path& Desktop::folder() const {
    if (!directory_) throw std::runtime_error("Choose a source folder first");
    return directory_->path;
}

JsonArray Desktop::scan(const SourceDirectory& directory) const {
    std::vector<std::wstring> names;
    for (const auto& entry : fs::directory_iterator(directory.path)) {
        const auto& path = entry.path();
        if (!source_name(path)) continue;
        auto attributes = GetFileAttributesW(path.c_str());
        if (attributes == INVALID_FILE_ATTRIBUTES) {
            const auto error = GetLastError();
            if (error == ERROR_FILE_NOT_FOUND) continue;
            win_error("Inspect catalog file", error);
        }
        if (attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) continue;
        names.push_back(path.filename().native());
        if (names.size() > SCRIPTSABER_MAX_CATALOG_ENTRIES) throw std::runtime_error("More than 4096 scripts in the selected folder");
    }
    std::ranges::sort(names);
    JsonArray result;
    for (const auto& name : names) {
        JsonObject entry;
        field(entry, L"id", name);
        field(entry, L"name", name);
        result.Append(entry);
    }
    return result;
}

void Desktop::sync(Runtime& runtime, const SourceDirectory& directory) const {
    auto catalog = scan(directory);
    runtime.catalog(utf8(catalog.Stringify()));
    for (const auto& item : catalog) {
        const auto id = item.GetObject().GetNamedString(L"id");
        std::string source;
        try {
            source = read_bytes(directory.path / checked_source(id), source_limit);
        } catch (const std::exception&) {
            continue;
        }
        runtime.register_source(utf8(id), source);
    }
    JsonArray parents;
    if (const auto adjusted = adjusted_directory(directory.path)) {
        for (const auto& entry : fs::directory_iterator(adjusted->path)) {
            const auto& path = entry.path();
            const auto parent = path.stem().native();
            if (!source_name(path) || !valid_parent(parent)) continue;
            parents.Append(JsonValue::CreateStringValue(parent));
            std::string source;
            try {
                source = read_bytes(path, source_limit);
            } catch (const std::exception&) {
                continue;
            }
            runtime.register_adjusted(utf8(parent), source);
        }
    }
    runtime.sync_adjusted(utf8(parents.Stringify()));
}

std::string Desktop::process(const Action& action, uint32_t& result, bool& acknowledged) {
    switch (action.info.kind) {
    case SCRIPTSABER_ACTION_CHOOSE_FOLDER: {
        if (!visible_) throw std::runtime_error("Use the folder command in noninteractive mode");
        auto selected = pick_folder(window_);
        if (selected) {
            activate(std::make_unique<SourceDirectory>(*selected), &action);
            acknowledged = true;
        } else result = SCRIPTSABER_IO_CANCELED;
        return {};
    }
    case SCRIPTSABER_ACTION_READ_SOURCE:
        return read_bytes(folder() / checked_source(utf16(action.payload)), source_limit);
    case SCRIPTSABER_ACTION_SAVE_SOURCE: {
        const auto data = JsonObject::Parse(utf16(action.payload));
        const auto destination = folder() / checked_source(data.GetNamedString(L"id"));
        save_in_folder(destination, utf8(data.GetNamedString(L"source")));
        return {};
    }
    case SCRIPTSABER_ACTION_SAVE_STATE:
        save_in_folder(folder() / state_file, action.payload);
        return {};
    case SCRIPTSABER_ACTION_SAVE_ADJUSTED: {
        const auto data = JsonObject::Parse(utf16(action.payload));
        const std::wstring parent(data.GetNamedString(L"parentContentId"));
        if (!valid_parent(parent)) throw std::runtime_error("Invalid adjusted source parent Content ID");
        const auto source = utf8(data.GetNamedString(L"source"));
        const auto adjusted = adjusted_directory(folder(), !source.empty());
        if (!adjusted) return {};
        const auto path = adjusted->path / (parent + L".scriptsaber");
        if (!source.empty()) {
            save_in_folder(path, source);
        } else {
            if (!DeleteFileW(path.c_str()) && GetLastError() != ERROR_FILE_NOT_FOUND) {
                win_error("Delete adjusted source");
            }
        }
        return {};
    }
    case SCRIPTSABER_ACTION_READ_CLIPBOARD:
        if (!visible_) throw std::runtime_error("Clipboard requires an interactive window");
        return read_clipboard(window_);
    case SCRIPTSABER_ACTION_WRITE_CLIPBOARD:
        if (!visible_) throw std::runtime_error("Clipboard requires an interactive window");
        write_clipboard(window_, action.payload);
        return {};
    case SCRIPTSABER_ACTION_CAPTURE_PREVIEW: {
        if (!visible_) throw std::runtime_error("Clipboard requires an interactive window");
        const auto payload = JsonObject::Parse(utf16(action.payload));
        const auto image = [&]() {
            if (const auto size = capture_size(payload, L"size")) {
                return capture_offscreen((*size)[0], (*size)[1]);
            }
            const auto rect = preview_rect(payload.GetNamedArray(L"rect"));
            step_ = runtime_.step(0);
            dirty_ = true;
            draw_frame();
            return renderer_.capture_preview(rect, dpi_);
        }();
        write_clipboard_image(window_, image.png(), image);
        JsonObject dimensions;
        field(dimensions, L"width", image.width);
        field(dimensions, L"height", image.height);
        return utf8(dimensions.Stringify());
    }
    default:
        throw std::runtime_error("Unsupported I/O action");
    }
}

void Desktop::resize(uint32_t width, uint32_t height, float dpi) {
    if (!width || !height || (width == width_ && height == height_ && dpi == dpi_)) return;
    renderer_.resize(width, height);
    runtime_.viewport(std::max(1.0f, width / dpi), std::max(1.0f, height / dpi), dpi);
    width_ = width;
    height_ = height;
    dpi_ = dpi;
    dirty_ = true;
}

void Desktop::input(uint32_t kind, uint32_t code, float x, float y, float value, std::string_view text) {
    runtime_.input({kind, code, x, y, value, SCRIPTSABER_PANE_MAIN}, text);
}

void Desktop::pointer(uint32_t kind, int x, int y, float value) {
    const uint32_t modifiers = (GetKeyState(VK_CONTROL) < 0 ? SCRIPTSABER_POINTER_CTRL : 0)
        | (GetKeyState(VK_SHIFT) < 0 ? SCRIPTSABER_POINTER_SHIFT : 0);
    input(kind, modifiers, static_cast<float>(x) / width_, static_cast<float>(y) / height_, value);
}

void Desktop::draw_frame() {
    renderer_.update(runtime_, step_, {std::max(preview_time_, runtime_.song_time()), preview_speed_, SCRIPTSABER_HAND_RIGHT});
    renderer_.draw(dpi_);
}

BgraImage Desktop::capture_offscreen(uint32_t width, uint32_t height) {
    runtime_.studio_command("ai-capture-begin", std::to_string(width) + "x" + std::to_string(height));
    dirty_ = true;
    BgraImage image{};
    std::exception_ptr failure;
    try {
        const auto step = runtime_.step(0);
        renderer_.update(runtime_, step, {std::max(preview_time_, runtime_.song_time()), preview_speed_, SCRIPTSABER_HAND_RIGHT});
        image = renderer_.capture_offscreen(width, height);
    } catch (...) {
        failure = std::current_exception();
    }
    runtime_.studio_command("ai-capture-done", "");
    if (failure) std::rethrow_exception(failure);
    return image;
}

void Desktop::frame(float dt, bool repaint, bool command) {
    step_ = runtime_.step(dt);
    dirty_ |= step_.flags != 0;
    Action action;
    std::string error;
    bool completed = false;
    while (runtime_.poll(action)) {
        auto result = static_cast<uint32_t>(SCRIPTSABER_IO_SUCCESS);
        bool acknowledged = false;
        std::string data;
        try {
            data = process(action, result, acknowledged);
        } catch (...) {
            result = SCRIPTSABER_IO_FAILED;
            data = failure_message();
            error = data;
        }
        JsonObject report;
        field(report, L"id", action.info.id);
        field(report, L"kind", action.info.kind);
        field(report, L"result", result);
        try {
            if (!acknowledged) runtime_.complete(action, result, data);
            if (result == SCRIPTSABER_IO_SUCCESS && action.info.kind == SCRIPTSABER_ACTION_SAVE_SOURCE) {
                sync(runtime_, *directory_);
            }
        } catch (...) {
            error = failure_message();
            field(report, L"result", SCRIPTSABER_IO_FAILED);
        }
        last_action_ = std::move(report);
        completed = true;
    }
    if (completed) {
        step_ = runtime_.step(0.0f);
        dirty_ |= step_.flags != 0;
    }
    if (repaint || dirty_) {
        draw_frame();
        if (visible_) renderer_.present();
        dirty_ = false;
    }
    if (command && !error.empty()) throw std::runtime_error(error);
}

JsonObject Desktop::snapshot() {
    auto result = renderer_.snapshot();
    field(result, L"dpiScale", dpi_);
    result.SetNamedValue(L"viewer", runtime_.viewer());
    flag(result, L"windowCreated", window_ != nullptr);
    flag(result, L"windowVisible", window_ && IsWindowVisible(window_));
    flag(result, L"textFocused", text_focused());
    field(result, L"directory", directory_ ? pretty(directory_->path) : std::wstring{});
    if (last_action_.Size()) result.SetNamedValue(L"lastAction", last_action_);
    return result;
}

JsonObject Desktop::command(const JsonArray& args, bool& quit) {
    if (args.Size() == 0) throw std::runtime_error("Expected a desktop command");
    const auto op = arg(args, 0);
    JsonObject result;
    float dt = 0.0f;
    field(result, L"command", op);
    if (op == L"folder" || op == L"beat-saber") {
        count(args, 2);
        if (op == L"folder") set_folder(arg(args, 1));
        else set_game(arg(args, 1));
    } else if (op == L"list") {
        count(args, 1);
        if (directory_) sync(runtime_, *directory_);
        result.SetNamedValue(L"sources", runtime_.sources());
    } else if (op == L"select") {
        count(args, 2);
        runtime_.select(utf8(arg(args, 1)));
    } else if (op == L"preview-colors") {
        count(args, 3);
        runtime_.set_preview_colors(preview_color(arg(args, 1)), preview_color(arg(args, 2)));
    } else if (op == L"notify") {
        count(args, 4);
        const std::wstring_view events[]{L"combo", L"note-cut", L"wrong-direction", L"wrong-hand", L"bomb-cut", L"full-combo"};
        const auto found = std::ranges::find(events, arg(args, 1));
        if (found == std::end(events)) throw std::runtime_error("Unknown game notification");
        ScriptSaberGameNotification event{number(args, 2), static_cast<uint32_t>(found - std::begin(events)), SCRIPTSABER_HAND_SONG};
        if (event.kind == SCRIPTSABER_EVENT_COMBO) {
            const auto value = number(args, 3);
            if (value < 0 || value > UINT32_MAX || value != std::floor(value)) throw std::runtime_error("Expected a nonnegative integer combo");
            event.value = static_cast<uint32_t>(value);
        } else {
            const auto side = arg(args, 3);
            if (side == L"left") event.hand = SCRIPTSABER_HAND_LEFT;
            else if (side == L"right") event.hand = SCRIPTSABER_HAND_RIGHT;
            else if (side != L"song") throw std::runtime_error("Expected left, right, or song");
        }
        runtime_.notify(event);
    } else if (op == L"frame") {
        count(args, 3);
        const auto time = number(args, 1);
        const auto speed = static_cast<float>(number(args, 2));
        if (time < runtime_.song_time() || speed < 0 || !std::isfinite(speed)) throw std::runtime_error("Invalid preview sample");
        preview_time_ = time;
        preview_speed_ = speed;
        dirty_ = true;
    } else if (op == L"advance") {
        count(args, 2);
        dt = static_cast<float>(number(args, 1));
        if (dt < 0 || !std::isfinite(dt)) throw std::runtime_error("Expected nonnegative elapsed seconds");
    } else if (op == L"reset-song") {
        count(args, 1);
        runtime_.reset_song();
        preview_time_ = 0;
        preview_speed_ = -1;
    } else if (op == L"save") {
        count(args, 3);
        runtime_.save(utf8(arg(args, 1)), utf8(arg(args, 2)));
    } else if (op == L"studio") {
        if (args.Size() < 2) throw std::runtime_error("Expected a Studio command");
        const auto operation = arg(args, 1);
        auto command = utf8(operation);
        std::string source;
        if (operation == L"open") {
            count(args, 3);
            source = read_bytes(arg(args, 2), source_limit);
        } else if (operation == L"diagnostics" || operation == L"steps" || operation == L"save" || operation == L"revert") {
            count(args, 2);
        } else if (operation == L"step") {
            count(args, 3);
            command += " " + utf8(arg(args, 2));
        } else {
            throw std::runtime_error("Unknown Studio command: " + command);
        }
        field(result, L"operation", operation);
        result.SetNamedValue(L"result", runtime_.studio_command(command, source));
    } else if (op == L"ai") {
        count(args, 4);
        auto reply = runtime_.studio_command("ai " + utf8(arg(args, 1)), utf8(arg(args, 2))).GetObject();
        const auto output = arg(args, 3);
        if (!output.empty()) {
            const auto image = [&]() {
                if (const auto size = capture_size(reply, L"captureSize")) {
                    return capture_offscreen((*size)[0], (*size)[1]);
                }
                const auto rect = preview_rect(reply.GetNamedArray(L"capturePreviewRect"));
                frame(0, true, true);
                return renderer_.capture_preview(rect, dpi_);
            }();
            write_bytes(output, image.png());
            field(reply, L"output", output);
            field(reply, L"width", image.width);
            field(reply, L"height", image.height);
        }
        result.SetNamedValue(L"result", reply);
    } else if (op == L"click" || op == L"move" || op == L"press" || op == L"release" || op == L"scroll") {
        count(args, op == L"scroll" ? 4 : 3);
        const auto x = static_cast<float>(number(args, 1));
        const auto y = static_cast<float>(number(args, 2));
        if (op == L"click" || op == L"press") input(SCRIPTSABER_INPUT_PRESS, 0, x, y);
        if (op == L"click" || op == L"release") input(SCRIPTSABER_INPUT_RELEASE, 0, x, y);
        if (op == L"move") input(SCRIPTSABER_INPUT_MOVE, 0, x, y);
        if (op == L"scroll") input(SCRIPTSABER_INPUT_SCROLL, 0, x, y, static_cast<float>(number(args, 3)));
    } else if (op == L"key") {
        count(args, 2);
        input(SCRIPTSABER_INPUT_KEY, key(arg(args, 1)));
    } else if (op == L"text-file") {
        count(args, 2);
        input(SCRIPTSABER_INPUT_TEXT, 0, 0, 0, 0, read_bytes(arg(args, 1), source_limit));
    } else if (op == L"text" || op == L"preedit") {
        count(args, 2);
        input(op == L"text" ? SCRIPTSABER_INPUT_TEXT : SCRIPTSABER_INPUT_PREEDIT, 0, 0, 0, 0, utf8(arg(args, 1)));
    } else if (op == L"focus-lost") {
        count(args, 1);
        input(SCRIPTSABER_INPUT_FOCUS_LOST);
    } else if (op == L"state") {
        count(args, 1);
        const auto value = saved_state(folder());
        result.SetNamedValue(L"saved", value ? JsonValue::Parse(utf16(*value)) : JsonValue::CreateNullValue());
    } else if (op == L"capture") {
        count(args, 2);
        frame(0, true, true);
        renderer_.capture(arg(args, 1));
        field(result, L"path", arg(args, 1));
    } else if (op == L"quit") {
        count(args, 1);
        if (!window_) throw std::runtime_error("Quit requires a running window");
        quit = true;
    } else if (op == L"status") {
        count(args, 1);
    } else {
        throw std::runtime_error("Unknown desktop command: " + utf8(op));
    }
    // Drain host I/O before returning each reply, including SaveSource queued by ai save.
    frame(dt, false, true);
    result.SetNamedValue(L"status", snapshot());
    return result;
}

JsonObject Desktop::execute(const JsonArray& commands, bool& quit) {
    JsonObject response;
    JsonArray results;
    try {
        if (!commands.Size()) throw std::runtime_error("Expected a desktop command");
        bool closing = false;
        for (uint32_t index = 0; index < commands.Size(); ++index) {
            results.Append(command(commands.GetArrayAt(index), closing));
            if (closing && index + 1 != commands.Size()) throw std::runtime_error("Quit must be the last command");
        }
        quit = closing;
        flag(response, L"ok", true);
    } catch (...) {
        flag(response, L"ok", false);
        field(response, L"error", utf16(failure_message()));
    }
    response.SetNamedValue(L"results", results);
    return response;
}

JsonObject error_response(std::string_view message) {
    JsonObject response;
    flag(response, L"ok", false);
    field(response, L"error", utf16(message));
    return response;
}
}
