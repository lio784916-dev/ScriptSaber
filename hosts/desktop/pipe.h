#pragma once

#include "session.h"

namespace desktop {
class PipeServer {
public:
    explicit PipeServer(std::wstring_view name);
    ~PipeServer();
    HANDLE event() const { return event_.get(); }
    bool advance(Desktop& desktop);
    bool check_timeout();

private:
    enum class Stage { Connect, Request, Response, Acknowledge };
    void connect();
    void begin(Stage stage);
    bool reset();
    bool send_response_chunk();

    Handle pipe_;
    Handle event_;
    OVERLAPPED io_{};
    Stage stage_ = Stage::Connect;
    ULONGLONG started_ = 0;
    bool already_connected_ = false;
    bool quit_ = false;
    char ack_ = 0;
    std::vector<char> request_;
    std::string response_;
    size_t sent_ = 0;
};

JsonObject send_commands(std::wstring_view name, const JsonArray& commands);
}
