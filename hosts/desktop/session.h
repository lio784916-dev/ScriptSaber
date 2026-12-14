#pragma once

#include "renderer.h"

namespace desktop {
constexpr uint32_t source_limit = SCRIPTSABER_MAX_SOURCE_BYTES;
constexpr uint32_t io_limit = SCRIPTSABER_MAX_IO_BYTES;

std::wstring key_names();

struct SourceDirectory {
    explicit SourceDirectory(const fs::path& path, bool follow_links = true);
    fs::path path;
    Handle handle;
};

class Desktop {
public:
    Desktop(HWND window, uint32_t width, uint32_t height, float dpi, bool visible, std::wstring_view pipe);
    void set_folder(const fs::path& path);
    void set_default_folder();
    void set_game(const fs::path& path);
    void resize(uint32_t width, uint32_t height, float dpi);
    void input(uint32_t kind, uint32_t code = 0, float x = 0, float y = 0, float value = 0,
               std::string_view text = {});
    void pointer(uint32_t kind, int x, int y, float value = 0);
    void frame(float dt, bool repaint = false, bool command = false);
    bool text_focused() const { return step_.text_focused != 0; }
    JsonObject execute(const JsonArray& commands, bool& quit);

private:
    void activate(std::unique_ptr<SourceDirectory> selected, const Action* choose = nullptr);
    JsonArray scan(const SourceDirectory& directory) const;
    void sync(Runtime& runtime, const SourceDirectory& directory) const;
    std::string process(const Action& action, uint32_t& result, bool& acknowledged);
    JsonObject command(const JsonArray& args, bool& quit);
    JsonObject snapshot();
    const fs::path& folder() const;
    void draw_frame();
    BgraImage capture_offscreen(uint32_t width, uint32_t height);

    HWND window_;
    bool visible_;
    std::wstring pipe_;
    Runtime runtime_;
    Renderer renderer_;
    std::unique_ptr<SourceDirectory> directory_;
    JsonObject last_action_;
    ScriptSaberStepInfo step_{};
    float dpi_ = 1.0f;
    double preview_time_ = 0;
    float preview_speed_ = -1;
    uint32_t width_ = 0;
    uint32_t height_ = 0;
    bool dirty_ = true;
};

fs::path default_game();
void configure_ai_host(Runtime& runtime, std::wstring_view pipe);
JsonObject error_response(std::string_view message);
}
