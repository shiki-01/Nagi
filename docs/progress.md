# Nagi 進捗記録

最終更新: 2026-12-26（**H-168〜H-172 実装・クロスモデルレビュー完了**: Android H-146 修正＆`nagi-glide.bin` ローカル生成導線、Windows `TextService` への `ITfFunctionProvider` 直接実装・WoW64 上書き防止・診断 6 カテゴリ/MTA 同期、学習済み語の一覧・個別削除 RPC＆2 プロセス `learning.tsv` 同期＆全 4 設定 UI 対応、`TouchAction` 拡張＆iOS スタイル実行 UI/範囲操作 UI/選択範囲単語登録/6 入力モード＆Android 選択変換、グライド G5 3 要素実装＆曖昧入力 F1 実測ベースライン記録、ドキュメント 9 件同期＆ローカルマージ済みブランチ整理）／ 2026-12-15（**H-163〜H-167 実装完了**: Linux Fcitx5 アドオン＆共通 Rust クライアント＆CI、辞書 v4 符号付き `i16` コスト＆SudachiDict 負コスト対応＆`NAGIGLID` v3、Phase 7 `CandidateReranker`/Laya ベンチ・`dict-expand`・`export-finetune-data`、Windows 32bit `i686`/WoW64/ARM64X 配布準備、全プラットフォーム〈iOS/Android/macOS/Windows/Web `/support#models`〉への 4 モデル DL ボタン＆配布リンク追加）／ 2026-12-15（**H-157〜H-162 実装完了**: コア Phase 6 推論中断/KV 接頭辞再利用/投機的デコード・英語自動判定 段階 2/3＋学習補正＋アプリ別上書き・次語予測 LLM 版・`imserver --install-style-model`・`style_pending`/`style_done` 全 4 フロント配線、macOS バックアップ UI/拡張入力モード/`retro_review`/更新導線/ルビ風表示、Windows 曖昧入力専用 UI/辞書＆モデル DL/選択範囲単語登録/再変換学習/32bit `key_id`、Android `set_layout_geometry`/グライド入力 G3/`data_assets` 自動生成、iOS 速打ち音＆触覚改善/`retro_review`/`exp.reconvert`/詳細設定 4 項目/括弧自動閉じ/アーカイブ検査、`/privacy` 確定デプロイ〈`aa8ee79`〉、TestFlight ビルド 87 実機確認完了、更新サーバー稼働確認）／ 2026-12-15（QWERTY 上段上フリック数字誤爆の誤字訂正〈H-153、`3fbee1f`・`8112e48`〉、iOS Discord 対策の未確定文字列食い違い破棄＋診断ログ強化〈H-154、`d9f7f19`〉、Phase 4 スタイル変換用 GGUF モデル選定・実測〈H-155、`a59cab3`、`docs/style-model-eval.md`〉、モバイル候補の段階的拡充・末尾 5 表記保証・次語候補の × 破棄ボタン〈H-151、`954626f`〉、macOS 設定画面 第 2 波〈キー割当・ユーザー辞書・学習/抑制語管理、H-152、`30cf061`〉を反映、Windows 0.1.30 公開版昇格・Android `android-v0.1.7` 公開を反映）／ 2026-12-14（コア未完了 5 項目〈Mozc `segmenter.def` 取り込み・D-5 排他ロック完全化・`ToggleSecret`・`nagi-eval --beam`・Phase 4 `StyleAction` 基盤、H-150〉を実装、Phase 0 完了〈Mozc OSS 辞書 + zenz-v3.1-small 確定、H-149〉、G-11〜G-51 ユーザー承認済み、H-146 英字入力支援を `main` に取り込み〈`85cb557`〉、Windows 0.1.30〈H-148: 設定バックアップ/移行・`retro_review` 表示・拡張入力モード・secure input 学習順位〉・macOS 0.1.31〈H-143〜H-145〉・`THIRD_PARTY_LICENSES_WINDOWS.md` 再生成〈`4f54e41`〉を反映）／ 2026-11-22（Windows: 0.1.25〜0.1.29 の反映。第 2 波〈キー割当の編集 UI・ユーザー辞書・学習と抑制語。H-137・H-138〉、余白とサイドバー〈H-139〉、アニメーション〈H-140〉、「Windows のみ」の削除〈H-141〉、診断の想定内ホスト〈H-142〉）／ 2026-11-22（Windows: 0.1.19〜0.1.24 の反映。設定画面を WebView2 + Web UI に切替〈H-130・H-131〉、ネイティブ設定画面 v2〈H-118・H-121。H-136 で削除〉、変換 UI のテンプレート〈H-119〉、コアのキー割当〈H-120〉、候補位置〈H-123〉、起動不可ホスト〈H-125〉、カテゴリ登録・診断〈H-126〜H-129〉）／ 2026-10-23（iOS: 実機確認の結果を反映。決定・記録は H-44。残りの実機確認の手順は `docs/ios-device-checklist.md` §5）／ 2026-10-22（Windows: GetReconversion・言語バーのボタン・Windows 用ライセンス一覧・ブローカーの設計メモ、決定は H-43。その前に Windows 配布: `bundle-windows`・`install.ps1`/`uninstall.ps1`・`windows-release.yml`・更新検査の整合・SmartScreen 方針、決定は H-42。その前に Windows フロント: Win32/TSF 層の実装、決定は H-41）／ 2026-10-22（Windows フロント: 候補ウィンドウ・環境/文脈・表示属性・文言のロジックを追加、決定は H-40。その前に OS 非依存部 `nagi-windows` に SessionStore・VK_IME_ON/OFF を追加、TSF 層 `nagi-windows-tsf` の骨組み。決定は H-39）／ 2026-10-16（iOS: 確定方式・注目文節・取り消し・トグル・触覚音・入力欄の種類・キーボード切替の原因、既定モデル small。決定は H-22(c)・H-27〜H-33）／ 2026-10-15（iOS: 設定・レイアウト・ユーザー辞書・次語予測・絵文字候補・堅牢性・レビュー修正。決定は H-16〜H-21）／ 2026-10-14（iOS の実機検証・タッチ入力・製品版キーボードを追記。決定は decisions.md の H-6〜H-17）／ 2026-09-30（G-35〜G-49 の反映: SudachiDict 対応・モデル比較・bundle id 変更・モデル非同期読み込み・設定 RPC/GUI・ライブ変換とローマ字入力の挙動修正。それ以前は 2026-09-27 時点: ライブ変換・範囲操作・reconvert・確定取消・辞書ベースのビームサーチ・ed25519署名検証（origin）と、実LLMビームサーチ・KVキャッシュ再利用（別セッション、G-32〜G-34）を統合後）。決定の詳細・根拠は `docs/decisions.md`（特に G 節）を参照。

## 完了した項目（Phase 1 のコア部分）

すべてコミット済み（`main`）。最終状態で `cargo fmt --all --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` が通る（ローカル Windows 11 で確認。GitHub Actions の結果は下記「CI」参照）。

| # | 項目 | 内容 |
| --- | --- | --- |
| 1 | ワークスペースの土台 | `core/` に engine / romaji / dict / infer / protocol / server / xtask。edition 2024、Rust 1.89.0 固定、rustfmt / clippy 設定、`.gitignore`、`LICENSE-MIT` / `LICENSE-APACHE`、CI（ubuntu / windows / macos + typeshare 差分検査）。ビルド・テスト・lint コマンドは `CLAUDE.md` に追記済み |
| 2 | romaji | Mozc 互換 TSV の標準テーブル（`config/romaji/standard.tsv`、自作）、最長一致 + 保留の変換器、`nn` は保留なしで「ん」（G-48。旧 soft pending は廃止）、Backspace は直前キー入力の取り消し（G-49）、促音、Shift+英字（`literal_continue` / `single_upper`）、数字・記号の Literal 扱い、入力バッファ `Composer`（カーソル移動・削除・`load_pieces`）。66 テスト |
| 3 | protocol | 設計書 §3.2 の全メソッド・型、JSON-RPC エンベロープ、エラーコード、UTF-16 ユーティリティ、XKB keysym 定数。`#[typeshare]` 付与、`cargo xtask gen-types` / `check-types`、Swift 型を `frontend-macos/Sources/Generated/Protocol.swift` に生成・コミット済み（差分なしを確認）。24 テスト + doctest |
| 4 | engine | IR（Preedit / Segment / SegmentKind / CandidateSet）、`Action` enum、キーマップ（内蔵既定）、Direct / Composing / Converting の状態機械（文節移動・伸縮・候補・カタカナ/ひらがな・確定取消・モード切替・focus_out・reset・restore_session）、差分応答と revision、Surrounding Text の左文脈。ゴールデンテスト基盤（YAML）と 159 ケース、API テスト 7、単体 39 |
| 5 | server | `imserver`: 改行区切り JSON-RPC ループ。`initialize` / `process_key` / `focus_in` / `focus_out` / `reset` / `restore_session` / `set_context` / `reload_config`（no-op）/ `ping` / `shutdown`。実プロセスを起動する統合テスト（クラッシュ → `restore_session`、EOF、辞書 E2E を含む）17 件 |
| 6 | dict | `cargo xtask fetch-dict`（Mozc OSS 辞書、コミット固定 + SHA-256 検証）、`build-dict`（53MB、2 秒）、`fst` による trie、連接コスト、Viterbi、Mozc `segmenter.def` の行/列圧縮境界表（約 10.8KB、セクション 11、version 3。version 2 辞書や表無し辞書は POS ベースの文節区切りへフォールバック、H-150）、文節候補。実データで「今日は\|いい天気です」等を確認。単体 13 + 実データ 4 テスト。`minimal` 経路として server に接続済み（`--data-dir`） |
| 7 | infer | `ConversionModel` / `PromptAdapter` trait、zenz-v3.1 アダプタ、`MockModel`、`llama-cpp-2 =0.1.157`（feature `llama`）による実推論、`cargo xtask fetch-model`（SHA-256 検証）。zenz-v3.1-small で 7 文すべて正しく変換（28〜47ms/文）。自前の GGUF 語彙リーダーとトークナイザを実装（G-3）。既定 feature では llama.cpp をビルドしない |
| 8 | LLM の変換パイプラインへの接続 | `HybridBackend`（server）: LLM で文全体を変換 → 辞書の格子で強制アライメントして文節に分ける（`Dictionary::align`）、文節候補は LLM の最良変換 + 辞書候補の LLM 再採点（`ConversionModel::score`）、`sync_budget` 超過時は辞書の結果 + 結果キャッシュ、縮退（LLM → 辞書 → 読み）、`--no-llm` / `--sync-budget-ms`。`nagi-eval`（Mozc `evaluation.tsv` での精度・レイテンシ計測、`--beam` / `--beam-width` によるビームサーチ評価・N-best 上限正解率出力を H-150 で追加）。評価データ 609 件で辞書のみ 66.0% → 辞書 + LLM 76.4%、`convert_sentence` p50 32ms / p95 56ms。詳細は G-11。LLM を使うには server を `--features llama` でビルドする |
| 9 | 設定・環境プロファイル・学習・ユーザー辞書 | `nagi-config`（行番号付きエラー・`default.toml`・再読み込み）、`nagi-profile`（初回判定・キャリブレーション・自動切替）、`nagi-learn`（学習の記録・削除・原子的保存）、ユーザー辞書（Mozc TSV・スニペット・オーバーレイ）、`userdict_tools.rs` / `suppress.rs` / `backup_tools.rs` / `english_words.rs` の `FlushLock`（ロックファイル非削除、H-150）、`Pipeline` の優先順統合、`set_environment` / `get_status` / `clear_learning`、`Ctrl+Delete`。詳細は G-12 |
| 10 | 予算超過した LLM 結果の非同期差し替え | Space 変換で LLM が `sync_budget` を超えたとき、辞書の結果で応答したあと、完了時に `update_preedit` / `update_candidates` で表示を差し替える（未操作のときだけ）。`Engine::apply_completions`、`Pipeline` の `Completion` 通知、`Server::run_threaded`（入力読み取りスレッド + waker）。詳細は G-11 |
| 11 | LLM コンテキストの再利用（KV キャッシュ） | `llama::LlamaModel` が `convert` / `score` のたびにコンテキストを作り直すのをやめ、1 つを使い回して `clear_kv_cache` で空にする。自己参照構造（`model` を `Box` で固定・`ctx` を `'static` と偽って保持）のため `core/infer` の `unsafe_code` を局所解禁（G-2 が想定していた緩和）。`convert` / `score` を交互に呼んでも結果が混ざらないことをテストで確認。詳細は G-32 |
| 12 | LLM のビームサーチ（infer 単体、Stage 1） | `ConvertRequest::beam_width` を新設し、`llama::LlamaModel::convert` に設計書 B-4 どおりの真のビームサーチ（各ステップで上位 `width` 本に絞りながら進める）を実装。KV キャッシュの分岐・合流は `kv_cache_seq_cp`（要 `kv_unified = true`）。`beam_width <= 1` は既存の貪欲デコードのまま（挙動・レイテンシとも無変更）。実モデルで曖昧性の低い文でも表記ゆれ・別の妥当な変換が上位に出ることを確認。詳細は G-33 |
| 13 | LLM のビームサーチ（server/engine 統合、Stage 2） | `Effective::beam_width`（プロファイル既定 + `conversion.beam_width` 上書き）、`Pipeline::sentence_candidates`（仮説を強制アライメント + 学習/ユーザー辞書の優先を適用、重複除去、縮退条件）、engine の候補ウィンドウ sentence モード（`Conv::whole`/`sentence`、`conversion.initial_view`、`←/→` 等での恒久的な離脱）。プロトコル・Swift 型の変更は無し。詳細は G-34（辞書ベースの N-best との統合方法は G-30 の追記を参照） |

