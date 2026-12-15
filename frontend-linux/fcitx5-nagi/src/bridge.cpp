#include "bridge.h"

#include <cerrno>
#include <csignal>
#include <cstdlib>
#include <cstring>
#include <ctime>

#include <fcntl.h>
#include <poll.h>
#include <spawn.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

namespace nagi {

namespace {

// ブリッジが imserver の応答を待つ上限（5 秒）より少し長く待つ
constexpr int kRequestTimeoutMs = 7000;
constexpr long long kRestartIntervalMs = 1000;

long long monotonicMs() {
    timespec ts{};
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return static_cast<long long>(ts.tv_sec) * 1000 + ts.tv_nsec / 1000000;
}

bool exited(pid_t pid) {
    for (;;) {
        pid_t r = waitpid(pid, nullptr, WNOHANG);
        if (r == pid || (r < 0 && errno != EINTR)) {
            return true; // 回収済み、または子ではない
        }
        if (r == 0) {
            return false;
        }
    }
}

bool exitedWithin(pid_t pid, int ms) {
    for (int waited = 0; waited <= ms; waited += 10) {
        if (exited(pid)) {
            return true;
        }
        usleep(10 * 1000);
    }
    return false;
}

// fd を閉じた後の子プロセスの回収。EOF で自分から終了するのを少し待ち、
// 終わらなければ SIGTERM → SIGKILL の順で止めて、ゾンビを残さない
void reap(pid_t pid) {
    if (exitedWithin(pid, 200)) {
        return;
    }
    kill(pid, SIGTERM);
    if (exitedWithin(pid, 500)) {
        return;
    }
    kill(pid, SIGKILL);
    while (waitpid(pid, nullptr, 0) < 0 && errno == EINTR) {
    }
}

bool executable(const std::string &path) {
    return !path.empty() && access(path.c_str(), X_OK) == 0;
}

} // namespace

std::string locateBridge() {
    if (const char *env = std::getenv("NAGI_BRIDGE"); env && *env) {
        return env;
    }
    if (const char *home = std::getenv("HOME"); home && *home) {
        std::string p = std::string(home) + "/.local/bin/nagi-linux-bridge";
        if (executable(p)) {
            return p;
        }
    }
    if (executable("/usr/local/bin/nagi-linux-bridge")) {
        return "/usr/local/bin/nagi-linux-bridge";
    }
    return "nagi-linux-bridge"; // posix_spawnp が PATH を探す
}

Bridge::~Bridge() { stop(); }

bool Bridge::ensureRunning() {
    if (fd_ >= 0) {
        return true;
    }
    long long now = monotonicMs();
    if (lastStartMs_ >= 0 && now - lastStartMs_ < kRestartIntervalMs) {
        return false;
    }
    lastStartMs_ = now;
    return start();
}

bool Bridge::start() {
    stop();
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sv) != 0) {
        return false;
    }
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    // CLOEXEC なので sv[0] は exec で閉じる。sv[1] を子の stdin/stdout に付け替える
    posix_spawn_file_actions_adddup2(&actions, sv[1], STDIN_FILENO);
    posix_spawn_file_actions_adddup2(&actions, sv[1], STDOUT_FILENO);
    std::string program = locateBridge();
    char *argv[] = {const_cast<char *>(program.c_str()), nullptr};
    pid_t pid = -1;
    int rc = posix_spawnp(&pid, program.c_str(), &actions, nullptr, argv, environ);
    posix_spawn_file_actions_destroy(&actions);
    close(sv[1]);
    if (rc != 0) {
        close(sv[0]);
        return false;
    }
    int flags = fcntl(sv[0], F_GETFL, 0);
    fcntl(sv[0], F_SETFL, flags | O_NONBLOCK);
    fd_ = sv[0];
    pid_ = pid;
    buffer_.clear();
    ++generation_;
    return true;
}

void Bridge::stop() {
    if (fd_ >= 0) {
        close(fd_); // EOF を受けたブリッジは imserver を終了して自分も終了する
        fd_ = -1;
    }
    if (pid_ > 0) {
        reap(pid_);
        pid_ = -1;
    }
    buffer_.clear();
}

bool Bridge::writeLine(const std::string &line) {
    if (fd_ < 0) {
        return false;
    }
    std::string data = line + "\n";
    size_t off = 0;
    while (off < data.size()) {
        // MSG_NOSIGNAL: ブリッジが死んでいても fcitx5 本体が SIGPIPE で落ちないようにする
        ssize_t n = send(fd_, data.data() + off, data.size() - off, MSG_NOSIGNAL);
        if (n > 0) {
            off += static_cast<size_t>(n);
        } else if (n < 0 && errno == EINTR) {
            continue;
        } else if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            pollfd p{fd_, POLLOUT, 0};
            if (poll(&p, 1, 1000) <= 0) {
                stop();
                return false;
            }
        } else {
            stop();
            return false;
        }
    }
    return true;
}

bool Bridge::post(const std::string &body) {
    return writeLine("{\"id\":" + std::to_string(nextId_++) + "," + body + "}");
}

bool Bridge::fill() {
    char chunk[8192];
    for (;;) {
        ssize_t n = read(fd_, chunk, sizeof(chunk));
        if (n > 0) {
            buffer_.append(chunk, static_cast<size_t>(n));
            continue;
        }
        if (n == 0) {
            return false;
        }
        if (errno == EINTR) {
            continue;
        }
        return errno == EAGAIN || errno == EWOULDBLOCK;
    }
}

bool Bridge::drainLines(const EventHandler &handler, unsigned long long waitId,
                        std::optional<json::Value> *out) {
    size_t nl;
    while ((nl = buffer_.find('\n')) != std::string::npos) {
        std::string line = buffer_.substr(0, nl);
        buffer_.erase(0, nl + 1);
        if (line.empty()) {
            continue;
        }
        auto v = json::parse(line);
        if (!v) {
            continue;
        }
        if (out && waitId != 0 && (*v)["event"].str() == "result" &&
            static_cast<unsigned long long>((*v)["id"].integer()) == waitId) {
            *out = std::move(*v);
            return true;
        }
        handler(*v);
    }
    return false;
}

void Bridge::flush(const EventHandler &handler) {
    drainLines(handler, 0, nullptr);
}

bool Bridge::pump(const EventHandler &handler) {
    if (fd_ < 0) {
        return false;
    }
    bool alive = fill();
    drainLines(handler, 0, nullptr);
    if (!alive) {
        stop();
    }
    return alive;
}

std::optional<json::Value> Bridge::request(const std::string &body,
                                           const EventHandler &handler) {
    if (fd_ < 0) {
        return std::nullopt;
    }
    unsigned long long id = nextId_++;
    if (!writeLine("{\"id\":" + std::to_string(id) + "," + body + "}")) {
        return std::nullopt;
    }
    std::optional<json::Value> result;
    long long deadline = monotonicMs() + kRequestTimeoutMs;
    for (;;) {
        if (drainLines(handler, id, &result)) {
            return result;
        }
        long long left = deadline - monotonicMs();
        if (left <= 0) {
            stop(); // 応答が来ない: 状態が食い違うので作り直す
            return std::nullopt;
        }
        pollfd p{fd_, POLLIN, 0};
        int rc = poll(&p, 1, static_cast<int>(left));
        if (rc < 0 && errno == EINTR) {
            continue;
        }
        if (rc <= 0) {
            stop();
            return std::nullopt;
        }
        if (!fill()) {
            // EOF の前に届いた行を処理してから終了
            if (drainLines(handler, id, &result)) {
                return result;
            }
            stop();
            return std::nullopt;
        }
    }
}

} // namespace nagi
