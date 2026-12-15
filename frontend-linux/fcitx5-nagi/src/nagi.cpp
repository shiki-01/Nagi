#include "nagi.h"

#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/keysym.h>
#include <fcitx-utils/textformatflags.h>
#include <fcitx/event.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputpanel.h>
#include <fcitx/text.h>
#include <fcitx/userinterface.h>

#include <ctime>

namespace nagi {

namespace {

// nagi-linux の `keys::state` と同じビット（Fcitx5 の KeyState と X11 の修飾マスクは同値）
constexpr uint32_t kShift = 1U << 0;
constexpr uint32_t kCapsLock = 1U << 1;
constexpr uint32_t kCtrl = 1U << 2;
constexpr uint32_t kAlt = 1U << 3;
constexpr uint32_t kSuper = 1U << 6;
constexpr uint32_t kSuper2 = 1U << 26; // Gtk の仮想 Super

uint32_t bridgeState(const fcitx::KeyStates &states) {
    uint32_t raw = states.toInteger();
    uint32_t out = raw & (kShift | kCapsLock | kCtrl | kAlt | kSuper);
    if (raw & kSuper2) {
        out |= kSuper;
    }
    return out;
}

// Shift_L .. Hyper_R。離上もブリッジへ送る（右⌘単独タップなど）
bool isModifierSym(uint32_t sym) { return sym >= 0xffe1 && sym <= 0xffee; }

std::string hex(const fcitx::ICUUID &uuid) {
    static const char *digits = "0123456789abcdef";
    std::string out;
    for (uint8_t b : uuid) {
        out += digits[b >> 4];
        out += digits[b & 0xF];
    }
    return out;
}

std::string field(const char *name, const std::string &value) {
    return std::string("\"") + name + "\":" + json::quote(value);
}

std::string sessionField(const std::string &session) {
    return field("session", session);
}

constexpr uint64_t kMessageMs = 3000;

// 候補ウィンドウの 1 候補。選択（マウス・番号キー）はエンジンへ委譲する
class NagiCandidateWord final : public fcitx::CandidateWord {
public:
    NagiCandidateWord(NagiEngine *engine, int index, std::string surface)
        : fcitx::CandidateWord(fcitx::Text(std::move(surface))),
          engine_(engine), index_(index) {}
    void select(fcitx::InputContext *ic) const override {
        engine_->selectCandidate(ic, index_);
    }

private:
    NagiEngine *engine_;
    int index_;
};

class NagiRetroWord final : public fcitx::CandidateWord {
public:
    NagiRetroWord(NagiEngine *engine, int index, std::string text)
        : fcitx::CandidateWord(fcitx::Text(std::move(text))), engine_(engine),
          index_(index) {}
    void select(fcitx::InputContext *ic) const override {
        engine_->acceptRetroReview(ic, index_);
    }

private:
    NagiEngine *engine_;
    int index_;
};

} // namespace

NagiEngine::NagiEngine(fcitx::Instance *instance) : instance_(instance) {}

std::string NagiEngine::sessionOf(fcitx::InputContext *ic) const {
    return hex(ic->uuid());
}

fcitx::InputContext *NagiEngine::findContext(const std::string &session) const {
    if (session.size() != 32) {
        return nullptr;
    }
    fcitx::ICUUID uuid{};
    for (size_t i = 0; i < uuid.size(); ++i) {
        char *end = nullptr;
        std::string byte = session.substr(i * 2, 2);
        unsigned long v = std::strtoul(byte.c_str(), &end, 16);
        if (end != byte.c_str() + 2) {
            return nullptr;
        }
        uuid[i] = static_cast<uint8_t>(v);
    }
    return instance_->inputContextManager().findByUUID(uuid);
}

void NagiEngine::watchBridge() {
    if (!bridge_.running()) {
        io_.reset();
        return;
    }
    if (io_ && ioGeneration_ != bridge_.generation()) {
        io_.reset(); // 再起動前の（閉じた）fd を握っている
    }
    if (io_) {
        return;
    }
    ioGeneration_ = bridge_.generation();
    io_ = instance_->eventLoop().addIOEvent(
        bridge_.fd(), fcitx::IOEventFlag::In,
        [this](fcitx::EventSource *, int, fcitx::IOEventFlags) {
            bool alive = bridge_.pump([this](const json::Value &ev) { onEvent(ev); });
            if (!alive) {
                io_.reset(); // 次のキー入力で再起動する
            }
            return true;
        });
}

bool NagiEngine::prepare(fcitx::InputContext *ic) {
    if (!bridge_.ensureRunning()) {
        return false;
    }
    watchBridge();
    std::string session = sessionOf(ic);
    auto it = focusGeneration_.find(session);
    if (it == focusGeneration_.end() || it->second != bridge_.generation()) {
        // 起動直後・再起動後: コンテキストを送り、フォーカスを知らせる
        focusGeneration_[session] = bridge_.generation();
        secureSent_.erase(session);
        sendContext(ic, true);
        if (auto r = request("\"cmd\":\"focus_in\"," + sessionField(session))) {
            applyResult(ic, *r);
        }
    }
    return bridge_.running();
}

std::optional<json::Value> NagiEngine::request(const std::string &body) {
    auto r = bridge_.request(body, [this](const json::Value &ev) { onEvent(ev); });
    if (!r && !bridge_.running()) {
        io_.reset();
    }
    if (bridge_.hasBuffered()) {
        // 応答の後ろに続いて届いた通知は fd が読み切られていて EventLoop が再発火しないので、
        // 呼び出し元が応答を反映した直後（次のループ）に処理する
        flushTimer_ = instance_->eventLoop().addTimeEvent(
            CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC), 0,
            [this](fcitx::EventSourceTime *, uint64_t) {
                bridge_.flush([this](const json::Value &ev) { onEvent(ev); });
                return false;
            });
    }
    return r;
}