## iOS 関連の実装（2026-10-14 追記、2026-10-16 更新。詳細は `docs/decisions.md` H-6〜H-33）

| 項目 | 内容 |
| --- | --- |
| 辞書の mmap 化 | `Dictionary::load` を mmap（非 Windows）。形式は version 2 のまま（H-7）。拡張で +61MB → +0.2MB |
| メモリ上限による LLM 抑止 | `--memory-budget-mb` / `nagi_server_new_with_budget`。150MB 未満は辞書のみ（H-8） |
| 非同期通知の C ABI 配信 | `Server::poll_notifications` / `set_wake_callback`、`nagi_set_waker` / `nagi_poll_notifications`（H-10） |
| タッチ入力 | `insert_reading`（12 キー・フリック・濁点循環）/ `perform_action`（H-11） |
| 入力中の候補と部分変換 | 入力中に候補を常に出し、候補の選択で先頭部分だけ確定（`CandidateView.covers`、H-14） |
| 入力中の候補の拡充（iOS / Android） | 読み全体 → 接頭辞（1 文字ずつ短く）→ 1 文字の漢字の順に最大 `convert.suggest_max` 件。`capabilities.partial_suggestions` を宣言したフロントのみ（H-58）。**H-151（`954626f`）で読み全体上限 12→30 件・既定 `convert.suggest_max` 120→200 件・接頭辞長別上限（30/10/8/6）へ拡大＋各接頭辞での前方一致予測混合、末尾 5 表記（ひらがな・全角カタカナ・半角カタカナ・全角英数・半角英数）保証、次語候補破棄の `×` ボタン（`TouchAction::Cancel`）を追加（Swift/Kotlin は CI・実機確認待ち）** |
| iOS の製品版キーボード | 拡張の UI（`NagiKeyboardView`）、状態（`KeyboardModel`）、型付きセッション（`NagiSession`）、ホストアプリの入力テスト（H-12・H-13） |
| iOS のビルド・配布 | GitHub Actions `ios-testflight`（署名・アップロード・証明書の掃除）。TestFlight へ配布（H-15） |
| 実機の実測 | 拡張の上限 約 177MB、xsmall・small とも動作、応答時間は同期待ち 30ms + 非同期差し替え（H-6・H-9・H-10） |
| 既定モデル | small。未選択時は端末の予算で自動選択（余裕があれば small）、Picker での明示選択を優先（H-22(c)。2026-10-16 ユーザー決定） |
| 確定方式 | `insertText` のみで変換中の範囲を置き換える `insert` を既定に（`keyboard.commit_method`）。手前の本文が消える不具合と部分変換の重複（U-1）は解消（H-28・H-31） |
| 注目文節 | 候補を選ぶと次の文節へ進む（最後の文節で全体を確定）。候補バーの読み表示で注目文節を強調（H-29） |
| 取り消し | フリックは大きく外すと取り消し（表示は出さず選択を消すだけ）、長押しは下 0.3 倍・左右の外で取り消し（H-30・H-31） |
| トグル | 英字 12 キー（`kana` 指定の無い flick キー）もトグル入力で置き換わる（H-31） |
| 触覚・音 | クリック音は `off` / `compat`（既定 `compat`、`AudioServicesPlaySystemSound(1104)`）。互換モードは専用キューで鳴らし速打ちで遅れない（H-30・H-31） |
| 入力欄の種類 | `keyboardType` でレイアウトを自動選択、`returnKeyType` で改行キーの表示を変える。`keyboard.layout_by_field`（既定 true）で切替（H-32） |
| キーボードの切替 | 他社キーボードと併用時に iOS が別のキーボードを選ぶのが原因で、Nagi 側では直せない（H-33。H-27 の LLM 二重化の仮説は撤回） |
| キーボード起動の緩和 | 高さ制約の前倒し・コア生成のバックグラウンド化（プレースホルダ先出し）・診断ログ強化。原因は未確定、実機未確認（H-79） |


## 未完了の項目と次の一手

優先順:

1. **LLM 接続の残り**: ~~非同期通知（`update_preedit`）でのライブ変換結果差し替え~~ → 実装済み（G-25・G-26）。~~ビームサーチによる文全体の N-best~~ → 辞書ベースのk-best Viterbi（G-30）に加え、実LLMでの本物のビームサーチも infer/server/engine とも実装済み（G-33・G-34。別セッションでの実装）。~~KV キャッシュの再利用~~ → 当初見送り（G-21）だったが後日実装（G-32）。~~`update_candidates` の非同期送出~~ → 配信手段を C ABI にも追加（H-10: `nagi_set_waker` / `nagi_poll_notifications`）。スタイル変換等からの新規送出は未着手（ただし `StyleAction` 自体は `update_preedit` / `notify(style_error)` 経路で実装済み、H-150）。~~ライブ変換のチャンク処理~~ → 実装済み（G-27。`composing_chunk_len` による固定長分割。「編集されたチャンクのみ再変換」というキャッシュ最適化は未着手）。~~数詞の表記ゆれ~~ → Rewriter で実装済み（G-16・G-20）。~~`nagi-eval` でのビームサーチ込み精度計測~~ → `--beam` / `--beam-width` を実装済み（H-150）。残るのはキーマップでの sentence モード専用割当（優先度低）
2. ~~**予測変換**（Phase 2）~~ → 実装済み（G-23）
3. ~~**環境プロファイルの残り**: モデルの解放（minimal・メモリ逼迫時）、`light` でのスレッド数削減、GPU 検出、キャリブレーション結果の永続化~~ → 実装済み（G-13）。残るは `quality` で使う大きいモデル・reranker（Laya 評価。Phase 0 外の将来検討、H-149）
4. ~~**キーマップ TOML**: `[keymap]` は `preset` だけ~~ → 実装済み（G-14。`composing`/`converting` の個別キー上書きに対応。`Insert`/`InsertText`/`SetMode` への上書きと `Direct` 文脈は対象外）。~~`update.auto_check` の実装~~ → 実装済み（G-19。`https://nagi.shiki-01.com/updates/{windows,macos,android}/latest.json` も Cloudflare Pages 上で稼働中・HTTP 200）。**設定 GUI**: Windows 向け Web UI（H-130〜H-159: 一般・キー割当・ユーザー辞書・学習/抑制語・曖昧入力・データ/モデル DL・バックアップ）および macOS 向け SwiftUI 設定画面（H-152・H-158: 5 タブ一般/キー割当/ユーザー辞書/学習と抑制語/バックアップ・更新手動確認）とも実装済み（CI・実機確認待ち）
5. **Phase 0 の比較（完了・H-149）**: 変換モデル（zenz 系の他サイズ・量子化）とシステム辞書（SudachiDict 等）の比較を `nagi-eval` で実施。**一次結果（H-17、2026-10-14）**: zenz-v3.1 small と xsmall を固定プロファイルで比較し、small が xsmall より +4〜7pt（75.0% vs 68.1%、balanced）。G-36 の「xsmall が有力」は auto 降格の影響で、撤回。**追加実測（H-147、2026-12-04）**: left_context ありの評価は Mozc の `evaluation.tsv` に文脈列が無く実施不能と判明（撤回・対象外）。SudachiDict 比較は辞書統合コード（`add_sudachi_csv`）を改善（NormalizedForm優先・コストオフセット、21.7%→25.6%）したが、辞書コストが u16（非負）表現のため文節数に依存したバイアスが残り、公平な比較には辞書コストの符号付き化という大改修が必要と判明（撤回・対象外）。他の量子化・サイズは公式配布が Q5_K_M のみで撤回（対象外）。ばらつき（`--repeat N` を `nagi-eval` に実装）と `sync_budget_ms` 同期打ち切り率（`sync_timeout_stats`）は実測済み: 低負荷時は H-17 とほぼ一致する値（small 76.2%・打ち切り4.6%、xsmall 68.3%・打ち切り1.4%）だが、**他プロセスと同時実行すると打ち切り率が100%に達し精度が67%程度まで低下する**ことを確認。**2026-12-14 ユーザー決定（H-149）により、システム辞書は Mozc OSS 辞書、既定変換モデルは `zenz-v3.1-small` で確定し、Phase 0 は完了**（SudachiDict のコスト符号付き化・Laya 評価・iPhone/M1 実機ベンチは Phase 0 外の将来検討／実機確認時タスク）
6. ~~辞書形式を mmap 可能な形式へ変更~~ → 実装済み（H-7）。形式（version 2）は変えず、セクションを要素ごとのリトルエンディアン読み出し（アラインメント不要）にして `Dictionary::load` を mmap 化（非 Windows）。実機（iPhone 16e 拡張）で辞書の footprint は +61MB → +0.2MB、xsmall 併用のピークは 124MB → 71MB（H-7）
7. ~~`insert_reading` / `perform_action` のプロトコル設計を core/protocol に追加~~ → 実装済み（H-11。12 キーのトグル・フリック・濁点循環をコアで解決、Swift 型生成済み）。残るのはレイアウトの設定化・`initialize` の capability 拡張
8. ~~**iOS 拡張のメモリ上限実測と LLM 可否判定**（M0 最優先）~~ → 完了（H-6・H-9・H-10）。拡張の上限は約 177MB。mmap 辞書（H-7）で xsmall・small とも拡張内で動作し、iOS の品質基準は `minimal` ではなく LLM あり（`auto` は `light` から開始）。メモリ上限による LLM 読み込みの抑止（`--memory-budget-mb`、150MB 未満は辞書のみ）は実装済み（H-8）。他機種での実測は未確認
9. ~~**SideStore 検証**~~ → 不要（iOS の配布を TestFlight / App Store に変更。H-15）
10. **UniFFI 試作**（ネスト構造のコスト・callback・JSON か型かの計測）: FFI 方式を UniFFI で確定（H-4 参照）。実装時に以下を計測して詳細を決める: Preedit 等のネスト構造を毎キー渡すコスト、非同期通知（revision 付き差し替え）の callback 表現、描画差分を JSON 文字列か UniFFI 型で渡すか（p95 < 16ms 目標への影響）。**iOS は C ABI（`core/ffi/`）で実装済み**で、UniFFI は Android（M1）着手時に再検討（H-10）
11. macOS フロントエンド（IMKit。`frontend-macos/`、CI `macos-frontend.yml`）: **実装あり・実機未確認**。2026-10-22 に以下を追加（H-37。Swift は CI でビルド・テスト済み）: 入力モードの同期（英数モード `<bundle-id>.Roman` の登録、コアの mode → メニューバー、メニュー・英数/かなキー → `perform_action(SetMode)`）、`set_environment`（電源・低電力・熱・メモリ逼迫）、`set_context` の直前テキスト（入力開始時。secure input 中は読まない）、状態の通知表示（右上の小パネル）、入力メニューの状態表示・設定の再読み込み・学習データの削除、確定済みテキストの再変換（かなキー / 変換キー）。`set_context.app_id` と確定取消（`delete_before`）は実装済み。誤学習の削除は既存の Ctrl+Delete（コアのキーマップ）で動く。2026-12-15 に設定画面 第 2 波（**H-152、`30cf061`**、4 タブ `TabView`・キー割当・ユーザー辞書・学習/抑制語管理、CI ビルド・実機確認待ち）を追加。配布（H-37 追記）: Developer ID 署名・公証つきのリリース（`macos-release.yml`）、`latest.json`（ed25519 署名。`cargo xtask sign-update`）、インストールスクリプト（`web/static/install.sh` → `https://nagi.shiki-01.com/install.sh`）、入力メニューの「アップデートを確認…」（取得・検証・差し替え・再起動）を実装済み。**リリースには Secrets の登録と本物の鍵への差し替えが必要**（下の「macOS のリリース手順」）。辞書・モデルの取得（H-38）: `imserver --install-data` を同梱し、インストールスクリプトが自動で実行する。アプリでは辞書が無いときの最初の入力でダイアログを出し、入力メニューの「辞書とモデルをダウンロード…」からも実行できる。**未着手**: ふりがなのルビ表示。`NOTICE`（IPAdic のライセンス全文、zenz の CC-BY-SA-4.0）は作成済み
7. Phase 3 以降: ~~範囲操作（`RangeSelecting` / `Ctrl+Shift+←/→`）~~ → 選択・再変換・ToHankaku まで実装済み（G-17・G-22）。~~確定取消~~ → エンジン側は実装済み（G-28。`ProcessKeyResult.delete_before` を追加。ホストアプリのテキストを実際に削除するフロント側の対応は別途必要）。**スタイル変換（Phase 4）** → コア基盤（`[style]` / `[[style.actions]]`・`Action::StyleAction(id)`・`StateKind::StyleAction`・`SegmentKind::Styled`＋Undo・`StyleBackend` / `ConfiguredStyleBackend`・非同期実行・`core/infer/src/style.rs` の `render_prompt`＋`LlamaStyleBackend`、H-150）および GGUF モデル選定・CPU 実測比較（デスクトップ標準推奨 `Qwen2.5-1.5B-Instruct` / 軽量推奨 `Qwen2.5-0.5B-Instruct`、Apache-2.0、`core/infer/examples/style_bench.rs`、H-155、`a59cab3`、`docs/style-model-eval.md`）まで完了（実モデル配布導線とフロント側進行中インジケータは未了）。~~Rewriter~~ → 全角/半角英数記号・半角カナ・漢数字・日付・簡易計算まで実装済み（G-15・G-16・G-20）
8. `select_candidate`（JSON-RPC）実装済み（G-18）。~~`reconvert`~~ → 実装済み（G-29。辞書の逆引きによる専用Viterbi。ユーザー辞書は対象外。実データでのメモリ増加量は実機（Windows）で実測済み: 約270MB。`minimal`/`light` では使用後に自動解放するよう対応済み）
9. ~~KV キャッシュ再利用は見送り~~ → 別セッションで実装した（G-32。既存の見送り理由（G-21）にあった自己参照構造の問題を、手書きの `unsafe` で解決した）

