#pragma once

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <objbase.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Data.Json.h>

#include <filesystem>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace desktop {
namespace fs = std::filesystem;
using winrt::Windows::Data::Json::JsonArray;
using winrt::Windows::Data::Json::JsonObject;
using winrt::Windows::Data::Json::JsonValue;

class Handle {
public:
    explicit Handle(HANDLE value = nullptr) : value_(value) {}
    ~Handle() { reset(); }
    Handle(Handle&& other) noexcept : value_(std::exchange(other.value_, nullptr)) {}
    Handle& operator=(Handle&& other) noexcept {
        reset(std::exchange(other.value_, nullptr));
        return *this;
    }
    HANDLE get() const { return value_; }
    explicit operator bool() const { return value_ && value_ != INVALID_HANDLE_VALUE; }
    void reset(HANDLE value = nullptr) {
        if (*this) CloseHandle(value_);
        value_ = value;
    }

private:
    HANDLE value_;
};

[[noreturn]] void win_error(std::string_view operation, DWORD code = GetLastError());
void check_hresult(HRESULT result, std::string_view operation);
std::wstring utf16(std::string_view text);
std::string utf8(std::wstring_view text);
std::string failure_message();
fs::path executable_path();
std::string read_bytes(const fs::path& path, uint32_t limit);
void write_bytes(const fs::path& path, std::string_view bytes);
void field(JsonObject& object, std::wstring_view key, std::wstring_view value);
void field(JsonObject& object, std::wstring_view key, double value);
void flag(JsonObject& object, std::wstring_view key, bool value);
}
