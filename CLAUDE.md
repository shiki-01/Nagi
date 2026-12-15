# Nagi

ローカルLLM（GPT-2級の小型モデル）によるニューラルかな漢字変換を中核とする日本語IME。
コアエンジン（プラットフォーム非依存）とフロントエンド（OS組み込み層）を分離して開発する。

- 設計書: `docs/ime-design-doc.md`（v0.2 draft）。本ファイルはその要約であり、詳細・根拠は設計書を参照すること
- 決定事項ログ: `docs/decisions.md`（決定の経緯・理由。設計書と食い違う場合はこちらが新しい）
- IME の bundle id: `com.shiki.inputmethod.Nagi`（macOS が入力メソッドとして認識するには `.inputmethod.` を含む必要があるため。設定/データの識別子は `com.shiki.nagi` のまま） / リポジトリ名: `nagi` / 配布・DL元ドメイン: `shiki-01.com`
- 対象: macOS（先行）/ Windows（後続）/ Linux（将来検討）/ iOS（**実装中**。TestFlight で実機検証。`docs/mobile-design.md`・`docs/mobile-roadmap.md`）/ Android（実装中。APK 配布、`android-v0.1.7` 公開済み）
- iOS の bundle id: ホスト `com.shiki01.nagi`、キーボード拡張 `com.shiki01.nagi.keyboard`、App Group `group.com.shiki01.nagi`（macOS の IME とは別。`docs/decisions.md` H-15）

## 現状