## G 節（`docs/decisions.md`）に記録した要レビュー事項

- G-1 Rust 1.89.0 固定 / G-2 lint 方針
- G-3 llama.cpp バインディングの選定、pre-tokenizer の回避（KV override + 自前トークナイザ）、実測値
- G-4 システム辞書は Mozc OSS を採用（ライセンス表記義務、`fst` 採用理由、精度の目安）。`evaluation.tsv` は許可を得て取得
- G-5 文節区切りの暫定規則と弱点
- G-6 アライメントの草案 → G-11 で実装済み
- G-7 **状態遷移表の草案**（`SelectCand` は選択のみで確定しない判断を含む）
- G-8 ローマ字・入力バッファの判断（`nn` の soft pending、Preedit への `pending` 追加）
- G-9 プロトコル・サーバーの判断（`revision` を u32、`reload_config` no-op など）
- G-10 その他（CI、xtask、コミット粒度）
- G-11 LLM の変換パイプライン接続（構成・計測結果・未実装事項）
- G-12 設定・環境プロファイル・学習・ユーザー辞書（仕様・優先順位・未実装事項）
- G-13 環境プロファイルの残り4項目（GPU 検出・light のスレッド数削減・minimal 時のモデル解放・キャリブレーション永続化）
- G-14 キーマップ TOML 上書き（composing/converting の個別キー上書き）
- G-15 Rewriter 基盤（全角/半角英数記号・半角カナ）
- G-16 Rewriter: 漢数字変換（digit-for-digit・位取り）
- G-17 範囲操作: 複数文節選択（選択の開始・伸縮・解除のみ。再変換・Rewriter直接書き換えは未着手）
- G-18 select_candidate メソッドの実装（絶対indexでの候補選択。reconvertは未着手）
- G-19 update.auto_check の実装（アップデート確認クライアント。実サーバーは未整備）
- G-20 Rewriter: 日付・簡易計算の追加
- G-21 KV キャッシュ再利用の見送り（理由・再検討条件を記載）
- G-22 範囲選択への再変換・ToHankaku（Mozkey を参照。engine が nagi-rewriter に直接依存する方針転換を含む）
- G-23 予測変換（Tab）。設計書の「Tab/↓」を Mozc の実際のキーマップに合わせて Tab のみに変更した経緯を記載
- G-24 非同期通知の配信基盤（`Server::run` の非同期化。`StdinLock` が `Send` でない問題の対処を含む）
- G-25 ライブ変換: engine側（`Session.live_conversion` / `Engine::live_convert`。タイマーキャンセル不要のデバウンス設計）
- G-26 ライブ変換: server側（デバウンススレッド・`Arc<Mutex<Engine>>` 化・`update_preedit` 配信。Mozkey の実測既定値を採用）
- G-27 ライブ変換: `composing_chunk_len` によるチャンク処理（数字直後の分割を避ける制約が Composer の Piece 構造上自動的に満たされる理由を記載。「編集されたチャンクのみ再変換」の最適化は対象外）
- G-28 確定取消（Ctrl+Backspace）。`ProcessKeyResult.delete_before` の追加。`typeshare-cli` をこの実行環境にインストールして型生成・差分検査まで検証済み（crates.io は到達可能）
- G-29 reconvert（確定済みテキストの再変換）。辞書の逆引きによる専用Viterbi（`nagi-dict::reverse_convert`）。ユーザー辞書は対象外、未知語はreading=surfaceのまま通す（LLM補完は今回のスコープ外）
- G-30 ビームサーチ: 辞書ベースの文全体N-best（`nagi-dict::convert_n_best`。k-best Viterbi）。1件目をLLM再採点済みの1-bestに揃えることで変換品質の後退を防いだ経緯を記載
- G-31 アップデート配布物のed25519署名検証。公開鍵は `config/update-public-key.txt`（2026-10-22 に本番用へ差し替え済み）
- G-32 LLM コンテキストの再利用（KV キャッシュ。自己参照構造・`unsafe_code` の局所解禁・`unsafe impl Send` の根拠・実測値。G-21 の見送りを覆した）
- G-33 LLM のビームサーチ（infer 単体、Stage 1。アルゴリズム・`kv_unified` の必要性・実測・未実装の統合作業）
- G-34 LLM のビームサーチ（server/engine 統合、Stage 2。`Effective::beam_width`・`Pipeline::sentence_candidates`・候補ウィンドウの sentence モード・既知の限界）
- G-35 Phase 0: SudachiDict 対応（辞書内部の pos_id 分離・CSV/matrix.def パーサー）
- G-36 Phase 0: モデル比較（zenz-v3.1 small/xsmall。当時は xsmall が有力としたが H-17 で固定プロファイル比較により small が上と訂正）と、環境プロファイル不可逆降格バグの発見・修正
- G-37 macOS の bundle id を `com.shiki.inputmethod.Nagi` に変更
- G-38 imserver のモデル読み込みを非同期化（`initialize` を即時応答）
- G-39・G-40 ライブ変換中の Enter は表示中の変換結果を確定 / 「ん」重複（`nn` + 子音）の修正
- G-41 GUI 設定 RPC（`get_settings` / `update_settings`）はスキーマ駆動、`config.toml` の書き込みは `toml_edit`
- G-42 ローマ字標準テーブルの欠落 103 件を Mozc 原本との機械照合で修正
- G-43 ライブ変換: 追記中は変換結果を固定表示し末尾のみ再変換（G-47 で全文収束に更新）
- G-44・G-45 変換中の Backspace は変換の取り消し（ライブ変換の表示も破棄）/ Esc の状態別挙動。予測変換の扱いは現状仕様で確定
- G-46 Backspace 等の後はライブ変換を次の文字入力まで抑制
- G-47 ライブ変換は全文再変換に収束・LLM 遅延完了の取り込み・cursor は surface 基準に補正
- G-48 `nn` は保留なしで「ん」を確定（Mozc 準拠。G-8 の soft pending を廃止）
- G-49 Backspace は直前キー入力の取り消し（不一致で確定された文字を保留に戻す）

> G-1〜G-10 は、ユーザーが「暫定案のままで良い」と承認済み（2026-09-27）。
> G-11〜G-51 も、2026-12-14 にユーザーが承認済み（`G-5` の `segmenter.def` も H-150 で取り込み済み）。

## Phase 3 以降の要決定事項（UX の詳細が設計書だけでは一意に決まらない項目）

2026-09-27、ユーザーが回答した内容に基づき着手中・着手予定。**Mozkey**（`koyasi777/mozkey`。Mozc + ローカル Zenz 補正の fork。ユーザーが実際に使用しており「使いやすい」と評価）の実装を UX の参考にする方針（ユーザー指示）。

