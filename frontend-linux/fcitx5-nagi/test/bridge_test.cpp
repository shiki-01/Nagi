// Bridge::request() が応答と同時に受け取った後続イベントを、flush() で取り出せることの確認。
// ブリッジの代わりに /bin/sh のスクリプトを NAGI_BRIDGE に指定する。
#include "../src/bridge.h"

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <string>
#include <vector>

#include <sys/stat.h>
#include <unistd.h>

static int failures = 0;
#define CHECK(cond)                                                            \
    do {                                                                       \
        if (!(cond)) {                                                         \
            std::fprintf(stderr, "%s:%d: CHECK failed: %s\n", __FILE__,        \
                         __LINE__, #cond);                                     \
            ++failures;                                                        \
        }                                                                      \
    } while (0)

int main() {
    char path[] = "/tmp/nagi_bridge_test_XXXXXX";
    int fd = mkstemp(path);
    if (fd < 0) {
        return EXIT_FAILURE;
    }
    close(fd);
    {
        std::ofstream sh(path);
        // 1 行読んだら、result・preedit・notify を 1 回の出力でまとめて返す
        sh << "#!/bin/sh\n"
              "read line\n"
              "printf '%s\\n%s\\n%s\\n' "
              "'{\"event\":\"notify\",\"code\":\"early\"}' "
              "'{\"event\":\"result\",\"id\":1,\"consumed\":true}' "
              "'{\"event\":\"preedit\",\"session\":\"s\"}'\n"
              "read line\n";
    }
    chmod(path, 0700);
    setenv("NAGI_BRIDGE", path, 1);

    nagi::Bridge bridge;
    CHECK(bridge.ensureRunning());
    std::vector<std::string> seen;
    auto handler = [&](const nagi::json::Value &ev) {
        seen.push_back(ev["event"].str());
    };
    auto r = bridge.request("\"cmd\":\"key\"", handler);
    CHECK(r.has_value());
    CHECK(r && (*r)["consumed"].boolean());
    // 応答より前のイベントは待機中に処理される
    CHECK(seen.size() == 1 && seen[0] == "notify");
    // 応答の後ろのイベントは未処理で残り、呼び出し側が応答を反映した後に flush で取り出す
    CHECK(bridge.hasBuffered());
    bridge.flush(handler);
    CHECK(seen.size() == 2 && seen[1] == "preedit");
    CHECK(!bridge.hasBuffered());

    bridge.stop();
    unlink(path);
    if (failures == 0) {
        std::puts("bridge_test: ok");
    }
    return failures == 0 ? EXIT_SUCCESS : EXIT_FAILURE;
}
