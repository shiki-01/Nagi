// 最小限の JSON ヘルパー（外部ライブラリ不要）。
// nagi-linux-bridge との改行区切り JSON の読み取り（parse）と、文字列の書き出し（quote）だけを行う。
#pragma once

#include <charconv>
#include <cstdint>
#include <cstdlib>
#include <optional>
#include <string>
#include <utility>
#include <vector>

namespace nagi::json {

class Value {
public:
    enum class Type { Null, Bool, Number, String, Array, Object };

    Type type = Type::Null;
    bool boolValue = false;
    double numberValue = 0;
    std::string stringValue;
    std::vector<Value> items;
    std::vector<std::pair<std::string, Value>> members;

    bool isNull() const { return type == Type::Null; }
    bool isObject() const { return type == Type::Object; }

    // 無い・型違いは Null（以降の取得はすべて既定値を返す）
    const Value &operator[](const std::string &key) const {
        if (type == Type::Object) {
            for (const auto &m : members) {
                if (m.first == key) {
                    return m.second;
                }
            }
        }
        return null();
    }
    const Value &at(size_t i) const {
        return (type == Type::Array && i < items.size()) ? items[i] : null();
    }
    size_t size() const { return type == Type::Array ? items.size() : 0; }

    std::string str(const std::string &def = {}) const {
        return type == Type::String ? stringValue : def;
    }
    int64_t integer(int64_t def = 0) const {
        return type == Type::Number ? static_cast<int64_t>(numberValue) : def;
    }
    bool boolean(bool def = false) const {
        return type == Type::Bool ? boolValue : def;
    }

    static const Value &null() {
        static const Value v;
        return v;
    }
};

namespace detail {

class Parser {
public:
    explicit Parser(const std::string &s) : s_(s) {}

    std::optional<Value> parseDocument() {
        Value v;
        if (!parseValue(v, 0)) {
            return std::nullopt;
        }
        skipSpace();
        if (pos_ != s_.size()) {
            return std::nullopt;
        }
        return v;
    }

private:
    static constexpr int kMaxDepth = 64;
    const std::string &s_;
    size_t pos_ = 0;

    void skipSpace() {
        while (pos_ < s_.size() && (s_[pos_] == ' ' || s_[pos_] == '\t' ||
                                    s_[pos_] == '\n' || s_[pos_] == '\r')) {
            ++pos_;
        }
    }
    bool consume(char c) {
        skipSpace();
        if (pos_ < s_.size() && s_[pos_] == c) {
            ++pos_;
            return true;
        }
        return false;
    }
    bool literal(const char *word) {
        size_t n = 0;
        while (word[n] != '\0') {
            ++n;
        }
        if (s_.compare(pos_, n, word) != 0) {
            return false;
        }
        pos_ += n;
        return true;
    }

    bool parseValue(Value &out, int depth) {
        if (depth > kMaxDepth) {
            return false;
        }
        skipSpace();
        if (pos_ >= s_.size()) {
            return false;
        }
        switch (s_[pos_]) {
        case '{':
            return parseObject(out, depth);
        case '[':
            return parseArray(out, depth);
        case '"':
            out.type = Value::Type::String;
            return parseString(out.stringValue);
        case 't':
            out.type = Value::Type::Bool;
            out.boolValue = true;
            return literal("true");
        case 'f':
            out.type = Value::Type::Bool;
            out.boolValue = false;
            return literal("false");
        case 'n':
            out.type = Value::Type::Null;
            return literal("null");
        default:
            return parseNumber(out);
        }
    }

    bool parseNumber(Value &out) {
        // JSON の数値文法を ASCII で切り出し、ロケール非依存の from_chars で変換する
        size_t i = pos_;
        auto digits = [&]() {
            size_t start = i;
            while (i < s_.size() && s_[i] >= '0' && s_[i] <= '9') {
                ++i;
            }
            return i > start;
        };
        if (i < s_.size() && s_[i] == '-') {
            ++i;
        }
        if (i < s_.size() && s_[i] == '0') {
            ++i;
        } else if (!digits()) {
            return false;
        }
        if (i < s_.size() && s_[i] == '.') {
            ++i;
            if (!digits()) {
                return false;
            }
        }
        if (i < s_.size() && (s_[i] == 'e' || s_[i] == 'E')) {
            ++i;
            if (i < s_.size() && (s_[i] == '+' || s_[i] == '-')) {
                ++i;
            }
            if (!digits()) {
                return false;
            }
        }
        double d = 0;
        auto res = std::from_chars(s_.data() + pos_, s_.data() + i, d);
        if (res.ec == std::errc::invalid_argument || res.ptr != s_.data() + i) {
            return false;
        }
        pos_ = i;
        out.type = Value::Type::Number;
        out.numberValue = d;
        return true;
    }