- **Phase 0（技術検証）は完了（Mozc OSS 辞書 + `zenz-v3.1-small` 確定、`docs/decisions.md` H-149）**: iOS の実機検証（拡張のメモリ上限・LLM の可否・応答時間、`docs/mobile-roadmap.md` M0）およびモデル・辞書比較（H-17・H-147）を踏まえて確定（SudachiDict のコスト符号付き化・Laya 評価・iPhone/M1 実機ベンチは Phase 0 外の将来検討／実機確認時タスク）。Phase 1〜3 および Phase 4 スタイル変換のコア基盤（`StyleAction`、H-150）・モデル選定/実測（デスクトップ標準推奨 `Qwen2.5-1.5B-Instruct` / 軽量推奨 `Qwen2.5-0.5B-Instruct`、H-155、`docs/style-model-eval.md`）・QWERTY 上段上フリック数字誤爆訂正（H-153、`3fbee1f`）を実装済み（進捗・未完了は `docs/progress.md`、承認済みの G 節は `docs/decisions.md` G 節）
- **iOS（`frontend-ios-spike/`）・Android（`frontend-android/`）**: キーボード拡張（かな 12 キー・フリック・変換・候補バー・部分変換・英字）とホストアプリ（辞書・モデルの取り込み、入力テスト、実機計測）が TestFlight で動く。コアとは C ABI（`core/ffi/`）で接続し、型は `cargo xtask gen-types` の Swift 型を共有する。実機の確認結果は `docs/decisions.md` H-6〜H-33。ビルド・署名・アップロードは GitHub Actions `ios-testflight`（手動実行: `gh workflow run ios-testflight.yml --ref main -f llama=true`。表示バージョンは `ios-vX.Y.Z` タグ、ビルド番号は run_number）。Swift はローカルでコンパイルできないため、CI の結果で確認する。Android は 2026-12-14 に最新 `main`（`157f812`）へタグ `android-v0.1.7` を push し GitHub Release 公開済み。加えて `main` へ H-146（英字入力の予測候補・スペル訂正・自動修正、`85cb557`）、H-151（`954626f`、候補の段階的拡充・`suggest_max` 200 件・読み全体 30 件・末尾 5 表記保証・次語候補破棄の `×` ボタン）、H-153（`3fbee1f`・`8112e48`、QWERTY 上段上フリック数字誤爆の誤字訂正）、H-154（`d9f7f19`、iOS Discord 対策の未確定文字列食い違い検出破棄＋`DiagLog` 強化）を実装済み（`ios-test`・`android-check` 通過、`ios-testflight` ビルド 86〈`36482be`, `llama=true`〉アップロード済み。実機確認待ち）
- **macOS（`frontend-macos/`）**: IMKit フロントは 0.1.31（H-143〜H-145: 右⌘単独タップ・アプリ別モード記憶の永続化・変換文節の読み表示・`uninstall.sh` 配布、要実機確認）に加え、設定画面 第 2 波（H-152、`30cf061`: 4 タブ `TabView`・キー割当・ユーザー辞書・学習/抑制語管理、バックアップ RPC ラッパー）を実装済み（`macos-frontend.yml` ビルド・テスト通過、実機確認待ち）
- **Windows（`frontend-windows/` + `frontend-windows-tsf/`）**: TSF 層は Rust（`windows` クレート）。キー・候補ウィンドウ・表示属性・再変換・モード・環境/文脈・非同期反映・通知・アイコンまで実装済みだが、**Windows 実機で動作確認済み（0.1.16、2026-11-21）**: 候補ウィンドウ・変換・設定画面（当時はネイティブ版）・右クリックメニュー・imserver の寿命管理・自動更新（未確認の一覧は `docs/real-hardware-checklist.md` §8 冒頭）。コアの変更はゼロ。0.1.17（2026-11-21）で追加した UILess・文書切替/キャレット移動での確定・ダークモード/ハイコントラスト追従・モード切替のキャレット付近表示・セットアップ .exe は実機確認済み（ユーザー報告。細目は §8.8 で未記録）。未確認は ARM64 版（実機なし。バグ報告待ち）。署名は SignPath Foundation の方針（未申請・後回し、H-110・H-113）。**0.1.24（2026-11-22）で設定画面を WebView2 + Web UI に切替**（ネイティブ版は H-136 で削除し、WebView2 を使えないときは既定のブラウザで開く。H-130・H-131・H-136）、診断 `nagi-settings --diag`（設定画面の「動作確認」ページからも実行）は NG 0・要確認 0・OK 23、WebView2 の設定画面は問題なし（ユーザー報告）。変換 UI のテンプレート 5 種・コアのキー割当（F6〜F10・プリセット・`get_keymap`。H-119・H-120）・候補位置等の 0.1.19〜0.1.28 の変更は主な操作を実機で確認済み（ユーザー報告。細目は未記録。`docs/real-hardware-checklist.md` §8.9）。**0.1.26〜0.1.29（2026-11-22）で設定画面の第 2 波（キー割当の編集 UI・ユーザー辞書・学習と抑制語の管理。H-137・H-138）、余白・サイドバー・アニメーション（H-139・H-140）、「Windows のみ」表記の削除（H-141）を実装**し、診断は NG 0・要確認 0・OK 23（0.1.27・0.1.28）。**0.1.30（2026-11-23、H-148）で設定のバックアップと移行・`retro_review` 表示と置換・拡張入力モードの宣言と同期・`set_session_context` による secure input 学習順位抑止を実装**（0.1.29・0.1.30 の新機能は実機確認待ち）。**0.1.30 は 2026-12-14 に `windows-promote.yml` で公開版（prerelease ではない）に昇格済み**。**未解決**: 言語のオプションの「オプション」「削除」（`ITfFnConfigure`。0.1.28 時点でも出ない。再起動前。H-124・H-126・H-129）。WebView2 の無い環境でブラウザが開くことは未確認。決定は `docs/decisions.md` H-39〜H-142・H-148
- Windows の配布: `cargo xtask bundle-windows`（zip 化のみ。ビルドは CI）、`frontend-windows/dist/{install,uninstall}.ps1`、`Nagi-setup-<ver>.exe`（Inno Setup。H-111）、`.github/workflows/windows-release.yml`（手動実行。公開版〈prerelease ではない〉として配布中。自動更新に対応）。Authenticode 署名なし配布が前提（SmartScreen 方針は H-42、手順書は `docs/windows-install.md`）
- Rust ワークスペースは `core/` 以下（edition 2024、`core/rust-toolchain.toml` で 1.89.0 固定）。コマンドはすべて `core/` で実行する
- 確定済み: システム辞書は Mozc OSS 辞書、既定変換モデルは `zenz-v3.1-small`（Phase 0 完了、`docs/decisions.md` H-149）。iOS の既定モデルも small（2026-10-16 ユーザー決定。未選択時は端末のメモリ予算で自動選択し、ホームの Picker での明示選択を優先。`docs/decisions.md` H-22(c)）

