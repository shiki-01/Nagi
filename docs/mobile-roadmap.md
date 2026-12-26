# モバイル対応ロードマップ

v0.1 draft（2026-09-30 作成、2026-12-26 基準反映）。`docs/mobile-design.md`（設計）と `docs/decisions.md` H 節（決定）を前提に、着手順とデスクトップ側の修正をまとめる。

## 0. 現在の状況（2026-12-26）

**実際の着手順は、計画（Android 先行）と異なり、iOS を先に進めている**（Apple Developer Program に加入し、TestFlight で実機検証を回せるようになったため。H-15）。そのため M2（フリック・学習）の一部を iOS で前倒しで実装している。

| 項目 | 状況 |
| --- | --- |
| D-1 辞書の mmap 化 | **完了**（形式は変えず、要素ごとの読み出しに。拡張で +61MB → +0.2MB。H-7） |
| D-2 `insert_reading` / `perform_action` | **完了**（12 キーのトグル・フリック・濁点循環をコアで解決。H-11） |
| D-3 クロスビルド CI | **完了**（`ci.yml` の `mobile` ジョブで `aarch64-linux-android` / `aarch64-apple-ios` の `cargo check`（llama 無し）。iOS は `ios-testflight` で毎回ビルドも行う） |
| D-4 `initialize` の capability | コア側は実装済み（2026-10-14、H-16）: `initialize.params.capabilities`（`input_method` / `environment`）と `set_environment.memory_budget_mb` でメモリ上限・電源・熱・メモリ逼迫を受け取りプロファイル判定に反映。LLM だけの解放・再読み込み（`unload_model` / `reload_model`、メモリ逼迫 critical で自動解放）も実装済み。iOS 側の追従は済み（`NagiSession.swift`・`NagiEnvironment.swift`・`KeyboardModel.swift` で capabilities・`set_environment`・`get_key_table` を使う。2026-10-22 に実機で確認済み・問題なし（`docs/ios-device-checklist.md` §2）。複製表 `KanaKeyTable.swift` はフォールバックとして残る） |
| D-5 複数プロセスの同時アクセス | **コア側完了（H-150）・実機真同時書き込みのみ未検証**（ホストが学習ファイルを直接消す経路とコアの flush は `learning.lock` の flock 下で 3 者マージ（2026-10-21 に 2 スレッド・3 プロセス同時 flush のテストで確認）。さらに H-150 でユーザー辞書・抑制語・英字学習・復元書き込みも `FlushLock`（`<path>.lock` を消さない flock）に対応し同時書き込みテストを追加、`frontend-ios-spike/Shared/NagiFileLock.swift` の古いコメントも整合済み。実機は順番の確認のみ（学習データの削除。2026-10-23。残りは実機での真の同時書き込み確認のみ）） |
| D-6 予測変換の要件 | 一部実装済み。要件は `docs/ime-design-doc.md` §4.11、`docs/mobile-design.md` §4.2・§5.2 に追記。入力中の候補（H-14 で 12 件・部分変換 → **H-151 で読み全体 30 件・`convert.suggest_max` 既定 200 件・接頭辞長別 30/10/8/6 件＋前方一致予測混合・末尾 5 表記保証・次語候補 `×` ボタンへ拡充**）・確定直後の次語予測（`predict.next_word`。LLM なしのバイグラム。H-19。実機確認済み）・英字入力の予測候補/スペル訂正/自動修正（H-146）・QWERTY 上段上フリック数字誤爆訂正（H-153）を実装済み（H-146 / H-151 / H-153 は iOS で CI・実機確認済み、Android のみ実機確認待ち）。Tab の前方一致の予測（G-23）は iOS に Tab キーが無いため iOS では使われない。未決: LLM による次語、次語の文脈（直前 1 語のみ） |
| M0 実機での技術検証（iOS） | **ほぼ完了**（拡張の上限 約 177MB、xsmall・small とも拡張内で動作、応答時間は同期待ち 30ms + 非同期の差し替えで目標内、C ABI の非同期通知を確認。H-6〜H-10）。SideStore 検証は不要。Android は未着手 |
| M1 Android MVP | **実装済み（実機未確認）**: JNI 層 `core/jni`、`frontend-android/`、`android-apk.yml`（`android-v0.1.7` 公開済み）。さらに H-151（候補拡充・末尾 5 表記・次語 `×`）・H-153（上フリック数字誤爆訂正）・H-160（`set_layout_geometry` 動的フリックマップ・グライド入力 G3・`data_assets` 自動生成）・H-162（スタイル変換進行通知 UI）を実装済み（CI・実機確認待ち）。決定は H-76・H-86・H-160 |
| M2 フリック・学習・範囲操作 | Android は H-86 で実装（フリック・文節操作・ユーザー辞書・学習、実機未確認）。iOS もフリック・ユーザー辞書 UI・学習（D-5 の排他ロック完全化は H-150 で完了）を実装済み。範囲操作の UI は未着手 |
| M3 iOS | **進行中（外部テスト中）**: TestFlight で外部テストを公開中（Beta App Review 承認済み、ビルド `#92`（1.0.0 (92)）、公開リンク `https://testflight.apple.com/join/SteBd7Vz`、`/privacy` 確定・公開済み）。実装済み（実機未確認の項目あり。`docs/ios-device-checklist.md`・`docs/pending-checks.md`）: かな 12 キー・フリック・変換・候補・部分変換・英字、データ駆動レイアウト（`docs/ios-keyboard-layout.md`。toggle・長押し・shortcut・片手モード）、設定タブ（シンプル/詳細。`docs/ios-settings.md` §4 段階 4 のコア記述子・iOS 設定 UI も実装済み）、レイアウト管理（取り込み・割当・`nagi://layout`）、初回案内・データ・About、診断ログ。サイト（`web/`）にレイアウト編集 GUI。ユーザー辞書の登録・編集 UI。既定モデルは small（未選択時は端末の予算で自動選択。H-22(c)）。2026-10-15〜16 の追加（H-27〜H-33）: 確定方式は `insert` が既定（H-28）、候補を選ぶと次の文節へ進み候補バーで注目文節を強調（H-29）、フリック・長押しの取り消し（H-30・H-31）、英字 12 キーのトグル入力（H-31）、触覚・クリック音の互換モード（`keyboard.sound` は `off` / `compat`、既定 `compat`。H-30・H-31）、入力欄の種類によるレイアウト自動選択と改行キーの表示（`keyboard.layout_by_field`、既定 true。H-32）。「キーボードが切り替わる」は iOS のキーボード選択が原因で Nagi 側では直せない（H-33。H-27 の LLM 二重化の仮説は撤回）。部分変換の不具合 U-1 は解消済み（確定方式 `insert`。H-28・H-31）。2026-11〜12 の追加・確認状況: 英字予測・スペル訂正・自動修正（H-146）、候補拡充（読み全体 30 件・`suggest_max` 200 件・末尾 5 表記保証・次語 `×` ボタン、H-151）、QWERTY 上段上フリック数字誤爆訂正（H-153）、Discord 対策の未確定文字列食い違い破棄＋`DiagLog` 強化（H-154）は iOS 実機確認済み。さらに H-161（速打ち音/触覚・`retro_review`・`exp.reconvert`・スタイルモデル導線・詳細設定・括弧自動閉じ）、H-162（`style_pending`/`style_done` 候補バーバナー）、H-167（4 モデルダウンロードボタン＆配布リンク）を追加実装済み（実機確認待ち）。残り: 残項目の実機確認、本物のアイコン、堅牢性（メモリ警告・電源の実機確認、他機種）、見た目の調整。タブは 5 つに整理済み（ホーム / 入力テスト / 設定 / レイアウト / About。2026-10-22 に実機で確認済み・問題なし） |
| M4 スタイル変換等 | Android の設定 GUI は H-86 で実装。スタイル変換は H-150（コア基盤）・H-155（`Qwen2.5-1.5B/0.5B` 選定）・H-156（`fetch-style-model`）・H-157（プロンプト調整）・H-161（iOS モデル取り込み導線）・H-162（`style_pending`/`style_done` 全 4 フロント配線・`imserver --install-style-model`）まで実装済み（CI・実機確認待ち） |