    bool parseObject(Value &out, int depth) {
        out.type = Value::Type::Object;
        ++pos_; // '{'
        if (consume('}')) {
            return true;
        }
        for (;;) {
            skipSpace();
            std::string key;
            if (pos_ >= s_.size() || s_[pos_] != '"' || !parseString(key)) {
                return false;
            }
            if (!consume(':')) {
                return false;
            }
            Value v;
            if (!parseValue(v, depth + 1)) {
                return false;
            }
            out.members.emplace_back(std::move(key), std::move(v));
            if (consume(',')) {
                continue;
            }
            return consume('}');
        }
    }

    bool parseArray(Value &out, int depth) {
        out.type = Value::Type::Array;
        ++pos_; // '['
        if (consume(']')) {
            return true;
        }
        for (;;) {
            Value v;
            if (!parseValue(v, depth + 1)) {
                return false;
            }
            out.items.push_back(std::move(v));
            if (consume(',')) {
                continue;
            }
            return consume(']');
        }
    }

    static void appendUtf8(std::string &out, uint32_t cp) {
        if (cp < 0x80) {
            out += static_cast<char>(cp);
        } else if (cp < 0x800) {
            out += static_cast<char>(0xC0 | (cp >> 6));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        } else if (cp < 0x10000) {
            out += static_cast<char>(0xE0 | (cp >> 12));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        } else {
            out += static_cast<char>(0xF0 | (cp >> 18));
            out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        }
    }

    bool hex4(uint32_t &out) {
        if (pos_ + 4 > s_.size()) {
            return false;
        }
        out = 0;
        for (int i = 0; i < 4; ++i) {
            char c = s_[pos_++];
            out <<= 4;
            if (c >= '0' && c <= '9') {
                out |= static_cast<uint32_t>(c - '0');
            } else if (c >= 'a' && c <= 'f') {
                out |= static_cast<uint32_t>(c - 'a' + 10);
            } else if (c >= 'A' && c <= 'F') {
                out |= static_cast<uint32_t>(c - 'A' + 10);
            } else {
                return false;
            }
        }
        return true;
    }

    bool parseString(std::string &out) {
        ++pos_; // opening quote
        while (pos_ < s_.size()) {
            char c = s_[pos_++];
            if (c == '"') {
                return true;
            }
            if (c != '\\') {
                out += c;
                continue;
            }
            if (pos_ >= s_.size()) {
                return false;
            }
            char e = s_[pos_++];
            switch (e) {
            case '"': out += '"'; break;
            case '\\': out += '\\'; break;
            case '/': out += '/'; break;
            case 'b': out += '\b'; break;
            case 'f': out += '\f'; break;
            case 'n': out += '\n'; break;
            case 'r': out += '\r'; break;
            case 't': out += '\t'; break;
            case 'u': {
                uint32_t cp = 0;
                if (!hex4(cp)) {
                    return false;
                }
                if (cp >= 0xD800 && cp <= 0xDBFF) {
                    // 上位サロゲートは下位とのペアが必須
                    if (pos_ + 1 >= s_.size() || s_[pos_] != '\\' ||
                        s_[pos_ + 1] != 'u') {
                        return false;
                    }
                    pos_ += 2;
                    uint32_t low = 0;
                    if (!hex4(low) || low < 0xDC00 || low > 0xDFFF) {
                        return false;
                    }
                    cp = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
                } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
                    return false; // 孤立した下位サロゲート
                }
                appendUtf8(out, cp);
                break;
            }
            default:
                return false;
            }
        }
        return false;
    }
};

} // namespace detail

inline std::optional<Value> parse(const std::string &text) {
    return detail::Parser(text).parseDocument();
}

// JSON 文字列リテラル（引用符付き）
inline std::string quote(const std::string &s) {
    static const char *hex = "0123456789abcdef";
    std::string out = "\"";
    for (unsigned char c : s) {
        switch (c) {
        case '"': out += "\\\""; break;
        case '\\': out += "\\\\"; break;
        case '\n': out += "\\n"; break;
        case '\r': out += "\\r"; break;
        case '\t': out += "\\t"; break;
        default:
            if (c < 0x20) {
                out += "\\u00";
                out += hex[c >> 4];
                out += hex[c & 0xF];
            } else {
                out += static_cast<char>(c);
            }
        }
    }
    out += '"';
    return out;
}

} // namespace nagi::json