void NagiEngine::sendContext(fcitx::InputContext *ic, bool withSurrounding) {
    std::string session = sessionOf(ic);
    bool secure = ic->capabilityFlags().test(fcitx::CapabilityFlag::Password);
    std::string body = "\"cmd\":\"set_context\"," + sessionField(session) + "," +
                       field("app_id", ic->program()) +
                       ",\"secure_input\":" + (secure ? "true" : "false");
    secureSent_[session] = secure;
    // パスワード欄では周囲のテキストを渡さない
    if (withSurrounding && !secure &&
        ic->capabilityFlags().test(fcitx::CapabilityFlag::SurroundingText) &&
        ic->surroundingText().isValid()) {
        body += "," + field("text", ic->surroundingText().text()) +
                ",\"cursor\":" + std::to_string(ic->surroundingText().cursor());
    }
    bridge_.post(body);
    watchBridge(); // 送信失敗でブリッジが停止していたら監視も外す
}

void NagiEngine::activate(const fcitx::InputMethodEntry &,
                          fcitx::InputContextEvent &event) {
    prepare(event.inputContext());
}

void NagiEngine::deactivate(const fcitx::InputMethodEntry &,
                            fcitx::InputContextEvent &event) {
    fcitx::InputContext *ic = event.inputContext();
    std::string session = sessionOf(ic);
    if (bridge_.running()) {
        // 入力中の文字列はエンジンが確定して返す
        if (auto r = request("\"cmd\":\"focus_out\"," + sessionField(session))) {
            applyResult(ic, *r);
        }
    }
    focusGeneration_.erase(session);
    secureSent_.erase(session);
    composing_.erase(session);
    retroActive_.erase(session);
    clearPanel(ic);
}

void NagiEngine::reset(const fcitx::InputMethodEntry &,
                       fcitx::InputContextEvent &event) {
    fcitx::InputContext *ic = event.inputContext();
    std::string session = sessionOf(ic);
    if (bridge_.running()) {
        request("\"cmd\":\"reset\"," + sessionField(session));
    }
    composing_.erase(session);
    retroActive_.erase(session);
    clearPanel(ic);
}

