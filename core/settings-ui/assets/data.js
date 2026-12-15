// 「データ・ファイル」ページの「辞書とモデル」節。配置状況の表示と、アプリ内での取得（imserver --install-data）。
// app.js の pageData が window.NagiDataSection(ui) を呼んで差し込む。
(function () {
  "use strict";

  function mb(bytes) { return Math.max(1, Math.round(bytes / (1024 * 1024))) + " MB"; }

  window.NagiDataSection = function (ui) {
    var el = ui.el;
    var statusEl = el("div", { "class": "stack" });
    var result = el("div", { "class": "result", role: "status", "aria-live": "polite", hidden: "" });
    var timer = null;
    var buttons = [];

    function setBusy(busy) { buttons.forEach(function (b) { b.disabled = busy; }); }
    function line(label, ok, text) {
      return el("div", { "class": "kv" }, [
        el("span", { "class": "kv-label", text: label }),
        el("span", { "class": "kv-value" }, [ui.badge(ok ? "ok" : "neutral", text, ok ? "check" : "minus", false)])
      ]);
    }
    function draw(s) {
      statusEl.textContent = "";
      var st = s.status;
      drawLinks(st.catalog);
      statusEl.appendChild(el("p", { "class": "path", text: st.data_dir || "（データの置き場は未定です）" }));
      statusEl.appendChild(line("辞書（nagi-dict.bin）", st.dict_bytes !== null, st.dict_bytes !== null ? mb(st.dict_bytes) : "なし"));
      var conv = st.models.filter(function (m) { return m.kind === "convert"; });
      var style = st.models.filter(function (m) { return m.kind === "style"; });
      statusEl.appendChild(line("変換モデル（zenz）", conv.length > 0, conv.length ? conv.map(function (m) { return m.name + "（" + mb(m.bytes) + "）"; }).join("、") : "なし"));
      statusEl.appendChild(line("スタイル変換モデル（Qwen2.5）", style.length > 0, style.length ? style.map(function (m) { return m.name + "（" + mb(m.bytes) + "）"; }).join("、") : "なし"));
      var inst = s.install;
      result.textContent = "";
      result.hidden = inst.state === "idle";
      if (inst.state === "running") {
        result.appendChild(el("div", { "class": "result-head" }, [ui.badge("info", "取得中", "info", true), el("span", { text: inst.message })]));
      } else if (inst.state === "done") {
        result.appendChild(el("div", { "class": "result-head" }, [ui.badge("ok", "完了", "check", false), el("span", { text: "取得しました。変換エンジンの再起動後に反映されます（入力を一度切り替えると読み込まれます）。" })]));
      } else if (inst.state === "failed") {
        result.appendChild(el("div", { "class": "result-head" }, [ui.badge("ng", "失敗", "x", false), el("span", { text: inst.message })]));
      }
      setBusy(inst.state === "running");
      return inst.state;
    }
    function refresh() {
      // ページを離れたら（要素が文書から外れたら）監視をやめる
      if (timer !== null && !document.body.contains(statusEl)) { stop(); return; }
      ui.api("/api/data/status", {}).then(function (s) {
        if (draw(s) === "running") schedule(); else stop();
      }, function (e) { statusEl.textContent = ""; statusEl.appendChild(el("p", { "class": "muted", text: e.message })); stop(); });
    }
    function schedule() { if (timer === null) timer = window.setInterval(refresh, 1500); }
    function stop() { if (timer !== null) { window.clearInterval(timer); timer = null; } }
    function start(model) {
      // 応答を待つ間に押し直されて 409 になるのを防ぐ
      setBusy(true);
      ui.api("/api/data/install", { model: model }).then(function () {
        refresh();
        schedule();
      }, function (e) { setBusy(false); ui.toast(e.message, true); });
    }
    function btn(label, model) {
      var b = ui.button(label, "", "download", function () { start(model); });
      buttons.push(b);
      return b;
    }
    // 手動取得用の配布情報（/api/data/status の catalog）。外部ブラウザで開く
    var linksEl = el("div", { "class": "stack" });
    function drawLinks(catalog) {
      linksEl.textContent = "";
      (catalog || []).forEach(function (m) {
        function link(label, href) {
          return el("a", { "class": "ext-link", href: href, target: "_blank", rel: "noopener noreferrer", text: label });
        }
        linksEl.appendChild(el("div", { "class": "kv" }, [
          el("span", { "class": "kv-label", text: m.name }),
          el("span", { "class": "kv-value" }, [
            el("span", { "class": "muted small", text: m.size + " / " + m.license + " / " + m.file + " " }),
            link("直接ダウンロード", m.download_url),
            document.createTextNode(" "),
            link("配布ページ", m.page_url)
          ])
        ]));
      });
    }
    var body = el("div", { "class": "card-pad stack" }, [
      statusEl,
      el("p", { "class": "muted", text: "辞書（Mozc OSS 辞書）と変換モデルは、ここから取得できます（ネットワークに接続します。取得済みのファイルは再利用されます）。" }),
      el("div", { "class": "buttons" }, [btn("辞書と変換モデル（標準）を取得", "small"), btn("辞書と軽量モデルを取得", "xsmall"), btn("辞書だけを取得", "none")]),
      el("p", { "class": "muted small", text: "スタイル変換モデル（Qwen2.5-1.5B / 0.5B）もここから取得できます（上の「models」フォルダへ保存され、[style] の model_path で指定できます）。" }),
      el("div", { "class": "buttons" }, [btn("スタイル変換モデル（標準 1.5B）を取得", "style-standard"), btn("スタイル変換モデル（軽量 0.5B）を取得", "style-light")]),
      result,
      el("p", { "class": "muted small", text: "手動で取得するときは、ダウンロードしたファイルを上の「models」フォルダへ置いてください（SHA-256 は配布ページの案内と /support の一覧で確認できます）。" }),
      linksEl
    ]);
    refresh();
    return ui.section("辞書とモデル", "", ui.card([body]));
  };
})();