## 1. 着手順の方針

- 設計の制約は厳しい側（iOS）に合わせる。ただし実装・検証は Android を先行する（H-2 の既存決定と整合）。
  - iOS 拡張は子プロセス不可・メモリ上限が数十 MB 級・SideStore 配布で（当時の前提。H-15 で TestFlight 配布に変更）、実装の試行回数が稼ぎにくい。Android で FFI・タッチ入力・辞書共有の仕組みを先に確立する。
  - 「厳しい側に合わせる」は実装順ではなくコア設計の基準として適用する。辞書は mmap 前提、LLM は `minimal` で常用に耐える、依存は iOS/Android 両方でビルド可能、を Android 実装中も守る。
- iOS の致命的リスク（拡張のメモリ上限。SideStore は H-15 で不要になった）は M0 で実測し、Android 実装に入る前に判定する。iOS が成立しない場合の設計変更を早く知るため。

## 2. デスクトップ側の先行修正（D 系）

モバイル着手前にデスクトップ開発と並行して行う。いずれもデスクトップ単体でも価値がある変更に限る。

| ID | 内容 | 完了条件 | 根拠 |
| --- | --- | --- | --- |
| D-1 | 辞書形式を mmap 可能にする（アラインメント・オフセット表現。読み込みの mmap 化は形式変更後） | `nagi-dict.bin` を `std::fs::read` せず参照でき、既存の精度評価（`nagi-eval --no-llm`）が変わらない | progress #6、H-3 |
| D-2 | `insert_reading` / `perform_action` をプロトコルに追加（フリック等のかな直接挿入。Action 駆動のまま） | `core/protocol` に追加、`gen-types` / `check-types` 通過、状態機械のゴールデンテスト追加 | progress #7、H-3/H-4 |
| D-3 | モバイル向けクロスビルドの CI 化。`cargo check --target aarch64-apple-ios` / `aarch64-linux-android` を engine / romaji / dict / protocol / profile / infer（llama 無し）に対して実行。`sysinfo` の可否を確認し、不可なら trait で注入に変更 | CI で上記ターゲットの check が通る | mobile-design §3-6 |
| D-4 | `initialize` の capability で、メモリ上限・電源状態・熱状態・入力方式（物理キー/タッチ）をホストから受け取れるようにし、プロファイル判定をこれに従わせる（OS 問い合わせをコア内に持たない） | デスクトップでも同経路で動作。`profile` が `sysinfo` に直接依存しない | mobile-design §3-2 |
| D-5 | 学習ファイルとユーザー辞書の複数プロセス同時アクセス対策（キーボード拡張と本体アプリが同じ App Group / アプリ領域を触る）。排他制御と原子的書き込みの再点検 | 2 プロセス同時 flush のテストが通る | mobile-design §2 |
| D-6 | 予測変換の仕様を確定する（G-44 は現状仕様で確定済み。モバイルは予測候補バーが主要 UI のため、候補供給と件数・順位の要件を追記） | 設計書に要件を追記 | decisions G-44 |