void NagiEngine::keyEvent(const fcitx::InputMethodEntry &,
                          fcitx::KeyEvent &keyEvent) {
    fcitx::InputContext *ic = keyEvent.inputContext();
    uint32_t sym = static_cast<uint32_t>(keyEvent.rawKey().sym());
    if (keyEvent.isRelease() && !isModifierSym(sym)) {
        return;
    }
    if (!prepare(ic)) {
        return; // エンジンが使えない間は素通し（入力を待たせない）
    }
    std::string session = sessionOf(ic);
    bool secure = ic->capabilityFlags().test(fcitx::CapabilityFlag::Password);
    auto sent = secureSent_.find(session);
    bool secureChanged = sent == secureSent_.end() || sent->second != secure;
    // 入力の開始時に周囲のテキストを渡す。パスワード欄の出入りも伝える
    if (secureChanged || !composing_.count(session)) {
        sendContext(ic, !composing_.count(session));
    }

    // 確定直後の修正候補が出ているときは数字キーで採用する。それ以外のキーは候補を閉じる
    if (retroActive_.count(session) && !keyEvent.isRelease()) {
        uint32_t digit = sym - static_cast<uint32_t>(FcitxKey_1);
        if (digit < 9 && (bridgeState(keyEvent.rawKey().states()) &
                          (kCtrl | kAlt | kSuper)) == 0) {
            acceptRetroReview(ic, static_cast<int>(digit));
            keyEvent.filterAndAccept();
            return;
        }
        retroActive_.erase(session);
        clearPanel(ic);
    }

    std::string body = "\"cmd\":\"key\"," + sessionField(session) +
                       ",\"keysym\":" + std::to_string(sym) +
                       ",\"keycode\":" + std::to_string(keyEvent.rawKey().code()) +
                       ",\"state\":" + std::to_string(bridgeState(keyEvent.rawKey().states())) +
                       ",\"release\":" + (keyEvent.isRelease() ? "true" : "false");
    auto r = request(body);
    if (!r) {
        return;
    }
    applyResult(ic, *r);
    if ((*r)["consumed"].boolean()) {
        keyEvent.filterAndAccept();
    }
}

void NagiEngine::selectCandidate(fcitx::InputContext *ic, int globalIndex) {
    if (!bridge_.running()) {
        return;
    }
    auto r = request("\"cmd\":\"select_candidate\"," + sessionField(sessionOf(ic)) +
                     ",\"index\":" + std::to_string(globalIndex));
    if (r) {
        applyResult(ic, *r);
    }
}

void NagiEngine::acceptRetroReview(fcitx::InputContext *ic, int index) {
    std::string session = sessionOf(ic);
    retroActive_.erase(session);
    clearPanel(ic);
    if (!bridge_.running()) {
        return;
    }
    auto r = request("\"cmd\":\"accept_retro_review\"," + sessionField(session) +
                     ",\"index\":" + std::to_string(index));
    if (r) {
        applyResult(ic, *r);
    }
}

// ---- 描画 ----

void NagiEngine::applyResult(fcitx::InputContext *ic, const json::Value &ev) {
    std::string session = sessionOf(ic);
    // 遡及修正・確定取消: 直前の確定文字列を消してから挿入する（UTF-16 単位だが BMP を想定して文字数として扱う）
    int64_t del = ev["delete_before"].integer();
    if (del > 0 && ic->capabilityFlags().test(fcitx::CapabilityFlag::SurroundingText)) {
        ic->deleteSurroundingText(-static_cast<int>(del), static_cast<unsigned int>(del));
    }
    std::string commit = ev["commit"].str();
    if (!commit.empty()) {
        ic->commitString(commit);
    }
    const json::Value &preedit = ev["preedit"];
    if (preedit.isObject()) {
        showPreedit(ic, preedit);
        if (preedit["text"].str().empty()) {
            composing_.erase(session);
        } else {
            composing_.insert(session);
        }
    }
    const json::Value &page = ev["candidates"];
    if (page.isObject()) {
        showCandidates(ic, page);
    }
    ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
}

void NagiEngine::showPreedit(fcitx::InputContext *ic, const json::Value &preedit) {
    std::string text = preedit["text"].str();
    fcitx::Text out;
    const json::Value &spans = preedit["spans"];
    size_t pos = 0;
    for (size_t i = 0; i < spans.size(); ++i) {
        size_t start = static_cast<size_t>(spans.at(i)["start"].integer());
        size_t end = static_cast<size_t>(spans.at(i)["end"].integer());
        if (start < pos || end > text.size() || start >= end) {
            continue;
        }
        if (start > pos) {
            out.append(text.substr(pos, start - pos), fcitx::TextFormatFlag::Underline);
        }
        fcitx::TextFormatFlags flags{fcitx::TextFormatFlag::Underline};
        if (spans.at(i)["style"].str() == "focus") {
            flags |= fcitx::TextFormatFlag::HighLight;
        }
        out.append(text.substr(start, end - start), flags);
        pos = end;
    }
    if (pos < text.size()) {
        out.append(text.substr(pos), fcitx::TextFormatFlag::Underline);
    }
    out.setCursor(text.empty() ? -1 : static_cast<int>(preedit["cursor"].integer()));
    if (ic->capabilityFlags().test(fcitx::CapabilityFlag::Preedit)) {
        ic->inputPanel().setClientPreedit(out);
    } else {
        ic->inputPanel().setPreedit(out);
    }
    ic->updatePreedit();
}