- ~~**予測変換**~~ → 実装済み（G-23。Tab のみ（Down は Mozc でも予測選択に使われないため対象外）。`[predict]` で設定可能）
- **iOS 設定項目（ios-settings.md 段階4）の一部**: `userdict.enabled` / `snippet.enabled`（ユーザー辞書の語・スニペットの使用の有無。登録内容は保持）と `input.dakuten_cycle`（タッチ入力の「゛゜小」キーの循環順。`small_first` が従来の動作）を実装済み。`predict.next_word` / `predict.next_word_count`（確定直後の次語予測。LLM を使わない軽量版: 学習した「直前の語 → 次の語」のバイグラムを `learning-next.tsv` に記録し、確定直後（Direct）の候補として返す。H-19）を実装済み。LLM を使う版は未実装
- **ローマ字の引き継ぎ（曖昧入力。H-23）**: Backspace でかなを消した後、直前に残った未変換のローマ字（`kypu` の `ky` など、有効な接頭辞）を保留に戻して続けて入力できる（`kypu`→BS→`ou`→「きょう」）。設定 `input.romaji_carryover`（既定 true）
- ~~**ライブ変換**~~ → 実装済み（G-25・G-26。既定 ON、`live_conversion_delay_ms`＝228ms・`live_conversion_min_key_length`＝2文字は Mozkey の実測既定値。デバウンス完了時に `update_preedit` で配信）。**ふりがな（reading）表示**: macOS は 2026-11-25 に実装（設定 `input.show_reading`、既定 OFF。H-145）。Windows は未実装。Enter は表示中のライブ変換結果を確定する（G-39）。Backspace の細かい挙動（ライブ変換結果からの部分確定・取消）は既存の Composing 用ロジックのまま（Mozkey との詳細比較は未実施）
- ~~**非同期通知の配信基盤**~~ → 実装済み（G-24。`Server::run` の非同期化）。`update_preedit` の送出（ライブ変換）は実装済み（G-26）。**`update_candidates` の送出（スタイル変換等）はまだ無い**
- ~~**ビームサーチ（文全体 N-best）**~~ → 実装済み（G-30。辞書ベースのk-best Viterbi。実LLMでの本物のビームサーチは本環境で検証不能なため未着手。候補選択時は選んだ分割へ丸ごと置き換える設計）
- ~~**範囲選択への再変換・Ctrl+U/I/O 直接書き換え**~~ → 実装済み（G-22）

## 実機で確認してほしいこと

このセッションで実装した機能は、実データ（Mozc辞書・zenzモデル）もフロントエンドも無い環境で開発したため、以下は実機（`cargo xtask fetch-dict && cargo xtask build-dict`、必要なら `fetch-model` の後）でしか確認できない。詳細な経緯は各Gエントリを参照。**具体的な手順・コマンド付きのチェックリストは `docs/real-hardware-checklist.md` を参照。**

1. **ライブ変換の基本動作**（G-25・G-26）: 2文字以上のかな入力後、キー入力を止めて約228ms（既定の `live_conversion_delay_ms`）待つと `update_preedit` 通知が届くこと。1文字だけの入力では届かないこと。
2. **ライブ変換の変換品質**: 実データでの変換結果が Space 変換と比べて違和感が無いか。
3. **デバウンススレッドの負荷**: 高速タイピング時に入力ごとに1スレッド立つ設計（G-26）。実際の入力速度で問題にならないか。
4. **長文のライブ変換のレイテンシ**（G-27）: 2026-10-27 に `nagi-live-bench` で計測（H-75）。推論の結果のキャッシュで手前のチャンクは再推論されず、長さに比例して遅くならないため、「編集されたチャンクのみ再変換」の明示的な実装はしない。遅さの本体は 1 チャンクの推論（サンドボックスの CPU で p95 140〜200ms）。基準機（M1）で同じツールを回し、KV キャッシュの接頭辞の再利用（G-32 の未実装分）に着手するか決める。
5. **確定取消（Ctrl+Backspace）**（G-28）: エンジン側の機構に加え、フロント側の `delete_before` 対応も実装済み（macOS: `NagiInputController.swift` の `deleteBeforeCaret`、Windows: `frontend-windows-tsf/src/edit.rs`。2026-11-19 にコードで確認）。実機での動作確認は未実施。
6. ~~**reconvert の逆引き辞書のメモリ増加量**~~ → 実機（Windows、実データ）で実測済み: 約270MB（見積もりの「数十MB」は誤りだった。G-29 追記）。`minimal`/`light` プロファイルでは `reconvert` 使用後に自動解放するよう対応済み（`Dictionary::release_reverse_index`）。`balanced`/`quality` では常駐させたまま。
7. **reconvert の推定精度**: 辞書のみでの読み推定（LLM補完なし）が実際の確定済みテキストに対してどの程度使えるか。未知語（辞書に無い表記）の頻度も含めて確認してほしい。
8. **ビームサーチ（文全体N-best）の実際の見え方**（G-30）: 実データ・実LLMで、Space変換の1回目に候補窓が開く挙動（設計書どおりの `initial_view = sentence`）が実際に使いやすいか。1件目はLLM再採点済みの結果に揃えたが、2件目以降は辞書コスト順（LLM再採点なし）なので、この並びが不自然に感じられないか確認してほしい。
9. ~~**アップデート署名検証の鍵**（G-31）~~ → 本番用の鍵に差し替え済み（2026-10-22。公開鍵は `config/update-public-key.txt`、秘密鍵は Actions Secrets `NAGI_UPDATE_SIGNING_KEY`）

## macOS 実機へのインストール手順（手動）

bundle id は `com.shiki.inputmethod.Nagi`（G-37）。CI の artifact `Nagi.app`（`Nagi.app.zip`）または `cargo xtask bundle-macos` の出力を使う。

1. artifact を展開して `Nagi.app` を得る
2. `~/Library/Input Methods/` に `Nagi.app` を置く
3. `xattr -cr ~/Library/Input\ Methods/Nagi.app`（quarantine 属性の除去）
4. `~/Library/Input\ Methods/Nagi.app/Contents/MacOS/NagiIMEApp --register`
5. `killall TextInputMenuAgent`
6. システム設定 > キーボード > 入力ソース で Nagi（日本語）を追加する。表示されない場合は再ログインする

### アンインストール

`curl -fsSL https://nagi.shiki-01.com/uninstall.sh | sh`（`web/static/uninstall.sh`）で、動作中の Nagi（NagiIMEApp・同梱の imserver）を止めて `~/Library/Input Methods/Nagi.app` を削除する。設定・学習データ・辞書・モデル（`~/Library/Application Support/com.shiki.nagi/`）は既定では残す。消すときは `curl -fsSL https://nagi.shiki-01.com/uninstall.sh | sh -s -- --purge`（確認プロンプトあり。非対話では `-- --purge --yes`）。入力ソースの一覧から Nagi を外すにはログアウトして再ログインする。何度実行しても失敗しない。

### macOS のリリース手順（Developer ID 署名・公証、H-37）

1. 初回のみ: `cd core && cargo xtask gen-update-key` で鍵ペアを作る。秘密鍵を Actions Secrets `NAGI_UPDATE_SIGNING_KEY` に登録し、公開鍵で `config/update-public-key.txt` を置き換えてコミットする（2026-10-22 に実施済み）
2. 初回のみ: Secrets に `MACOS_DEVELOPER_ID_P12`（「Developer ID Application」証明書と秘密鍵の .p12 を base64 にしたもの）と `MACOS_DEVELOPER_ID_P12_PASSWORD` を登録する。公証には iOS と共通の `ASC_KEY_ID` / `ASC_ISSUER_ID` / `ASC_KEY_P8` を使う
3. `core/Cargo.toml` の `[workspace.package] version` を上げて main にコミットし、`gh workflow run macos-release.yml --ref main -f version=X.Y.Z` を実行する。リリース `macos-vX.Y.Z`（zip と `latest.json`）が作られ、web ワークフローがサイトの `/updates/macos/latest.json` を更新する
4. 利用者は `curl -fsSL https://nagi.shiki-01.com/install.sh | sh` で入れ、以降は入力メニューの「アップデートを確認…」で更新する（起動時の自動確認はコアが通知する）

### 設定ウィンドウの開き方

メニューバーの入力メニュー（Nagi を選択中に出る入力ソースのアイコン）→「設定…」で「Nagi 設定」ウィンドウが開く（680×560・4 タブ: 一般・キー割当・ユーザー辞書・学習と抑制語、H-152）。一般タブの項目はコアが返す記述子（`get_settings`、G-41）から描画され（iOS 専用設定は除外）、変更は即時に `config.toml` へ保存・反映される。開発時は IMKServer を起動せず `NagiIMEApp --settings --engine <imserver> --user-dir <dir>` でウィンドウだけ開ける。

### 辞書・モデルと LLM 版の配置（実データで動かす場合）

上記の `Nagi.app` は辞書・モデルを含まず、LLM も無効（読みがそのまま返る）。実データで動かすには以下を行う。CI（`macos-frontend.yml`）の artifact は repo メンバー限定で、公開配布ではない。

1. artifact `nagi-data`（`nagi-data.zip`、保持 7 日）を展開し、中身（`dict/` と `models/`）を `~/Library/Application Support/com.shiki.nagi/data/` に置く（`data/dict/nagi-dict.bin`、`data/models/zenz-v3.1-small-Q5_K_M.gguf` になる）
2. 辞書変換だけなら 1 で足りる。LLM 変換を使うには artifact `Nagi-llama.app`（`Nagi-llama.app.zip`）を展開し、`~/Library/Input Methods/` の `Nagi.app` と差し替える（展開物の名前は `Nagi.app`。手順 3〜5 の `xattr -cr` と `--register` をやり直し、`killall TextInputMenuAgent`。すでにプロセスが動いている場合は `killall NagiIMEApp` 相当で再起動する）
3. 確認: 「きょうはいいてんきですね」等を入力して Space。漢字混じりの候補が出れば辞書が効いている。LLM が効いているかは、辞書のみより文脈に沿った 1 件目になるか（例: 同音語の選び分け）で判断する。読みがそのまま返る場合は data-dir のパスとファイル名を確認する

## Windows フロント（Phase 5、2026-10-22、決定は decisions.md H-39）

