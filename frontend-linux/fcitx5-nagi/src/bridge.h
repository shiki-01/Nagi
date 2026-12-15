// nagi-linux-bridge（Rust）との通信。UNIX ソケットペアを子プロセスの stdin/stdout に接続し、
// 改行区切り JSON を送受信する。Fcitx5 に依存しない。
#pragma once

#include "json.h"

#include <functional>
#include <optional>
#include <string>

namespace nagi {

class Bridge {
public:
    using EventHandler = std::function<void(const json::Value &)>;

    Bridge() = default;
    ~Bridge();
    Bridge(const Bridge &) = delete;
    Bridge &operator=(const Bridge &) = delete;

    // ブリッジが動いていなければ起動する。失敗が続いても入力を止めないよう、再試行は 1 秒以上空ける
    bool ensureRunning();
    bool running() const { return fd_ >= 0; }
    int fd() const { return fd_; }
    // 起動のたびに増える。再起動後にフォーカス等を送り直す目安
    unsigned generation() const { return generation_; }

    // 応答を待たない送信（`body` は `"cmd":"..."` から始まる JSON のメンバ列）
    bool post(const std::string &body);
    // 応答（`result` イベント）を待つ要求。待つ間に届いた他のイベントは handler に渡す
    std::optional<json::Value> request(const std::string &body,
                                       const EventHandler &handler);
    // 読み取り可能なイベントを処理する。EOF（ブリッジの終了）なら false
    bool pump(const EventHandler &handler);

    // 応答と同じ読み取りで届き、まだ処理していないイベントがあるか。fd は読み切っているので
    // EventLoop は再発火しない。request() を呼んだ側が応答を反映した後に flush() で処理する
    bool hasBuffered() const { return buffer_.find('\n') != std::string::npos; }
    void flush(const EventHandler &handler);

    void stop();

private:
    bool start();
    bool writeLine(const std::string &line);
    // 内部バッファから 1 行ずつ取り出して dispatch。`waitId` と一致する result は out に入れて true
    bool drainLines(const EventHandler &handler, unsigned long long waitId,
                    std::optional<json::Value> *out);
    // fd から読めるだけ読む（EOF で false）
    bool fill();

    int fd_ = -1;
    pid_t pid_ = -1;
    unsigned generation_ = 0;
    unsigned long long nextId_ = 1;
    long long lastStartMs_ = -1;
    std::string buffer_;
};

// ブリッジ実行ファイルの探索: NAGI_BRIDGE → ~/.local/bin → /usr/local/bin → PATH
std::string locateBridge();

} // namespace nagi
