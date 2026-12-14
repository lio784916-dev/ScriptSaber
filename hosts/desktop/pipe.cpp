#include "pipe.h"

#include <algorithm>
#include <sddl.h>

namespace desktop {
namespace {
constexpr DWORD limit = 4 * 1024 * 1024;
constexpr DWORD timeout_ms = 30000;

std::wstring sid_string(PSID value) {
    LPWSTR sid = nullptr;
    if (!ConvertSidToStringSidW(value, &sid)) win_error("Convert pipe security SID");
    std::unique_ptr<wchar_t, decltype(&LocalFree)> result(sid, LocalFree);
    return result.get();
}

std::vector<uint8_t> token_info(HANDLE token, TOKEN_INFORMATION_CLASS type) {
    DWORD size = 0;
    GetTokenInformation(token, type, nullptr, 0, &size);
    if (!size) win_error("Size pipe token information");
    std::vector<uint8_t> buffer(size);
    if (!GetTokenInformation(token, type, buffer.data(), size, &size)) win_error("Read pipe token information");
    return buffer;
}

struct Endpoint {
    explicit Endpoint(std::wstring_view name) {
        if (name.empty() || name.size() > 48 || name.find_first_not_of(
            L"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789._-") != std::wstring_view::npos) {
            throw std::runtime_error("Pipe name must contain 1 to 48 ASCII letters, digits, dots, underscores or hyphens");
        }
        HANDLE token = nullptr;
        if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) win_error("Open process token");
        Handle owner(token);
        auto user = token_info(token, TokenUser);
        auto integrity = token_info(token, TokenIntegrityLevel);
        auto app = token_info(token, TokenAppContainerSid);
        const auto user_sid = sid_string(reinterpret_cast<const TOKEN_USER*>(user.data())->User.Sid);
        const auto integrity_sid = sid_string(reinterpret_cast<const TOKEN_MANDATORY_LABEL*>(integrity.data())->Label.Sid);
        const auto package = reinterpret_cast<const TOKEN_APPCONTAINER_INFORMATION*>(app.data())->TokenAppContainer;
        path = package ? L"\\\\.\\pipe\\LOCAL\\ScriptSaber." : L"\\\\.\\pipe\\ScriptSaber.";
        path += user_sid + L"." + std::wstring(name);
        acl = L"D:P(A;;GA;;;" + user_sid + L")";
        // AppContainer access checks also require granting the package SID.
        if (package) acl += L"(A;;GA;;;" + sid_string(package) + L")";
        acl += L"S:(ML;;NW;;;" + integrity_sid + L")";
    }
    std::wstring path;
    std::wstring acl;
};

DWORD transfer(HANDLE pipe, HANDLE event, bool write, void* data, DWORD size) {
    OVERLAPPED io{};
    io.hEvent = event;
    ResetEvent(event);
    const auto ok = write ? WriteFile(pipe, data, size, nullptr, &io) : ReadFile(pipe, data, size, nullptr, &io);
    if (!ok && GetLastError() != ERROR_IO_PENDING) win_error(write ? "Send live command" : "Read live response");
    DWORD count = 0;
    const auto wait = WaitForSingleObject(event, timeout_ms);
    if (wait != WAIT_OBJECT_0) {
        CancelIoEx(pipe, &io);
        GetOverlappedResult(pipe, &io, &count, TRUE);
        throw std::runtime_error("Timed out waiting for live command transfer");
    }
    if (!GetOverlappedResult(pipe, &io, &count, FALSE)) win_error(write ? "Send live command" : "Read live response");
    if (write && count != size) throw std::runtime_error("Incomplete live command transfer");
    return count;
}
}

PipeServer::PipeServer(std::wstring_view name) : request_(limit) {
    const Endpoint endpoint(name);
    PSECURITY_DESCRIPTOR raw = nullptr;
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(endpoint.acl.c_str(), SDDL_REVISION_1, &raw, nullptr)) {
        win_error("Create local pipe access control");
    }
    std::unique_ptr<void, decltype(&LocalFree)> descriptor(raw, LocalFree);
    SECURITY_ATTRIBUTES security{sizeof(SECURITY_ATTRIBUTES), descriptor.get(), FALSE};
    pipe_.reset(CreateNamedPipeW(endpoint.path.c_str(), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                                 PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
                                 1, 65536, 65536, 0, &security));
    if (!pipe_) win_error("Create live command pipe");
    event_.reset(CreateEventW(nullptr, TRUE, FALSE, nullptr));
    if (!event_) win_error("Create live command event");
    connect();
}

PipeServer::~PipeServer() {
    CancelIoEx(pipe_.get(), &io_);
    DWORD ignored = 0;
    GetOverlappedResult(pipe_.get(), &io_, &ignored, TRUE);
}

void PipeServer::begin(Stage stage) {
    stage_ = stage;
    started_ = GetTickCount64();
    ResetEvent(event_.get());
    io_ = {};
    io_.hEvent = event_.get();
}