| 項目 | 状態 |
| --- | --- |
| `frontend-windows/`（`nagi-windows`、unsafe 禁止・OS 非依存） | 実装済み・Linux でテスト済み（H-43 で `status` のメニュー・`reconvert` の候補を追加）: キー正規化（VK_IME_ON/OFF・VK_OEM_BACKTAB を含む）、JSON-RPC クライアント、子プロセス通信路、EngineSupervisor（指数バックオフ再起動・`restore_session`）、revision ゲート、SessionStore、H-40: `candidates` / `environment` / `context` / `preedit_style` / `status`、**H-41 で追加**: `mode`（OS のモードとの同期。同じモードなら送らない）、`reconvert`（再変換の対象判定）、`toast`（通知の配置）、`icon`（.ico の生成）、`Metrics::scaled`・`primary_first`・`ResumeDetector`・`DISPLAY_ATTRS`・`range_shifts` |
| `frontend-windows-tsf/`（`nagi-windows-tsf`、cdylib、unsafe はここに隔離） | **H-41 で OS 層を実装**（実機未確認）: 候補ウィンドウ（GDI・非アクティブ・DPI・モニター作業領域・`GetTextExt`）、通知トースト、隠しメッセージウィンドウ（非同期通知の即時反映・30 秒タイマー・電源/スリープ復帰通知）、`EnvironmentProbe` の Win32 実装、`set_context`（周辺テキスト・`InputScope`・アプリ ID）、表示属性（`ITfDisplayAttributeProvider` + `GUID_PROP_ATTRIBUTE`）、入力モード（コンパートメント。タスクトレイの「あ / A」）、再変換（`ITfFunctionProvider` / `ITfFnReconversion` とコアの `reconvert_selection`）、入力方式アイコン（.ico をコードで生成）。OS 非依存の `render` / `engine`（セッションごとのイベント購読を含む）は Linux でテスト済み（16 件） |
| 検証 | Linux で `cargo check` / `cargo clippy -D warnings --target x86_64-pc-windows-gnu --all-targets` が通る（型・シグネチャのみ。リンクと実行は未確認）。**Windows 実機での確認は下の「実機（0.1.14）」行を参照**（H-41 時点の記述。現在は主要機能が実機で動作） |
| 実機（0.1.16、2026-11-21） | 0.1.15→0.1.16 の自動更新（右クリック「更新を確認…」→更新ページ→取得→「更新を適用…」→UAC 1 回→`verify.ps1 status` で VERSION 0.1.16）、ネイティブ設定画面（H-104。表示・項目の変更の反映・シンプル/詳細・データ/ファイルページ・多重起動・閉じたあと imserver が残らない・キーボード操作）、候補ウィンドウの位置（最初の 1 文字を含む）、右クリックメニューの幅（H-103）、`irm …/install.ps1 \| iex` と `uninstall.ps1`（0.1.15、2026-11-20）はすべて OK（ユーザー報告。決定は H-112）。**未確認**: 標準ユーザー、VC++ なしの環境、ARM64（H-107 で実装済み。ARM64 実機は未実行・実機なしのためバグ報告待ち）、SmartScreen の文言の記録、曖昧入力の Windows 実機。以下は 0.1.14 時点の記録 |
| 実機（0.1.14、2026-11-20） | **TSF フロントは Windows 実機で動作確認済み**（ユーザー報告）: 導入、設定 GUI（H-97）、候補の重複・位置の修正（H-98）、プロファイル判定（メモリ判定の見直し H-99）、キー応答、モード切替、ライブ変換、右クリックメニュー（自前ポップアップ、H-96）、imserver の寿命管理（親プロセス監視、H-96）、スタートメニュー。自動更新（H-95）は 0.1.16 で確認済み（上の行）。`verify.ps1 status` で旧版 DLL を使うホストを表示（H-101）。**未確認**: 自動更新、更新時の旧エンジン停止、uninstall、標準ユーザー、VC++ なしの環境、ARM64、SmartScreen、曖昧入力の Windows 実機（`docs/real-hardware-checklist.md` §8 冒頭）。未実装は下の「未実装」行 |
| H-43 で追加 | 実装済み（実機未確認）: `ITfFnReconversion::GetReconversion`（範囲を読み → コア `reconvert` → 範囲全体を置き換える候補の `ITfCandidateList`。候補の組み立ては `nagi_windows::reconvert::range_candidates`、テスト済み）、言語バーのボタン `langbar.rs`（あ / A の表示・左クリックでひらがな ⇄ 英数・メニューにモード / 状態 / 設定ファイルを開く。ロジックは `nagi_windows::status` の `menu_entries` ほか、テスト済み。モードの変更はコンパートメント経由）、`cargo xtask gen-licenses --platform windows\|ios\|all`（Windows は `THIRD_PARTY_LICENSES_WINDOWS.md` 104 crates。`bundle-windows` が zip に `THIRD_PARTY_LICENSES.md` として同梱）。複数ホストでのエンジン共有は**設計メモのみ**（責務・パイプ名・ACL・寿命・移行手順・実測項目。decisions.md H-43 §4） |
| 設定 GUI（H-97。H-104 でネイティブ化 → **H-130 で WebView2 に変更**） | 実装済み・Linux でテスト済み・**起動と基本動作は 0.1.14 で確認済み（H-101）。0.1.24 で WebView2 版は問題なし（ユーザー報告、下の 0.1.24 の行）**: `core/settings-ui/`（`nagi-settings.exe`。既定は WebView2 のウィンドウ（H-130）、使えなければ既定のブラウザで開く（H-136。ネイティブ Win32 画面と `--native` は削除）、`--web` は既定のブラウザ。画面の中身は 127.0.0.1 の HTTP サーバー。画面は `get_settings` / `update_settings` の記述子から自動生成。トークン・Host/Origin 検証・CSP・自動終了。imserver は `--no-llm` の子プロセス）。右クリックメニュー「設定…」・スタートメニュー「Nagi 設定」・`bundle-windows`・CI に追加。単体 36 件 + 実 imserver との統合 2 件（0.1.24 時点で `http/tests.rs`・`tests/assets.rs`・`tests/integration.rs` に増加）。**第 2 波（0.1.26〜）でユーザー辞書の管理 UI・キー割当の編集 UI を実装済み**（下の 0.1.25〜0.1.29 の行。H-137・H-138） |
| 未実装 | 候補ウィンドウのマウス操作（v1 非目標）、再変換候補の選択結果の学習、辞書・モデルのアプリ内ダウンロード導線、Authenticode 署名の実施（方針は H-110 で SignPath Foundation に決定・未申請）、設定画面の残り（曖昧入力の強度設定・振り返り表示、選択範囲から単語登録の導線）、アクセシビリティ（読み上げの確認と補完）、第 4 波の残り（スタイル変換の実モデル配布導線・フロント側進行中インジケータ・英日判定の段階 2・3。スタイル変換・ペルソナ注入のコア基盤は H-150、GGUF モデル選定・実測は H-155 / `docs/style-model-eval.md` で完了）、macOS / iOS 側の残り（macOS 設定画面のキー割当・ユーザー辞書・学習/抑制語管理は H-152 / `30cf061` で実装済み〈`macos-frontend.yml` 通過、実機確認待ち〉。macOS バックアップ UI、macOS / iOS の `retro_review` 表示・`extended_input_modes` 対応は未実装。H-132・H-148・H-152）。~~設定の一括エクスポート/インポート・Windows の `retro_review` 表示・Windows の拡張入力モード表示と同期・コアの secure input 学習順位~~ は Windows 0.1.30（H-148）で実装済み（要実機確認）。~~ARM64~~ は H-107 で対応済み。ネイティブ設定画面は H-136 で削除 |
| 見送り（2026-11-21） | **複数ホストプロセスでのエンジン共有ブローカー**（名前付きパイプ + 常駐ブローカー）: 設計メモのみ（H-43 §4）。実測が先で、材料として `[mem] imserver` のログ（H-117）を入れた段階。導入すると寿命管理・ACL・移行の作り込みが増える。**2026-11-22 に起動不可ホスト（os error 15623 等）の救済策として評価し、「今はやらない」と決めた**（工数 2〜3 週間の見積もり。救いたい AppContainer・保護されたアプリは設計上パイプに繋げない。再検討は入力が必要なアプリでの発生報告が出たとき。H-125）。**ARM64X**: x64 エミュレーションのアプリ向けに別の DLL 形式を作る必要があり、ARM64 実機も無い（H-107 の既知の制約）。**32bit ホスト**: DLL とエンジンの追加ビルドが要る。**winget / MSI**: 署名（H-110、未申請）が前提で、導入手段はセットアップ .exe（H-111）で足りている（H-42）。いずれも要望やバグ報告が出たら再検討する |
| 設定画面・アイコン・位置補正（H-114〜H-117、2026-11-21） | 実装済み・Linux で単体テストのみ・Windows 実機未確認（`docs/real-hardware-checklist.md` §8.9）: 設定画面のレイアウト刷新（サイドバー全高・フッター・4dp グリッド・「{項目名}を既定に戻す」の読み上げ名。H-114）、Nagi ロゴへのアイコン統一（コード描画・`nagi.ico`・exe への埋め込み・`[windows] indicator_icon` のカラー/モノクロ。H-115。未統一: トースト等・Inno 画像・`--web`・macOS）、診断 `nagi-settings --diag`（29 項目。H-116）、候補位置の補正（`window-offsets.tsv`）・保留 150ms のフォールバック・`[mem] imserver` ログ（H-117）。これにより解消した課題: 「既定に戻す」の読み上げ名（H-104 の未実装）、位置を測れないアプリでの候補の保留 |
| 0.1.19〜0.1.24（2026-11-21〜22。決定は H-118〜H-131） | 実装済み・Linux で単体テスト・型検査。**実機は 0.1.24 のみ確認（下の行）**: ネイティブ設定画面 v2（H-136 で削除。GDI+・バッファ描画・ブランド/ヒーロー/カード・`settings-ui-state.json`・「整えてから表示」・スクロール描画。H-118・H-121）、**変換 UI のテンプレート 5 種と詳細 20 項目**（`[windows] candidate_*`・`toast_*`・`mode_popup_*`・`preedit_underline`。H-119）、**コアのキー割当**（F6〜F10・CycleForm・全角スペース `input.space_width`・無変換/カタカナ・ページ送り・ToggleLive・プリセット 4 種・`get_keymap` / `validate_keymap`・`extended_input_modes`・前方一致予測の secure input 対応。H-120。macOS にも影響）、モード表示アイコンの実フォントのグリフ（H-122）、1 文字目の候補位置（マウス位置フォールバック廃止。H-123）、`ITfFnConfigure`（`ThreadingModel=Both`・`GetFunction`。H-124）、起動不可ホストの再試行打ち切り・`[host] exe=`（H-125）、診断 `tsf.language_options` と ACL 付与（H-126）、インジケーターの初回の色（H-127）、エンジン停止の理由ログ `[engine] exit code=… reason=…`・停止トーストの廃止（H-128）、カテゴリ登録 6 種・Display Description・診断の `tsf.log` 判定（H-129）、**設定画面を WebView2 + Web UI に切替**（H-130。ネイティブ画面は H-136 で削除し、フォールバックは既定のブラウザ）、Web UI の全面刷新と診断の HTTP API（H-131） |
| 実機（0.1.24、2026-11-22） | 診断（`nagi-settings --diag`）は **NG 0・要確認 0・OK 23**、**WebView2 の設定画面は問題なし**（ユーザー報告。ログ・計測値は未取得）。0.1.20 では言語のオプションに「オプション」が出なかった（H-124）。**未解決**: 言語のオプションの「オプション」「削除」（再起動後の確認待ち。H-126・H-129 の登録は反映済み）。**未実施**: 0.1.18 の公開版への切替（`windows-promote.yml`）。未確認の詳細は `docs/real-hardware-checklist.md` §8・§8.9 |
| 0.1.30（2026-11-23、`8d970dd`、決定は H-148） | 実装済み・Linux で単体/統合/Playwright テスト済み・**Windows 実機未確認**: (1) 設定のバックアップと移行（`export_backup` / `preview_backup` / `apply_backup` / `list_backups` / `restore_backup` + Web UI「バックアップと移行」、自動バックアップ 5 世代・ロールバック）、(2) 遡及再評価（`retro_review`）の提案トーストと確定済みテキストの置換（`frontend-windows/src/retro.rs`、`frontend-windows-tsf/src/retro_popup.rs`）、(3) 拡張入力モードの宣言と同期（`capabilities.extended_input_modes = Some(true)`、あ / カ / ｶ / Ａ / A 表示と `TF_CONVERSIONMODE_*`・`GUID_COMPARTMENT_KEYBOARD_OPENCLOSE` 同期、`mode.rs`・`indicator.rs`・`status.rs`・`langbar.rs`）、(4) `set_session_context` による secure input / 停止アプリの学習順位抑止。また `4f54e41`（2026-11-22）で `THIRD_PARTY_LICENSES_WINDOWS.md` を再生成済み |
| 0.1.25〜0.1.29（2026-11-22。決定は H-132・H-136〜H-142） | 実装済み・Linux で単体テスト・型検査・Playwright。実機は下の行: 0.1.25 = 設定画面を Windows 11 風に刷新（H-132）／0.1.26 = **第 2 波**: キー割当の編集 UI（`set_keymap` / `reset_keymap` / `export_keymap` / `import_keymap`。`toml_edit` で `[keymap.*]` のみ・原子的・ホットリロード。H-137）、ユーザー辞書の管理（`list_user_dict` ほか 7 RPC。Mozc TSV・5MB・内容はログに出さない）と学習・抑制語の管理（H-138）／0.1.27 = 余白のトークン・サイドバー 4 グループの再編（H-139）、診断で制限されたホスト 9 件を想定内に（H-142）／0.1.28 = ネイティブ設定画面の削除（約 10,000 行の削減。H-136）、キー割当の編集をダイアログに戻す、アニメーション（`motion.css`。H-140）／0.1.29 = キー割当の「別のキーに変更 / 別のキーも追加 / 無効にする」と原子的な `replace_keymap`（H-137）、「Windows のみ」表記を Web UI 側で除去（H-141） |
| 実機（0.1.26〜0.1.28、2026-11-22） | ユーザー報告（ログ・計測値は未取得）: **0.1.26** 診断 OK・ユーザー辞書の書き出しも可・キー割当は反応が見えない不具合の報告 → **0.1.27** 診断 NG 0・OK 23、「開く」「問題ない」、追加をダイアログに戻す要望・アニメーションの要望 → **0.1.28** 診断 NG 0・OK 23、確認項目 2-1〜2-4・3-2〜3-4 は問題なし、`--native` は開く（無視。H-136）、「変更」ボタンの文言の指摘 → **0.1.29・0.1.30** は確認待ち。**未確認**: WebView2 の無い環境（ブラウザで開く）、キー割当 3 択・`replace_keymap`（0.1.29）、0.1.30 の 4 機能（H-148）。**0.1.30 は 2026-12-14 に `windows-promote.yml` で公開版（prerelease ではない）に昇格済み**。**言語のオプション（「オプション」「削除」）は 0.1.28 時点でも未解決**（再起動前。H-124・H-126・H-129）。詳細は H-142 末尾の表 |
| 既知の課題（0.1.24 時点。0.1.30 でも (1)・(2)・(5) は残る） | (1) 言語のオプションの「オプション」「削除」が出ない（原因未特定。H-124 の仮説は外れ、H-129 の登録見直しは再起動後の確認待ち）。(2) imserver を起動できないホスト（os error 15623 等）では変換が動かず素通しになる（再試行は 3 回で打ち切り。ブローカーは見送り。H-125）。(3) WebView2 ランタイムの無い環境では既定のブラウザで開く（0.1.28 から。H-136。実機未確認。0.1.24 の記述は「ネイティブ版にフォールバック」だった）。(4) ~~`webview2-com` の追加（H-130）に対し `THIRD_PARTY_LICENSES_WINDOWS.md` の再生成が要るか未確認~~ → `4f54e41`（2026-11-22）で再生成済み。(5) キー割当・テンプレート・位置補正および 0.1.30 の各項目は個別の実機確認が未了（§8.4・§8.9） |
| サイト（`web/`） | 2026-11-21 にデザイン刷新: ファーストビューの作り直し（`+page.svelte`・`Minamo.svelte`）、ヘッダーとフッターのロゴを共通化（`Logo.svelte`）。Windows 欄は配布中の表示（e832774）。実機・ブラウザでの見た目は未確認（チェックリスト §8.9） |
| 実機（0.1.17、2026-11-21） | セットアップ .exe（H-111。導入・UAC・辞書/モデル取得の別窓・「アプリ」に 1 件・アンインストールとユーザーデータの確認）、文書切替・キャレット移動での確定（H-105）、ダークモード・ハイコントラスト追従（H-106）、モード切替の「あ / A」表示（H-109）、UILess（H-108）は問題なし（ユーザー報告。ログ・計測値は未取得。§8.8 の細目は未記録。決定は H-113）。**未確認**: `ITfFnConfigure`（場所を案内中）、ARM64（H-107。実機なし・バグ報告待ち）。0.1.17 は `windows-promote.yml` で prerelease から公開版に切り替え。SignPath の申請は後回し（未申請、H-110） |
| H-102・H-105〜H-109（2026-11-21） | 実装済み・Linux で単体テスト・型検査のみ（上の 0.1.17 の行のとおり一部は実機確認済み）（`docs/real-hardware-checklist.md` §8.5・§8.8）: 候補の先頭位置の再測定（H-102）、文書フォーカス（`ITfThreadMgrEventSink`、`FocusTracker` で冪等化）・キャレット移動（`ITfTextEditSink`）での確定と `ITfFnConfigure`（H-105）、候補ウィンドウ・トーストのライト / ダーク / ハイコントラスト追従（`theme.rs`、H-106）、UILess（`ITfCandidateListUIElement`、`ui_element.rs`、H-108）、モード切替時のキャレット付近表示（H-109） |
| ARM64 配布（H-107） | 実装済み・Actions と ARM64 実機は未実行: CPU 別 zip・manifest（`latest-arm64.json`）、`windows-11-arm` ランナー、`ARCH` ファイルと PE Machine 検査、`install.ps1` の CPU 判定、`update_check` の取得先。x64 エミュレーションのアプリでは使えない（ARM64X 未対応） |
| 署名方針（H-110）・セットアップ .exe（H-111） | 署名は SignPath Foundation に申請する方針（**未申請**。手順 `docs/code-signing.md`、公開ポリシー `web/src/routes/code-signing/`）。Inno Setup のセットアップ .exe は実装中（詳細は H-111 に実装後追記） |
| 配布（H-42） | 実装済み・Actions と実機では未実行: `cargo xtask bundle-windows`（DLL・imserver・スクリプト・ライセンス・`SHA256SUMS` を zip 化。Linux で単体テスト 10 件）、`frontend-windows/dist/install.ps1` / `uninstall.ps1`（`%ProgramFiles%\Nagi`、`regsvr32`、辞書・モデルは配布元から取得、`-RemoveUserData`）、`web/static/install.ps1`（`irm \| iex`）、`windows-release.yml`（MSVC ビルド・ed25519 署名・prerelease 既定・Authenticode は Secrets があれば）、`ci.yml` の PowerShell 構文検査。SmartScreen は署名なし + 手順書（`docs/windows-install.md`）。PowerShell の構文は Linux の pwsh 7.5 で検査済み |
| CI | `ci.yml`（手動実行のみ）の `core` ジョブで 3 OS の build/test、`windows-tsf` ジョブ（ubuntu、`x86_64-pc-windows-gnu` の check/clippy）を追加（H-40）。Actions 上では未実行。H-42 で `windows-scripts` ジョブ（PowerShell 構文）を追加 |

