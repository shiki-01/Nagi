// Nagi の Fcitx5 入力メソッドエンジン。
//
// ロジックは持たない。キー・コンテキストを nagi-linux-bridge（Rust）へ渡し、返ってきた描画差分
// （確定文字列・プリエディット・候補ページ）を Fcitx5 の InputContext に反映するだけ。
#pragma once

#include "bridge.h"

#include <fcitx-utils/event.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/instance.h>

#include <memory>
#include <string>
#include <unordered_map>
#include <unordered_set>

namespace nagi {

class NagiEngine final : public fcitx::InputMethodEngineV2 {
public:
    explicit NagiEngine(fcitx::Instance *instance);

    void activate(const fcitx::InputMethodEntry &entry,
                  fcitx::InputContextEvent &event) override;
    void deactivate(const fcitx::InputMethodEntry &entry,
                    fcitx::InputContextEvent &event) override;
    void keyEvent(const fcitx::InputMethodEntry &entry,
                  fcitx::KeyEvent &keyEvent) override;
    void reset(const fcitx::InputMethodEntry &entry,
               fcitx::InputContextEvent &event) override;

    // 候補の選択（候補ウィンドウのマウス・番号選択から呼ばれる）
    void selectCandidate(fcitx::InputContext *ic, int globalIndex);
    // 確定直後の修正候補（retro_review）の採用
    void acceptRetroReview(fcitx::InputContext *ic, int index);

private:
    std::string sessionOf(fcitx::InputContext *ic) const;
    fcitx::InputContext *findContext(const std::string &session) const;

    // ブリッジを起動し、必要ならフォーカス・コンテキストを送り直す。使えなければ false（素通し）
    bool prepare(fcitx::InputContext *ic);
    void sendContext(fcitx::InputContext *ic, bool withSurrounding);
    std::optional<json::Value> request(const std::string &body);
    void onEvent(const json::Value &ev);

    void applyResult(fcitx::InputContext *ic, const json::Value &ev);
    void showPreedit(fcitx::InputContext *ic, const json::Value &preedit);
    void showCandidates(fcitx::InputContext *ic, const json::Value &page);
    void showRetroReview(fcitx::InputContext *ic, const json::Value &ev);
    void showMessage(const json::Value &ev);
    void clearPanel(fcitx::InputContext *ic);
    void watchBridge();

    fcitx::Instance *instance_;
    Bridge bridge_;
    std::unique_ptr<fcitx::EventSourceIO> io_;
    unsigned ioGeneration_ = 0;
    std::unique_ptr<fcitx::EventSourceTime> messageTimer_;
    std::unique_ptr<fcitx::EventSourceTime> flushTimer_;
    // セッション（IC）ごとに最後にフォーカスを送ったブリッジの世代
    std::unordered_map<std::string, unsigned> focusGeneration_;
    std::unordered_map<std::string, bool> secureSent_;
    std::unordered_set<std::string> composing_;
    std::unordered_set<std::string> retroActive_;
};

class NagiFactory : public fcitx::AddonFactory {
public:
    fcitx::AddonInstance *create(fcitx::AddonManager *manager) override {
        return new NagiEngine(manager->instance());
    }
};

} // namespace nagi