### ビルド・テスト・lint コマンド（`core/` で実行）

| 用途 | コマンド |
| --- | --- |
| ビルド | `cargo build --workspace --all-targets` |
| テスト | `cargo test --workspace` |
| lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| フォーマット検査 | `cargo fmt --all --check` |
| 補助タスク | `cargo xtask <task>`（OS 非依存。bash/ps1 は書かない） |

- CI（`.github/workflows/ci.yml`）は ubuntu / windows / macos で fmt・clippy・build・test を実行する
- 取得データ（モデル・辞書）は `data/`（.gitignore 済み）に置く。取得は `cargo xtask` のタスクで行う: `fetch-dict` → `build-dict`（`data/dict/nagi-dict.bin`）、`fetch-model`（`data/models/`）、`fetch-style-model`（`--preset standard|light`、Qwen2.5-Instruct GGUF）、`gen-types` / `check-types`（Swift 型の生成・差分検査。`typeshare-cli` が必要）
- サーバー: `cargo run -p nagi-server --bin imserver -- --data-dir ../data [--user-dir <dir>] [--config <file>] [--no-llm]`（JSON-RPC は stdin/stdout。辞書が無ければ読みそのまま返す。`--user-dir` は `config.toml`・`learning.tsv`・`user_dict/` の置き場で、未指定なら OS の設定ディレクトリ（`NAGI_CONFIG_DIR` で上書き）。**開発中は実ユーザーの学習データを汚さないよう `--user-dir` を指定する**）
- LLM 推論（zenz）は feature `llama`（infer・server とも既定 OFF）: `LIBCLANG_PATH` と cmake が必要。`cargo test -p nagi-infer -p nagi-server --features llama`（モデル未取得なら skip）。LLM を使うサーバーは `cargo run --release -p nagi-server --features llama --bin imserver -- --data-dir ../data`（`--no-llm` で辞書のみ、`--sync-budget-ms` で推論の待ち時間）
- 精度・レイテンシ計測: `cargo run --release -p nagi-server --features llama --bin nagi-eval -- --data-dir ../data [--no-llm] [--verbose]`（Mozc の `evaluation.tsv`。`cargo xtask fetch-dict` で取得）
- 曖昧入力補正の計測（前後比較は必ず `--no-time-limit` を付ける。時間上限で結果が揺れる）: `cargo run --release -p nagi-server --bin nagi-fuzzy-eval -- --data-dir ../data --seed 1 --no-time-limit [--tsv <path>] [--dump-rows <path>] [--retro] [--rescore]`（`docs/decisions.md` H-88・H-89。`--rescore` は llama feature とモデルが要る）
- ライブ変換の 1 打鍵あたりの計測: `cargo run --release -p nagi-server --features llama --bin nagi-live-bench -- --data-dir ../data [--no-llm] [--profile balanced]`（`docs/decisions.md` H-75）

## 基本方針

- 品質優先: 開発コストがかかっても良いものを作る。暫定実装は置き換え可能な境界（trait・プロトコル）の裏に置く
- 環境適応: 環境プロファイル `quality` / `balanced` / `light` / `minimal` を自動判定・実行時自動切替（設計書 §4.7）
- 気配り: 入力を失わない / キー入力を待たせない / 標準IMEと挙動を揃える / 状態が見える（設計書 §4.14 のチェックリスト）
- オープン: コードは `MIT OR Apache-2.0`。ロジックは自作、辞書・モデル等のデータ資産は既存を利用し同梱せず別途取得（設計書 §2.3）