## 既知の問題

- ~~CI の `types` ジョブは `typeshare-cli` を毎回 `cargo install` する~~ → `actions/cache` でバイナリをキャッシュするよう修正（`~/.cargo/bin/typeshare`。キー `typeshare-cli-<os>-v1`。バージョンを上げたい場合はキーの `v1` を変える）
- 途中のコミットには、後続コミットの変更に依存してビルドできないものがある（最終状態は通る）
- 文節区切りは H-150 で Mozc `segmenter.def`（`nagi-dict.bin` version 3 セクション 11）を取り込み済み。表の無い辞書（version 2 等）向けフォールバックとして `bunsetsu.rs` の暫定ヒューリスティックが残る
- `Preedit` の Composing 表示では、非 ASCII 文字（絵文字など）も japanese 種別の 1 セグメントにまとまる
- `nn` は G-48 で Mozc 準拠（保留なしで「ん」）に変更済み。Mozc 実機との照合は未実施（`konnichiha` → こんにちは、`kanna` → かんな は通る。`nnn` は「んん」）
- ゴールデンテストの期待値は、テスト担当のサブエージェントが仕様から書いた後、実装の挙動と食い違う箇所を「仕様に照らして」修正したもの。仕様の根拠は `docs/decisions.md` G-7。追加のレビュー（標準 IME との挙動照合）は未実施
- macOS 実機でのフロント接続は確認済み（2026-11-19。pending-checks.md macOS 表 No.1〜7、ユーザーの実機確認で問題なし）。Windows 実機でのフロント接続は 0.1.14 で確認済み（2026-11-20、ユーザー報告）。標準 IME との挙動照合、レイテンシベンチ（p95）は未実施
- `infer` の `LlamaModel` はコンテキストを 1 つ使い回す（KV キャッシュ再利用・実LLMビームサーチとも server/engine まで接続済み。G-32、G-33、G-34）が、GPU オフロードは未対応

## CI

（最終確認の結果は未記録。Phase 5 の CI ジョブは「Windows フロント」節の表のとおり Actions 上では未実行。確認したらここに追記する）

## iOS 向けコアの追加対応（2026-10-14）

- `nagi-server` に feature `update-check`（既定 ON）を追加。`ureq` と更新確認・配布物取得の HTTP を裏に置き、`nagi-ffi` は `default-features = false` で依存する（iOS の XCFramework に TLS 実装を入れない。`docs/ios-release.md` §0.2）。無効時は `update.auto_check` が no-op。検証ロジック（ed25519・SHA-256）は feature 外
- `cargo xtask gen-licenses [--platform ios|windows|all]`: 配布物ごとの依存ライセンス一覧を生成。iOS（nagi-ffi の閉包）は `THIRD_PARTY_LICENSES.md`（`docs/ios-release.md` §0.5）、Windows（nagi-windows-tsf + nagi-server の閉包）は `THIRD_PARTY_LICENSES_WINDOWS.md`（H-43）

## iOS の未完了項目（2026-10-14、2026-10-16 更新）

実機未確認だった項目（キーボード UI の細部、入力中の候補・部分変換、`set_context`、レイアウト（JSON・toggle・longPress・shortcut）、設定タブ、ホストの案内・データ・About、堅牢性（`set_environment`・メモリ警告）、コア API への追従）は 2026-10-22 に実機で確認し、問題なしだった。`docs/ios-device-checklist.md` §2 に移した。

残り（詳細は `docs/mobile-roadmap.md` §0 と `docs/ios-device-checklist.md` §0）:

1. ~~本体アプリ: ユーザー辞書の登録・編集 UI（`userdict.entries`）~~ → 実装済み（`App/UserDictionaryView.swift`。実機確認は `docs/ios-device-checklist.md` §2）
2. 配布の準備: 正式なアイコン、プライバシーポリシー、外部テスト（Beta App Review）、フルアクセスの用途の明記
3. 堅牢性: 複数プロセスでの学習データの同時アクセス（D-5。2026-10-23 に順番の確認まで済み。H-150 でユーザー辞書・抑制語・英字学習・復元書き込みも `FlushLock`〈ロックファイル削除なし〉で排他化し同時書き込みテストを追加済み。残りは実機での真の同時書き込み確認のみ）、他機種での上限・応答時間の実測（後日。ユーザーが実施予定。checklist §5.4）
4. 設定のコア側新規項目（`docs/ios-settings.md` §4 段階4。未完了の詳細は下の「設定のコア側新規項目（B-1）」）
5. 最後にまとめて: 見た目と操作感の調整（未完了の詳細は下の「見た目と操作感の調整（B-2）」。範囲は未決）
6. ~~要判断（診断ログの既定・iOS の既定モデル）~~ → 決定済み（H-22。診断ログは TestFlight で既定 ON・App Store 版で既定 OFF、既定モデルは small。`RequestsOpenAccess` は H-18 で true。`docs/ios-device-checklist.md` §0）
7. D-6: 設計書への追記を実施（2026-10-23）
8. 2026-10-23 の確認で残ったもの: 既定の同期待ち時間（H-10。checklist §5.5。未決）、`docs/ios-release.md` §0.3 系の 4 項目（checklist §5.6。Mac と Xcode が要る。CI の成果物はログのみ）、フルアクセス（触覚）の OFF / ON 比較（H-18。checklist §5.3）、速打ちで音・触覚が鳴らない改善要望（checklist §1）

### 設定のコア側新規項目（B-1）

