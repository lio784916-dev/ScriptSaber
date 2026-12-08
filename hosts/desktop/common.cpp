#include "common.h"

#include <cstdio>
#include <system_error>

namespace desktop {
void win_error(std::string_view operation, DWORD code) {
    throw std::system_error(static_cast<int>(code), std::system_category(), std::string(operation));
}

void check_hresult(HRESULT result, std::string_view operation) {
    if (FAILED(result)) {
        char code[12];
        snprintf(code, sizeof(code), "0x%08lX", static_cast<unsigned long>(result));
        throw std::runtime_error(std::string(operation) + " (" + code + ")");
    }
}

std::wstring utf16(std::string_view text) {
    if (text.empty()) return {};
    auto length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(),
                                      static_cast<int>(text.size()), nullptr, 0);
    if (!length) win_error("Decode UTF-8");
    std::wstring result(length, L'\0');
    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(), static_cast<int>(text.size()),
                             result.data(), length)) win_error("Decode UTF-8");
    return result;
}

std::string utf8(std::wstring_view text) {
    if (text.empty()) return {};
    auto length = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text.data(),
                                      static_cast<int>(text.size()), nullptr, 0, nullptr, nullptr);
    if (!length) win_error("Encode UTF-8");
    std::string result(length, '\0');
    if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text.data(), static_cast<int>(text.size()),
                             result.data(), length, nullptr, nullptr)) win_error("Encode UTF-8");
    return result;
}

std::string failure_message() {
    try {
        throw;
    } catch (const winrt::hresult_error& error) {
        return utf8(error.message());
    } catch (const std::system_error& error) {
        std::string message = error.what();
        if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, message.data(),
                                static_cast<int>(message.size()), nullptr, 0)) return message;
        const int length = MultiByteToWideChar(CP_ACP, 0, message.data(),
                                                static_cast<int>(message.size()), nullptr, 0);
        std::wstring wide(length, L'\0');
        MultiByteToWideChar(CP_ACP, 0, message.data(), static_cast<int>(message.size()), wide.data(), length);
        return utf8(wide);
    } catch (const std::exception& error) {
        return error.what();
    }
}

fs::path executable_path() {
    std::wstring result(32768, L'\0');
    auto size = GetModuleFileNameW(nullptr, result.data(), static_cast<DWORD>(result.size()));
    if (!size || size == result.size()) win_error("Get executable location");
    result.resize(size);
    return result;
}

std::string read_bytes(const fs::path& path, uint32_t limit) {
    Handle input(CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                             FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN, nullptr));
    if (!input) {
        const auto error = GetLastError();
        win_error("Read " + utf8(path.native()), error);
    }
    BY_HANDLE_FILE_INFORMATION info{};
    if (!GetFileInformationByHandle(input.get(), &info)) win_error("Inspect input file");
    if (info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) {
        throw std::runtime_error("Expected a regular file: " + utf8(path.native()));
    }
    if (info.nFileSizeHigh > 0 || info.nFileSizeLow > limit) {
        throw std::runtime_error("Input exceeds the file size limit: " + utf8(path.native()));
    }
    std::string result(info.nFileSizeLow, '\0');
    DWORD count = 0;
    if (!ReadFile(input.get(), result.data(), info.nFileSizeLow, &count, nullptr)) win_error("Read file");
    if (count != result.size()) throw std::runtime_error("Incomplete file read");
    return result;
}

void write_bytes(const fs::path& path, std::string_view bytes) {
    GUID id{};
    check_hresult(CoCreateGuid(&id), "Allocate temporary file name");
    wchar_t unique[40];
    StringFromGUID2(id, unique, ARRAYSIZE(unique));
    auto temp = path.parent_path() / (std::wstring(L".scriptsaber-") + unique + L".tmp");
    Handle output(CreateFileW(temp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW,
                              FILE_ATTRIBUTE_NORMAL, nullptr));
    if (!output) win_error("Create temporary output file");
    try {
        DWORD written = 0;
        if (!WriteFile(output.get(), bytes.data(), static_cast<DWORD>(bytes.size()), &written, nullptr)) {
            win_error("Write file");
        }
        if (written != bytes.size()) throw std::runtime_error("Incomplete file write");
        if (!FlushFileBuffers(output.get())) win_error("Flush output file");
        output.reset();
        constexpr unsigned attempts = 4;
        for (unsigned attempt = 1; ; ++attempt) {
            if (MoveFileExW(temp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) return;
            const auto error = GetLastError();
            if (attempt == attempts || (error != ERROR_SHARING_VIOLATION && error != ERROR_ACCESS_DENIED)) {
                win_error("Publish " + utf8(path.native()), error);
            }
            // An external reader can briefly prevent replacing an existing file.
            Sleep(25);
        }
    } catch (...) {
        output.reset();
        DeleteFileW(temp.c_str());
        throw;
    }
}

void field(JsonObject& object, std::wstring_view key, std::wstring_view value) {
    object.SetNamedValue(key, JsonValue::CreateStringValue(value));
}

void field(JsonObject& object, std::wstring_view key, double value) {
    object.SetNamedValue(key, JsonValue::CreateNumberValue(value));
}

void flag(JsonObject& object, std::wstring_view key, bool value) {
    object.SetNamedValue(key, JsonValue::CreateBooleanValue(value));
}
}