## 差別化点

1. 範囲操作を第一級市民としたIR設計（プリエディットを最初からセグメント列で持つ）
2. 範囲 × LLMアクション（スタイル変換）のプラグイン化

## アーキテクチャ

```
Frontend (OS組み込み層)  ◀── JSON-RPC 2.0 (改行区切り, stdin/stdout) ──▶  Core Engine (Rust)
 macOS: IMKit + Swift                                                       状態機械 / IR / アライメント / ローマ字変換
 Windows: TSF + Rust(C++薄層)                                               候補生成 / llama.cpp(GGUF) / 辞書+Viterbi / 学習
                                                                            Rewriter / キーバインド解決 / 環境プロファイル / スタイル変換
```

### 分離の原則

- コアに置くもの: 状態機械、キーバインド解決、変換・学習・辞書・環境適応のすべてのロジック
- フロントに置くもの: OSイベントの正規化、描画、プロセスライフサイクル管理、アップデート**のみ**。ロジックをフロントに持ち込まない
- エンジンはフロントの子プロセス。クラッシュ時は指数バックオフで自動再起動、スリープ復帰時にも再起動。再起動後はフロントが保持した preedit を `restore_session` で復元する
- 状態機械はOSに一切依存しない純粋なRustコードとし、ヘッドレステスト対象とする

### プロトコル

- 正のスキーマは Rust 側（`core/protocol/`）。Swift の型は `typeshare` で生成してコミットし、CI で差分検査
- `process_key` は同期要求で、応答に描画差分 `{consumed, commit?, preedit?, candidates?, mode?, revision}` をまとめて返す。非同期通知はライブ変換・スタイル変換結果・Space 変換の遅延した LLM 結果の差し替え等のみ（`revision` で古いものを破棄）
- 文字位置は UTF-16 コード単位。キーは `{keysym(XKB), keycode, text, modifiers, kind}`
- メソッド一覧は設計書 §3.2

### リポジトリ構成（案・未作成）

Phase 1 は `engine` / `romaji` / `dict` / `infer` / `protocol` / `server` から始め、`learn` / `rewriter` / `keymap` / `style` は各Phaseで分離する。
補助タスクは `cargo xtask`（OS非依存。bash/ps1 を書かない）。macOS / Windows のどちらでもコアを開発・テストできること。

```
nagi/
├── core/            # Rust workspace（engine, romaji, dict, infer, protocol, server, xtask, ...）
│   ├── settings-ui/  # nagi-settings.exe（WebView2 + Web UI の設定画面。使えなければ既定のブラウザ。`--web` はブラウザ版。H-130・H-136）
│   └── parent-watch/ # nagi-parent-watch（imserver の親プロセス監視）
├── frontend-macos/  # Swift + IMKit
├── frontend-windows/# Windows フロントの OS 非依存ロジック（nagi-windows）+ dist/（install.ps1 等）
├── frontend-windows-tsf/ # TSF/COM 層（nagi-windows-tsf, cdylib）
├── config/          # default.toml / romaji tables / keymap presets / style presets
├── bench/           # 精度・レイテンシベンチ
└── docs/
```

## 設計上の不変条件

- プリエディットは `Preedit { segments, cursor, focus, selection, revision }` / `Segment { reading, surface, kind, candidates, chunk_id }` のセグメント構造。**Phase 1の時点で導入する**（後付けにしない）
- `reading`（ひらがな）が常に真実で、`surface` はその射影。1 Segment = 1 文節相当。reading と surface の対応はコア側のアライメントで求める（設計書 §4.2）
- `SegmentKind`: `Japanese` / `Literal`（英数・記号・数字。surface は変えないが推論の文脈には含める）/ `Fixed`（部分確定済み）/ `Styled`（スタイル変換結果。reading を持たず Undo 用に元を保持）
- 状態: `Direct` / `Composing`（ライブ変換はここ）/ `Converting`（注目文節あり）/ `RangeSelecting`（2文節以上の選択）/ `StyleAction`（LLM実行中・キャンセル可能）
- 状態遷移はすべて `Action` enum で駆動し、キーとの対応はキーマップ（TOML）が解決する
- 変換操作: `←/→` 注目文節移動、`Shift+←/→` 文節区切り伸縮、`Ctrl+Shift+←/→` 複数文節選択（キーマップで変更可）