- コアにすでにある（`core/config/src/settings.rs`、`config/default.toml`。iOS 画面に出ているかは確認が要る）: `input.dakuten_cycle`、`learning.strength` / `learning.forget_days` / `learning.max_entries`、`predict.next_word` / `predict.next_word_count`（LLM 版は未実装）、`convert.calculator`、`userdict.enabled` / `snippet.enabled`
- コアにまだ無い（9 件）:
  1. `convert.half_width_alnum`（数字・英字を半角で確定。`half` / `full` / `follow_input`）→ **実装済み(core)**（Literal 文節の確定時のみ。候補で明示選択した表記は優先。記号は変えない）
  2. `convert.date_time`（「きょう」「いま」などの日付・時刻候補）→ **実装済み(core)**（`DigitsToDate` と、新しい `DateTimeRewriter`（「きょう」「いま」「ことし」「こんげつ」「ようび」など）の両方の on/off。タイムゾーンは `convert.time_zone` と `set_environment` の `utc_offset_minutes`。選んで確定しても学習しない。H-71・H-72。iOS 実機は未確認）
  3. `input.auto_commit_ms`（一定時間で自動確定。既定は無効。入力を失わない原則との兼ね合い） → **見送り（H-74）**
  4. `input.auto_space_alpha`（英単語の後の自動スペース） → **実装済み(core)**（英語の候補を選んで確定したときだけ後ろに半角スペースを足す。続けて句読点を入力したら `delete_before` で消す。H-74。iOS 実機は未確認）
  5. `input.long_vowel_assist`（「ー」「っ」の補助） → **見送り（H-74）**
  6. `userdict.max_entries`（ユーザー辞書の上限。今は iOS 側の定数で、コアの設定に無い）→ **実装済み(core)**（読み込み時は先頭から上限まで、超過分は通知 `user_dict_limit`。`import_user_dict` は超えるなら INVALID_PARAMS で拒否）
  7. `snippet.entries`（スニペットの登録・編集。iOS の `UserDictionaryView` に実装がある可能性があり、確認が要る）
  8. 次語予測の LLM 版（`predict.next_word` の拡張。上の「次語予測」の未決事項）
  9. `exp.*`（`exp.style_convert` / `exp.reconvert` / `exp.speculative_decode` / `exp.llm_reranker`。実験的機能。コアにまだ無い）
- 注意: `docs/ios-settings.md` §2 の「状況」列は、実装済みの項目も「新規(core)」のままになっている。更新は別作業。

### 見た目と操作感の調整（B-2）

範囲は未決（`progress.md` の「最後にまとめて」は範囲を決めた一覧が無かったため、資料の記載から挙げた）。範囲はユーザーが決める。

1. 入力中の候補: 並び・件数（H-14 当初 12 件 → H-151 で読み全体 30 件・`suggest_max` 200 件・接頭辞別 30/10/8/6 件＋末尾 5 表記保証へ拡充）、展開「﹀」のグリッド（H-14）
2. 次語候補の見え方: 薄い背景の濃さ、消える速さ（H-19。確認済みだが調整の余地あり。H-151 で候補バー右端に破棄の `×` ボタンを追加）
3. 「もしかして」の表示: 候補バーでのラベルの見え方、余分な候補（「上」「上じ」。2026-10-23 に確認。調整余地あり。H-24・H-25）
4. 絵文字・顔文字の候補: 読み（例: えがお）での見え方と、設定 UI への追従（H-21。設定 UI は未完了）
5. 「簡易モード（辞書のみ）」の注意: 出す条件（10 秒以上続いたとき）と文言（H-26。未確認）
6. 変換の差し替え（small）: 0.6 秒後の差し替えのちらつき（H-10。checklist §5.5 と同じ）
7. テーマ・アクセント・キーの間隔・角丸・高さ: 既定値の見直し（checklist で確認済み。既定値を変えるかは未決）
8. 片手モード: 幅 0.9 でのボタンの大きさ（確認済み。調整の余地あり）
9. ホームの「LLM が使える見込み」の文言（`App/DataStatusView.swift` 付近）
10. 入力テストタブの説明文: H-34 で修正済み。再確認

範囲外: 本物のアプリアイコン、プライバシーポリシー、Beta App Review（配布の準備。上の項目 2）／キーボードが切り替わる件（H-33。iOS の仕様で、Nagi 側では直せない）／`docs/ios-backlog.md` §3 の未実装のアイデア（クリップボードのタブ、句読点の自動置換など）

## キーアイコンの Iconify 対応（2026-10-22、決定は decisions.md H-36）

- 実装済み（実機・CI 未確認）: `icon` の `sf:` / `iconify:` 書式（スキーマ + `LayoutLoader.decode`）、ホストアプリの取り込み時の解決（`App/IconifyResolver.swift`。Iconify API → WKWebView で PNG 化 → App Group `keyboard/assets/icons/`）、拡張の描画（`KeyIconView`）、ライセンス一覧（レイアウトタブ・About）
- サイトエディタ（`web/`）の `iconify:` 対応は完了（`validate.ts` の書式検査、アイコン入力欄、ブラウザ直取得のプレビュー、書き出し JSON は ID のみ）。
- 2026-10-23 に実機で取り込み・描画を確認（問題なし。H-44）
- 未完了: 開発環境からの Iconify API の実応答の確認（開発環境から接続できず未確認）

## iOS 実機確認待ちの一覧（2026-10-23）

実装済みで、実機（TestFlight）での確認が済んでいないもの。確認手順は `docs/ios-device-checklist.md` §5 を参照。

| 項目 | 節 | 状況（2026-10-23） |
| --- | --- | --- |
| メモリ上限の閾値（150/1024/2048MB）と LLM 再読み込みの見直し | H-16・H-26 | **報告待ち。** 実機で意図的に起こせないため、ユーザーが自然に起きたときの診断ログを待つ（checklist §5.2）。再読み込みの待ち時間は H-26 のとおり（約 10〜12 秒。「30 秒」はコア側の自動再読み込みの値） |
| フルアクセスが要る機能（触覚など）の可否 | H-18 | **据え置き（未確認）。** OFF / ON の比較を実施していない（checklist §5.3） |
| 他機種での拡張のメモリ上限・応答時間の実測、small の応答時間の実機再確認 | H-17 | **後日。** ユーザーが別の機種で後日実施する（checklist §5.4） |

確認済み（2026-10-23 の実機確認。詳細は `docs/ios-device-checklist.md` §2、記録は H-44）:
- 曖昧入力 M1・M2（H-24・H-25）: 確認、調整余地あり。`kamji` で「感じ」は出るが、「上」「上じ」の余分な候補が出る（`m` を `i`（かみ）と読んだ補正と思われる）。誤補正の多さと並びは未判断。σ_noise は実測しない（指の位置を保存しない方針）。
- 絵文字・顔文字候補の見え方（H-21）: 問題なし。設定 UI への追従は未完了。
- Iconify のキーアイコン（H-36）: 問題なし。
- 学習データの削除（D-5）: 順番の確認で問題なし。コア側の排他ロック（`FlushLock`、ロックファイル非削除）は H-150 で完全化済みだが、実機での同時書き込みは偶然にしか起きないため未検証。
- クリック音（compat）・触覚の設定値と実際の動作（H-30）: 設定どおり。改善要望あり（速打ちで前回の音・触覚が終わるまで次が鳴らない。`docs/ios-device-checklist.md` §1 の改善要望。未対応）。
- コア API の連携（capabilities / get_key_table / set_environment / メモリ警告）: 2026-10-22 の項目で確認済み。

確認済み: メール・URL 欄の英字切替、検索欄の改行キー、注目文節まで確定、`insert` 確定（H-31・H-34）、数字欄（`.numberPad` ほか。H-35）。欄ごとの標準キーボードの自動選択は iOS の挙動で対応不可（H-33・H-35）。
2026-10-22 の実機確認で問題なし: クリック音（互換モード）・触覚の設定値と実際の動作の一致（H-30。2026-10-23 にも確認）、iOS の `capabilities` / `get_key_table` / `set_environment` / メモリ警告の連携（「モバイル向けコア API」）。詳細は `docs/ios-device-checklist.md` §2。

## モバイル向けコア API（2026-10-14、決定は decisions.md H-16）

- 実装済み: LLM だけの解放/再読み込み（`unload_model` / `reload_model`、メモリ逼迫 critical・メモリ上限不足での自動解放、normal から 30 秒後の自動再読み込み）、`get_key_table`、D-4（`initialize.capabilities`・`set_environment.memory_budget_mb`・メモリ上限に従うプロファイル判定）
- iOS（Swift）側の追従は済み（起動時の `capabilities`、`get_key_table`、`set_environment`・メモリ警告による `unload_model` 連携。2026-10-22 に実機で問題なし。`KanaKeyTable.swift` の複製表はフォールバックとして残る）
- 未完了: 実機でのメモリ上限の閾値（150/1024/2048MB）の見直し（報告待ち。checklist §5.2）。再読み込みの待ち時間は H-26 のとおり（保持 10 秒、通常に戻ったら即時の再読み込み。合計約 10〜12 秒）。「30 秒」はコア側の自動再読み込み（normal から 30 秒後）の値

## 絵文字・顔文字の読みからの候補（2026-10-14、決定は decisions.md H-21）

- 実装済み: Rewriter `EmojiRewriter`（`core/rewriter/src/emoji.rs`）、表 `config/emoji.tsv`（`include_str!` 同梱。絵文字 413 読み・顔文字 101 読み）、設定 `rewriter.emoji` / `rewriter.kaomoji`（既定 true・detail・both）
- 実機での見え方は 2026-10-23 に確認済み（問題なし。H-44）
- 未完了: iOS 側の設定 UI 追従（`IOSSettings.swift`）

## 曖昧入力 M1（2026-10-15、決定は decisions.md H-24）

- 実装済み: 新クレート `nagi-fuzzy`（QWERTY 隣接表、置換・脱落・挿入・転置・濁点/小書き・同じ行内の隣、辞書の trie による枝刈り付き探索）、`CandidateSource::Fuzzy`、`Pipeline` / エンジンへの統合（入力中の候補・Space 変換の「もしかして」候補）、設定 `input.fuzzy.{enabled,strength,max_candidates,kinds}`（既定オフ）、評価 `nagi-fuzzy-eval`（正解率 約 40%、クリーン入力の誤訂正 0%、展開 p50 1.6ms）
- 未完了: Swift 側（iOS の設定 UI は汎用フォームに自動で出る想定。候補の「もしかして」ラベルの追従）、実機での確認（2026-10-23 に実施。「もしかして」は出る。余分な候補は調整余地あり。H-44）、M2（タッチ座標・実際の打鍵列）、M3（LLM 再採点）、補正後の読みを候補に持たせる表示

## 曖昧入力 M2（2026-10-15、決定は decisions.md H-25）

- 実装済み: Composer が実際の打鍵列（`Stroke`）を保持（BS・G-49 巻き戻し・引き継ぎ・カーソル移動・部分確定に追従）、`set_layout_geometry`（キー矩形から隣接を導出）、`insert_reading` の任意の `touch` / `flick`（`InsertReadingTouchParams`）、座標つきのガウス尤度の置換コスト、`CandidateView.reading`（補正後の読み。選ぶとその読みで確定・学習）、設定 `input.fuzzy.use_touch_coords`（既定 true・detail・ios）、評価 `nagi-fuzzy-eval` に座標ノイズモデル（M1 比で上位 5 件の正解率 +9〜+23pt、クリーン入力の誤訂正 0〜0.13%）
- Swift 側は実装済み（コミット d08893f。geometry・touch / flick の送信、「もしかして: ○○」表示、テスト追従、生成 config で `[input.fuzzy] enabled = true`）
- 未完了: CI での Swift ビルド・テストの確認、実機での確認（矩形の座標系、タッチ位置。候補バーの見え方は 2026-10-23 に確認、H-44）、M3（LLM 再採点。下記 F0〜F2 で実装・計測したが効果が出ていない）