void PipeServer::connect() {
    begin(Stage::Connect);
    if (ConnectNamedPipe(pipe_.get(), &io_)) return;
    const auto error = GetLastError();
    if (error == ERROR_PIPE_CONNECTED) {
        already_connected_ = true;
        SetEvent(event_.get());
    } else if (error != ERROR_IO_PENDING) {
        win_error("Listen for live commands", error);
    }
}

bool PipeServer::reset() {
    DisconnectNamedPipe(pipe_.get());
    if (quit_) return true;
    connect();
    return false;
}

bool PipeServer::send_response_chunk() {
    begin(Stage::Response);
    const auto size = static_cast<DWORD>(std::min<size_t>(limit, response_.size() - sent_));
    if (!WriteFile(pipe_.get(), response_.data() + sent_, size, nullptr, &io_) &&
        GetLastError() != ERROR_IO_PENDING) return reset();
    return false;
}

bool PipeServer::advance(Desktop& desktop) {
    DWORD transferred = 0;
    if (already_connected_) {
        already_connected_ = false;
    } else if (!GetOverlappedResult(pipe_.get(), &io_, &transferred, FALSE)) {
        return GetLastError() != ERROR_IO_INCOMPLETE && reset();
    }
    switch (stage_) {
    case Stage::Connect:
        begin(Stage::Request);
        if (!ReadFile(pipe_.get(), request_.data(), limit, nullptr, &io_) && GetLastError() != ERROR_IO_PENDING) {
            return reset();
        }
        break;
    case Stage::Request:
        try {
            const auto parsed = JsonArray::Parse(utf16({request_.data(), transferred}));
            response_ = utf8(desktop.execute(parsed, quit_).Stringify());
        } catch (...) {
            quit_ = false;
            response_ = utf8(error_response(failure_message()).Stringify());
        }
        // A short message ends the UTF-8 stream. Use trailing JSON whitespace for an exact multiple.
        if (response_.size() % limit == 0) response_ += '\n';
        sent_ = 0;
        return send_response_chunk();
    case Stage::Response:
        if (transferred != std::min<size_t>(limit, response_.size() - sent_)) return reset();
        sent_ += transferred;
        if (sent_ < response_.size()) return send_response_chunk();
        // Wait for the client to consume the response before disconnecting.
        begin(Stage::Acknowledge);
        if (!ReadFile(pipe_.get(), &ack_, 1, nullptr, &io_) && GetLastError() != ERROR_IO_PENDING) return reset();
        break;
    case Stage::Acknowledge:
        return reset();
    }
    return false;
}

bool PipeServer::check_timeout() {
    if (stage_ == Stage::Connect || GetTickCount64() - started_ < timeout_ms) return false;
    CancelIoEx(pipe_.get(), &io_);
    DWORD ignored = 0;
    GetOverlappedResult(pipe_.get(), &io_, &ignored, TRUE);
    return reset();
}

JsonObject send_commands(std::wstring_view name, const JsonArray& commands) {
    auto request = utf8(commands.Stringify());
    if (request.size() > limit) throw std::runtime_error("Live request exceeds 4 MiB");
    const Endpoint endpoint(name);
    Handle pipe;
    const auto end = GetTickCount64() + 5000;
    for (;;) {
        pipe.reset(CreateFileW(endpoint.path.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING,
                               FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr));
        if (pipe) break;
        const auto error = GetLastError();
        if ((error != ERROR_PIPE_BUSY && error != ERROR_FILE_NOT_FOUND) || GetTickCount64() >= end) {
            std::string context = "Connect to the running ScriptSaber window (" + utf8(endpoint.path) + ")";
            if (error == ERROR_ACCESS_DENIED || error == ERROR_FILE_NOT_FOUND) {
                context += ". If running inside a sandbox or AppContainer, retry outside the sandbox instead of launching a separate window";
            }
            win_error(context, error);
        }
        Sleep(25);
    }
    DWORD mode = PIPE_READMODE_MESSAGE;
    if (!SetNamedPipeHandleState(pipe.get(), &mode, nullptr, nullptr)) win_error("Configure live command connection");
    Handle event(CreateEventW(nullptr, TRUE, FALSE, nullptr));
    if (!event) win_error("Create live response event");
    transfer(pipe.get(), event.get(), true, request.data(), static_cast<DWORD>(request.size()));
    std::string response;
    for (;;) {
        const auto offset = response.size();
        response.resize(offset + limit);
        const auto received = transfer(pipe.get(), event.get(), false, response.data() + offset, limit);
        if (!received) throw std::runtime_error("Incomplete live response");
        response.resize(offset + received);
        if (received < limit) break;
    }
    char ack = 1;
    transfer(pipe.get(), event.get(), true, &ack, 1);
    return JsonObject::Parse(utf16(response));
}
}