D-1・D-2・D-3 は先行して実施する。D-4〜D-6 は M0 の結果を見て具体化する。

## 3. モバイルのマイルストーン

| M | 内容 | DoD |
| --- | --- | --- |
| M0 | 技術検証（実機） | 下記の実測結果が `docs/decisions.md` に記録されている |
| M1 | FFI 層 + Android MVP | `core/ffi/`（UniFFI）で `handle_line` を公開し、AAR を生成。InputMethodService でフリック/QWERTY 入力・候補バー・確定が動き、`minimal` プロファイルで日常入力に使える |
| M2 | Android 拡張 | 学習・ユーザー辞書・本体アプリでのデータ更新・更新確認（ed25519 検証）。LLM 変換（可能な端末のみ）とプロファイル自動切替 |
| M3 | iOS | XCFramework。Custom Keyboard Extension + 本体アプリ（App Group 共有）。M0 のメモリ実測に基づき、`auto` は `light` から開始し、実測余裕に応じて昇格（H-9、`docs/ios-settings.md` の `profile.mode`） |
| M4 | スタイル変換等の拡張 | デスクトップ Phase 4 の機能をモバイルに展開 |

### M0 の実測項目（優先順）

1. iOS キーボード拡張で、mmap した辞書 + Viterbi が動く際の常駐メモリと、拡張が強制終了される閾値
2. iOS 拡張で LLM（zenz-v3.1-small の GGUF）が載るか。載らない場合は本体アプリ側での推論やオンデバイス外の代替は採らず、`minimal` 固定とする
3. ~~SideStore 配布で App Group と Custom Keyboard が実際に動作するか~~ → TestFlight 配布に変更（H-15）。App Group と拡張は TestFlight で動作を確認済み
4. UniFFI 経由の 1 キーあたりのレイテンシ（JSON 文字列渡しと型渡しの比較）。目標は既存の p95 < 16ms（ひらがな反映）を維持
5. Android で `android:process` 分離した IME サービスのメモリと、コールドスタート時間
6. azooKey のキーボード UI・拡張構成の調査（参考実装）

## 4. 依存関係と順序

```
D-1 mmap ─┐
D-2 insert_reading ─┼─▶ M0（実測）─▶ M1（Android MVP）─▶ M2 ─▶ M3（iOS）─▶ M4
D-3 クロスビルドCI ─┘        │
                            └─ iOS 不成立時は M3 の方式を再検討
```

- デスクトップの Phase 2 以降（ライブ変換・学習・範囲操作等）と D 系は並行可能。ただしモバイルの M1 着手はデスクトップ Phase 1〜2 の完了後とする（mobile-design §7 に従う）。
- D-1・D-2 は状態機械・辞書の破壊的変更を含むため、デスクトップ側の機能追加が増える前に済ませる。

## 5. 未決事項

- iOS 拡張で LLM が載らなかった場合の品質許容ライン（`minimal` の精度目標）
- タッチ UI（フリック配列・QWERTY・候補バー）の実装をどこまでネイティブに持ち、コアに何を置くか（ロジックはコア、描画はフロントの原則は維持）
- M1 の UI 実装言語（Kotlin + Compose を想定）