## 曖昧入力 F0〜F2（2026-11-03、決定は decisions.md H-81、計画は plan-fuzzy-and-glide.md §1）

- 実装済み: F0 評価基盤（`nagi-fuzzy-eval` に 12 キーのフリック方向の誤り・`--rescore`（再採点・スコア式の比較・自動採用の閾値スイープ）。部品は `nagi_server::fuzzy_eval`、単体テストは `server/tests/fuzzy_eval.rs`）、F1 文脈つきの再採点（`ReadingScorer` + `FuzzyEngine::suggest_with`。設定 `input.fuzzy.rescore`、既定 false）、F2 高確信時の自動採用（`start_converting_fuzzy_auto`。設定 `input.fuzzy.auto_apply` / `auto_apply_margin`、既定 false）。プロトコルの変更なし
- 計測結果（サンドボックスの CPU・small）: 再採点は 1 位の正解率を下げた（約 37% → 約 31%）、レイテンシは p50 約 100ms で同期予算 150ms に p95 が収まらない、自動採用は閾値を上げても正解率が約 6 割で頭打ち。既定オフのまま
- 未完了: スコア式の見直し（zenz に読みを生成させる方式の調査。azooKey `ZenzaiTypoCandidateGenerator` の入力書式は未確認）、実機での計測、設定画面（レジストリ）への項目追加、`cargo xtask check-types`（この環境に typeshare が無く未実行。プロトコルは未変更）

## 曖昧入力: 連続マージン・誤り辞書・評価の拡張（2026-11-11、決定は decisions.md H-88）

- 実装済み: 成立する読み（Covered）への一律 5 倍ペナルティを、操作種別・編集コスト・読みの長さによるマージンに置き換え（Covered の上位 5 件の正解率 +4〜+15pt、クリーン文節の誤表示 0.13%）、誤り辞書（同梱 76 件 + `<user-dir>/misspellings.tsv`、設定 `input.fuzzy.misspellings`）、`nagi-fuzzy-eval` のクラス別内訳・音韻ノイズ・`--tsv`・`--dump-rows`・`--no-time-limit`・`--legacy-penalty`
- 未完了: 実機での誤表示の確認（特に iOS の固定表示。H-73）、実際の誤りの分布での再較正（音韻ノイズの重みは仮）、かな n-gram LM・単語頻度較正・遡及再評価（H-88 の「未着手」）、`cargo xtask check-types`（typeshare が無く未実行）

## 曖昧入力: H-88 の未着手項目の実施（2026-11-11、決定は decisions.md H-89）

- 実装済み: かな n-gram LM と `cargo xtask build-kana-lm`（判定には未使用）、読みの周辺コスト API（判定には未使用）、強度のマージン反映（弱 1.5 / 中 1.0 / 強 0.8）、採用/却下の個人化（`fuzzy_stats.json`・`get_fuzzy_stats`・`input.fuzzy.personalize`）、抑制語（`suppressed.tsv`・3 メソッド）、確定後の遡及再評価（`input.fuzzy.retro_review`・`retro_review` 通知・`accept_retro_review`。既定オフ）、`nagi-fuzzy-eval` の `--retro` と再採点の式の比較の拡張
- 結論: LLM 再採点は式を変えても辞書のみを上回らず既定オフのまま。かな LM・周辺確率も上乗せ無し
- 未完了: フロント側の UI（強度設定・補正の振り返り・抑制語の登録・遡及再評価の置換。**抑制語管理 UI は Windows 0.1.26 / H-138 で、`retro_review` 表示・置換は Windows 0.1.30 / H-148 で実装済み〈要実機確認〉**）、実機での誤表示の確認、個人化の定数の検証、実誤りデータでの再較正

## リリース・機能追加記録（2026-11-23〜12-15、H-143〜H-156）

- **スタイルモデル取得・Phase 6 GPU オフロード設定接続（H-156、`619611d`、2026-12-15）**: `cargo xtask fetch-style-model [--preset standard|light]`（Qwen2.5-1.5B/0.5B-Instruct GGUF の SHA-256 検証付き取得）および `[conversion] gpu_layers` / `[style] gpu_layers`（0〜999）を `setup.rs`・`LlamaStyleBackend` へ接続（プロトコル変更なし）
- **Phase 4 スタイル変換用 GGUF モデル選定・実測比較（H-155、`a59cab3`、`docs/style-model-eval.md`、2026-12-15）**: `core/infer/examples/style_bench.rs`（`LlamaStyleBackend`、CPU、release、5 タスク）で 4 モデルを比較し、デスクトップ標準推奨を `Qwen2.5-1.5B-Instruct`（Apache-2.0、1.04 GiB、Warm 平均 984 ms・形式遵守 5/5）、軽量推奨を `Qwen2.5-0.5B-Instruct`（Apache-2.0、468.6 MiB、Warm 平均 424 ms・形式遵守 5/5）に選定（`Sarashina2.2-0.5B/1B-Instruct` は形式遵守 2/5・0/5 のため不採用）
- **iOS Discord 未確定文字列残留の修正と診断ログ強化（H-154、`d9f7f19`・`ccb260b`、2026-12-15）**: `HostCompositionApplier.swift` に純粋関数 `HostDivergence.evaluate` を追加し、`textDidChange` とキー処理直前（`send()`）で `discardIfDiverged` により入力欄が空（`hasText == false`）と確認できた場合のみホストへ書かずに applier・コア（`focusOut`/`focusIn`）・表示状態を破棄（`pending`・自己操作後 0.4 秒以内・`hasText != false` では絶対に破棄しない。Build 86 の長文消失回帰を `ccb260b` で修正＋回帰テスト追加）。`DiagLog` に `logSnapshot`・`textDidChange called` を追加
- **QWERTY フリック誤爆の誤字訂正（H-153、`3fbee1f`・`8112e48`・`e26679e`・`c0ad076`、2026-12-15）**: `SetLayoutGeometryParams::flick_letter_map`（`flick:<dir>:<letter>` 規約、プロトコル型無変更）＋`Composer::flick_recovered_reading`＋`core/engine` `flick_digit_fuzzy_items`＋`core/english` `flick_map` により、iOS の任意カスタムレイアウトのフリック割り当て（数字・記号問わず）を動的に復元（`flick:*` 無し時は既定 `1→q..0→p` フォールバック）。iOS/Android の `EnglishWord.current` も追従
- **モバイル候補の段階的拡充・末尾 5 表記保証・次語候補の × 破棄ボタン（H-151、`954626f`、2026-12-15）**: `partial_suggestions` 時の読み全体上限 12→30 件、既定 `convert.suggest_max` 120→200 件、接頭辞長別上限（30/10/8/6）と各接頭辞での前方一致予測混合を実装。`form_candidates`（`FORM_CANDIDATES_MAX = 5`）に半角カタカナを加え Converting・Composing 末尾へ 5 表記を保証。`TouchAction::Cancel` を `Direct`＋次語候補表示中で `consumed = true` に拡張し、iOS / Android 候補バー右端へ `×` ボタンを追加（`ios-test`・`android-check`・TestFlight ビルド 86 通過、実機確認待ち）
- **macOS 設定画面 第 2 波（H-152、`30cf061`、2026-12-15）**: `EngineSupervisor.swift` へキー割当 6 種・ユーザー辞書 5 種・学習統計/抑制語 4 種・バックアップ 2 種の RPC ラッパーを追加し、状態モデル 3 種（`KeymapSettingsState` / `UserDictSettingsState` / `LearningSettingsState`）＋XCTest と 4 タブ（一般・キー割当・ユーザー辞書・学習と抑制語）の `TabView` 設定画面（680×560、一般タブから iOS 専用設定を除外）を実装（`macos-frontend.yml` ビルド・テスト通過、実機確認待ち）

- **コア未完了 5 項目（H-150、2026-12-14）**: (1) Mozc `segmenter.def` を `nagi-dict.bin` version 3（セクション 11、約 10.8KB）へ取り込み（`908f8da`）、(2) D-5 排他ロック完全化（`userdict_tools` / `suppress` / `backup_tools` / `english_words` に `FlushLock` 適用・`NagiFileLock.swift` コメント整合、`fa23f1f`・`22fc6a8`）、(3) 手動シークレットモード `Action::ToggleSecret`（`2e3efc4`・`22fc6a8`）、(4) `nagi-eval --beam` / `--beam-width`（`2e3efc4`）、(5) Phase 4 スタイル変換 `StyleAction` コア基盤（`c404636`、モデル選定・実生成比較はその後 H-155 / `a59cab3` で完了）
- macOS **0.1.31**（`5c7b1df`、2026-11-25、要実機確認）: 右⌘単独タップでひらがなモード（H-143）、アプリごとの入力モード記憶の永続化（`app_modes.tsv`、H-144）、変換した文節の読み表示（`input.show_reading`、既定 OFF、H-145）、`uninstall.sh` 配布
- Windows **0.1.30**（`8d970dd`、2026-11-23、**2026-12-14 に `windows-promote.yml` で公開版へ昇格済み**、要実機確認）: 設定のバックアップ/移行・`retro_review` 表示と置換・拡張入力モード宣言と同期・`set_session_context` による secure input 学習順位抑止（H-148）。`THIRD_PARTY_LICENSES_WINDOWS.md` 再生成済み（`4f54e41`）
- **英字入力支援（H-146、`85cb557` で `main` に取り込み済み、要実機確認）**: コア `english_suggest` / `english_commit`（`nagi_english::assist`）、iOS / Android 英字レイアウトでの予測候補・スペル訂正・自動修正（既定 ON）、デスクトップの `literal_correction`（既定 OFF）
- **Phase 0 完了（H-149、2026-12-14）**: システム辞書は Mozc OSS 辞書、既定変換モデルは `zenz-v3.1-small` で確定。G-11〜G-51 は 2026-12-14 にユーザー承認済み（`G-5` の `segmenter.def` も H-150 で対応済み）

## リリース記録（2026-12-14 更新、曖昧入力 H-88・H-89〜H-150 を含む）

- macOS **0.1.10**: Release `macos-v0.1.10` を公開済み（`macos-release` run 13、コミット d424d6a）
- iOS: TestFlight に**ビルド番号 87**（`b5fd684`、`llama=true`、H-146・H-151・H-153 動的フリックマップ・H-154 長文誤破棄修正含む、2026-12-15）を送信済み（前回はビルド番号 86 / `36482be`）
- Android **0.1.7**: **2026-12-14 に最新 `main`（`157f812`）へタグ `android-v0.1.7` を push し、GitHub Release を公開済み**（`android-apk.yml` で APK 作成・配布、`web/` の `latest.json` 更新。実機確認は未了）
- Windows: 公開版（prerelease ではない）として配布中・自動更新に対応（`windows-release` は手動実行。0.1.17 まで実機で確認、2026-11-21。0.1.17 は `windows-promote.yml` で公開版に切替、H-113。0.1.24・0.1.26〜0.1.28 を実機確認〈2026-11-22〉。**0.1.30（`8d970dd`、H-148）は 2026-12-14 に `windows-promote.yml` で公開版へ昇格済み**、0.1.29〜0.1.30 の新機能は実機確認待ち）
- 実機確認の項目: iOS は `docs/ios-device-checklist.md` §5.8〜§5.10、macOS/Windows は `docs/real-hardware-checklist.md` §9