## 変換パイプライン

`key → romaji変換 → Preedit更新 → 候補生成 → アライメント → ランキング → 差分通知`

候補の供給元（既定順、`[ranking]` で上書き可）: 学習キャッシュ → ユーザー辞書/スニペット → LLM推論 → システム辞書(Viterbi) → ひらがな/カタカナ → Rewriter。
出所アノテーションはプロトコル上 enum、アイコンはフロントで割り当てる。

- N-best: 文全体は LLM ビームサーチ（既定幅3）、文節は辞書列挙 + LLM再採点
- ライブ変換: `composing_chunk_len`（既定30）でチャンク分割し編集チャンクのみ再変換。強制分割は記号連続と Fixed 境界のみ（数字の直後では分割しない）
- 辞書 + Viterbi のみで動く `minimal` 経路を Phase 1 から持つ（モデル無し・障害時の最後の砦）
- 投機的デコーディング（Zenzai方式）は Phase 6

## 設定・データ

- 設定: `config.toml`（全項目は `config/default.toml` に日本語コメント付き）。未指定項目はプロファイルが決め、明示指定が常に優先。ホットリロード失敗時は旧設定維持＋行番号付き通知
- 設定パス: XDG / `~/Library/Application Support/com.shiki.nagi/` / `%APPDATA%\Nagi\`
- ユーザー辞書: Mozc TSV互換（インポート/エクスポートは Mozc TSV を正とする）
- 学習ファイル: TSV（スキーマバージョン付き）。IME切替・フォーカス喪失時 + 5分毎に原子的 flush
- ローマ字テーブル: Mozc 互換 TSV。v1 は標準のみ
- モデル・辞書はリポジトリに入れない（取得スクリプト + SHA-256 検証）

## プライバシー・セキュリティ・配布

- 全処理ローカル完結。ネットワークはモデル/辞書のダウンロードとアップデート確認（無効化可）のみ
- secure input / シークレットモード / パスワードマネージャ系アプリでは学習・Surrounding Text取得・ログを停止する
- ログに入力内容を残さない（デバッグビルドのみopt-inで許可）。**例外**: iOS の TestFlight 配布期間中に限り、診断ログは既定 ON で入力内容を含める（パスワード欄は伏せる）。App Store 配布版は既定 OFF・内容を含めない（`docs/decisions.md` H-22）
- 学習データはワンコマンドで全削除可能にする
- クリップボード履歴（iOS）は既定オフ・内容はログに出さない・端末内の App Group のみ・ワンタップで全削除可（`docs/decisions.md` H-69）
- Apple Developer Program は加入済み（H-15。SideStore は使わない）。macOS 配布は Developer ID 署名 + 公証（`macos-release.yml`。Secrets 登録済みで 0.1.10 まで公開済み。`docs/decisions.md` H-37(5)） + インストールスクリプト（`shiki-01.com`）+ ed25519 署名検証付きアップデート
- モバイル: **iOS は TestFlight / App Store（Apple Developer Program 加入済み。H-15）**、Android は APK 直接配布（`android-v0.1.7` 公開済み）。どちらも本体アプリでデータ資産を再インストールなしで更新する方針（`docs/mobile-design.md` §6）

## テスト戦略

- 状態機械ゴールデンテスト: キー列 → (preedit, commit) の期待値をYAMLで定義（遷移表と1対1）
- 標準IME（macOS標準 / MS-IME / Mozc）との挙動照合、アライメントテスト
- JSON-RPC統合テスト（再起動・`restore_session` 含む）
- 変換精度ベンチ・レイテンシベンチ（プロファイル別）
- フロントは手動E2Eチェックリスト（ブラウザ/ターミナル/エディタ/Office系/チャット系）

## パフォーマンス目標（基準機 M1/8GB・balanced）

| 指標 | 目標 |
| --- | --- |
| キー入力→ひらがな反映 | p95 < 16ms |
| キー入力→ライブ変換反映 | p95 < 50ms |
| Space変換→候補表示 | p95 < 150ms |
| スタイル変換（1文） | < 1.5s |
| アイドルメモリ（light） | < 500MB 目安 |
| コールドスタート | < 2s（minimal は < 300ms） |

## ロードマップ

各フェーズ完了時点で日常利用できることを DoD（完了条件）に含める。

| Phase | 内容 |
| --- | --- |
| 0 | 技術検証（推論、モデル/辞書比較、アライメント検証、Laya評価、IMKitスケルトン） |
| 1 | MVP（macOS・文全体変換 + 文節変換。状態機械 + IR + 辞書Viterbi + LLM + JSON-RPC + プロファイル自動判定） |
| 2 | ライブ変換 + 学習 + ユーザー辞書/スニペット + プロファイル実行時切替 |
| 3 | 範囲操作 + 確定済みテキストの再変換 + カスタムキーバインド |
| 4 | スタイル変換 + Rewriter拡張 + プロファイル注入 + 設定GUI |
| 5 | Windows対応（TSF）。コア側の変更が原則ゼロであること |
| 6 | パフォーマンス最適化（投機的デコーディング等） |

## 非目標

かな入力レイアウト / 手書き・音声入力 / クラウド変換 / 候補ウィンドウのマウス操作（v1）。

iOS・Android は実装中（iOS は TestFlight で実機検証、`docs/mobile-roadmap.md`；Android は APK 配布、`android-v0.1.7` 公開済み）。どちらもモバイル対応の前提で設計する（`docs/mobile-design.md`）。コアの実装・レビューでは同文書 §3 の制約（コアをライブラリとして完結させる・パスとプラットフォーム情報は注入・stdio/`std::process` に依存しない・モバイルでビルドできる依存に留める）を守る。

## 参考実装

karukan（コア分離・プロトコル・チャンク・adaptive）、azooKey / Zenzai（投機的デコーディング・スタイル変換）、rakukan（Windows TSF・別プロセス化）、riq0h fork（部分変換）、Mozc（辞書・Rewriter・文節操作）、Laya（reranker / 英日判定の評価対象）。

## Git 運用

- 指定がない限り `main` ブランチで直接作業・コミット・プッシュする（作業ブランチは切らない）
- ブランチや PR を使うのは、ユーザーから指定があった場合のみ

## サブエージェント委任方針

機械的・定型的な作業（ファイル探索、チェック実行、テスト雛形作成、ドキュメントの下読みなど）は
Task toolでサブエージェントに委任し、可能な限り自身のコンテキストを消費しないこと。
設計判断・アーキテクチャ選定・デバッグ方針の決定など、判断力が必要な作業は自身で直接処理すること。

委任するか迷った時点で、原則は委任する。委任しない場合はそれが例外であり、理由を一言添える。

利用可能なサブエージェント（`~/.claude/agents/`）:

| 名前 | 用途 |
|---|---|
| bug-hunter | エラー・テスト失敗・想定外挙動の原因調査（再現・切り分け・証拠集め）。修正はしない |
| check-runner | lint・型チェック・ビルドの実行と、失敗箇所のみの圧縮報告。修正・原因推測はしない |
| codebase-explorer | 「どこに何があるか」の読み取り専用探索。パスと行番号で返す。設計判断・レビューには使わない |
| docs-reader | `docs/` の下読みと必要な節の要約。根拠を文書名＋節番号で返す |
| implementer | 方針確定後の実装（新規ファイル・機能追加・リファクタリング） |
| test-scaffolder | 既存のテストの書き方に合わせたテストケース雛形の作成。プロダクションコードは触らない |
