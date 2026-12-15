#include "../src/json.h"

#include <clocale>
#include <cstdio>
#include <cstdlib>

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
    using nagi::json::parse;
    using nagi::json::quote;

    auto v = parse(R"({"event":"result","id":3,"consumed":true,
        "commit":"確定\n\"q\"","preedit":{"text":"かな","cursor":6,
        "spans":[{"start":0,"end":6,"style":"focus"}]},"x":null,"n":-1.5e1})");
    CHECK(v.has_value());
    CHECK((*v)["event"].str() == "result");
    CHECK((*v)["id"].integer() == 3);
    CHECK((*v)["consumed"].boolean());
    CHECK((*v)["commit"].str() == "確定\n\"q\"");
    CHECK((*v)["preedit"]["spans"].size() == 1);
    CHECK((*v)["preedit"]["spans"].at(0)["style"].str() == "focus");
    CHECK((*v)["preedit"]["cursor"].integer() == 6);
    CHECK((*v)["x"].isNull());
    CHECK((*v)["n"].numberValue == -15.0);
    // 無いキー・型違いは既定値
    CHECK((*v)["nope"]["deeper"].str("d") == "d");
    CHECK((*v)["id"].str("d") == "d");
    CHECK(!(*v)["commit"].boolean());
    CHECK((*v)["preedit"].at(0).isNull());

    // \u エスケープ（サロゲートペア含む）
    auto u = parse(R"("あ😀\/")");
    CHECK(u && u->str() == "あ😀/");

    // 不正入力
    CHECK(!parse("").has_value());
    CHECK(!parse("{").has_value());
    CHECK(!parse(R"({"a":1,})").has_value());
    CHECK(!parse(R"({"a":1} x)").has_value());
    // 孤立サロゲートは不正な UTF-8 になるので拒否
    CHECK(!parse(R"("\ud83d")").has_value());
    CHECK(!parse(R"("\ud83dx")").has_value());
    CHECK(!parse(R"("\ude00")").has_value());
    CHECK(!parse(R"("\ud83d\u0041")").has_value());
    // 数値はロケール非依存（カンマ小数のロケールでも "1.5" を読める）
    for (const char *loc : {"de_DE.UTF-8", "fr_FR.UTF-8", "ja_JP.UTF-8"}) {
        if (std::setlocale(LC_NUMERIC, loc)) {
            break;
        }
    }
    auto num = parse("[1.5,-0.25,1e2,0]");
    CHECK(num && num->at(0).numberValue == 1.5 && num->at(1).numberValue == -0.25 &&
          num->at(2).numberValue == 100.0 && num->at(3).numberValue == 0.0);
    CHECK(!parse("01").has_value());
    CHECK(!parse("1.").has_value());
    CHECK(!parse("-").has_value());
    CHECK(!parse("1e").has_value());
    std::setlocale(LC_NUMERIC, "C");
    CHECK(!parse(R"("abc)").has_value());
    CHECK(!parse("tru").has_value());
    std::string deep(200, '[');
    CHECK(!parse(deep).has_value());

    // quote
    CHECK(quote("a\"b\\c\n\t\x01") == "\"a\\\"b\\\\c\\n\\t\\u0001\"");
    CHECK(quote("あ") == "\"あ\"");
    auto q = parse(quote("日本語\"\n"));
    CHECK(q && q->str() == "日本語\"\n");

    if (failures == 0) {
        std::puts("json_test: ok");
    }
    return failures == 0 ? EXIT_SUCCESS : EXIT_FAILURE;
}