void NagiEngine::showCandidates(fcitx::InputContext *ic, const json::Value &page) {
    const json::Value &items = page["items"];
    if (!page["visible"].boolean() || items.size() == 0) {
        ic->inputPanel().setCandidateList(nullptr);
        return;
    }
    auto list = std::make_unique<fcitx::CommonCandidateList>();
    list->setPageSize(static_cast<int>(items.size()));
    list->setLayoutHint(fcitx::CandidateLayoutHint::Vertical);
    int base = static_cast<int>(page["base"].integer());
    for (size_t i = 0; i < items.size(); ++i) {
        list->append<NagiCandidateWord>(this, base + static_cast<int>(i),
                                        items.at(i)["surface"].str());
    }
    const json::Value &selected = page["selected"];
    if (selected.type == json::Value::Type::Number) {
        list->setGlobalCursorIndex(static_cast<int>(selected.integer()));
    }
    ic->inputPanel().setCandidateList(std::move(list));
}

void NagiEngine::showRetroReview(fcitx::InputContext *ic, const json::Value &ev) {
    const json::Value &cands = ev["candidates"];
    if (cands.size() == 0) {
        return;
    }
    auto list = std::make_unique<fcitx::CommonCandidateList>();
    list->setPageSize(static_cast<int>(cands.size()));
    list->setLayoutHint(fcitx::CandidateLayoutHint::Vertical);
    for (size_t i = 0; i < cands.size(); ++i) {
        list->append<NagiRetroWord>(this, static_cast<int>(i),
                                    cands.at(i)["surface"].str());
    }
    ic->inputPanel().setAuxUp(fcitx::Text(ev["original_surface"].str() + " → もしかして:"));
    ic->inputPanel().setCandidateList(std::move(list));
    retroActive_.insert(sessionOf(ic));
    ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
}

void NagiEngine::clearPanel(fcitx::InputContext *ic) {
    ic->inputPanel().reset();
    ic->updatePreedit();
    ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
}

void NagiEngine::showMessage(const json::Value &ev) {
    fcitx::InputContext *ic = instance_->mostRecentInputContext();
    if (!ic) {
        return;
    }
    std::string code = ev["code"].str();
    if (code == "style_pending" || code == "style_done") {
        messageTimer_.reset(); // 古いタイマーに表示を消されないようにする
    }
    if (code == "style_done") {
        ic->inputPanel().setAuxUp(fcitx::Text(""));
        ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
        return;
    }
    ic->inputPanel().setAuxUp(fcitx::Text(ev["message"].str()));
    ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
    if (code == "style_pending") {
        return; // style_done / style_error まで表示し続ける
    }
    std::string session = sessionOf(ic);
    messageTimer_ = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC) + kMessageMs * 1000, 0,
        [this, session](fcitx::EventSourceTime *, uint64_t) {
            if (auto *target = findContext(session)) {
                target->inputPanel().setAuxUp(fcitx::Text(""));
                target->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
            }
            return false;
        });
}

// ブリッジからの非同期イベント（応答待ちの間に届いたものも含む）
void NagiEngine::onEvent(const json::Value &ev) {
    std::string kind = ev["event"].str();
    if (kind == "notify") {
        showMessage(ev);
        return;
    }
    if (kind == "status") {
        return;
    }
    fcitx::InputContext *ic = findContext(ev["session"].str());
    if (!ic) {
        return;
    }
    if (kind == "preedit") {
        showPreedit(ic, ev["preedit"]);
        ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
    } else if (kind == "candidates") {
        showCandidates(ic, ev["candidates"]);
        ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
    } else if (kind == "retro_review") {
        showRetroReview(ic, ev);
    }
}

} // namespace nagi

FCITX_ADDON_FACTORY(nagi::NagiFactory);
