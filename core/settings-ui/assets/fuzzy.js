// 「曖昧入力」ページ（設定画面のページの 1 つ。app.js が window.NagiPages から読んで描画する）。
// 項目はコアの記述子（/api/settings）の行をそのまま使う。保存・検証・反映は他の設定と同じ経路。
(function () {
  "use strict";

  // 曖昧入力（fuzzy.*）の項目。実行環境に無い項目（タッチ位置は iOS のみ）は出さない
  var BASIC = ["input.fuzzy.enabled", "input.fuzzy.strength", "input.fuzzy.max_candidates"];
  var KINDS = ["input.fuzzy.kinds", "input.fuzzy.use_touch_coords", "input.fuzzy.misspellings", "input.fuzzy.personalize"];
  var RETRO = ["input.fuzzy.retro_review"];

  function renderFuzzy(ui) {
    var el = ui.el;
    function items(keys) {
      var out = [];
      keys.forEach(function (k) { var i = ui.itemByKey(k); if (i) out.push(i); });
      return out;
    }
    function group(title, desc, keys) {
      var list = items(keys);
      if (list.length === 0) return null;
      return ui.section(title, desc, ui.itemsCard(list));
    }
    function goLearning() {
      var nav = document.querySelector('.nav-item[data-page="learning"]');
      if (nav) nav.click();
      else ui.toast("左の一覧から「学習と抑制語」を選んでください", true);
    }
    var retroNote = el("div", { "class": "card-pad stack" }, [
      el("p", { text: "文節を確定したあと、続きの読みを打ち始めた時点で、直前に確定した文節が打ち間違いだった可能性を見直し、修正候補を控えめに出します。" }),
      el("p", { "class": "muted small", text: "確定した内容はメモリ上にだけ短時間保持し、保存しません。曖昧入力がオフのときは働きません。候補を選ぶと、確定済みの文字列がその場で置き換わります。" })
    ]);
    var retroItems = items(RETRO);
    var retroCard = ui.card([retroNote].concat(retroItems.length ? [ui.itemsCard(retroItems)] : []));
    var suppress = ui.card([
      el("div", { "class": "card-pad stack" }, [
        el("p", { text: "「もしかして」候補や変換候補に毎回出てくる不要な表記は、抑制語として登録すると出なくなります。" }),
        el("div", { "class": "buttons" }, [ui.button("学習と抑制語を開く", "", "eye", goLearning)])
      ])
    ]);
    return ui.frag([
      ui.hero("曖昧入力", "キーの打ち間違い（隣のキーの押し間違い・打ち忘れ・打ち順の入れ替え・濁点の付け忘れなど）を、「もしかして」の候補として変換候補に混ぜます。入力中の文字は打った通りのままで、自動では置き換えません。"),
      group("曖昧入力の強さ", "強いほど拾える代わりに、不要な候補も増えます。", BASIC),
      group("補正の種類と学習", "どの種類の打ち間違いを拾うか、候補の出やすさを自分の癖に合わせるかを決めます。", KINDS),
      ui.section("確定後の見直し", "", retroCard),
      ui.section("抑制語", "", suppress)
    ]);
  }

  window.NagiPages = window.NagiPages || [];
  window.NagiPages.push({ id: "fuzzy", title: "曖昧入力", icon: "sparkle", group: "input", order: 40, render: renderFuzzy });
})();
