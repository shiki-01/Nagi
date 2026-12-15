# 実機確認・外部手続きの残り（一覧）

2026-12-16 時点（H-167・TestFlight ビルド #90・`android-v0.1.7` 基準）。詳細な手順・期待値は参照先を見る。確認したら参照先（と決定番号の節）に結果を書き、ここから消す。
旧版（2026-10-27）の iOS レイアウト系 No.1〜25 などは `ios-device-checklist.md` §3・§5 に集約した。

## iOS（TestFlight #90、`llama=true`）

参照: `ios-device-checklist.md`

| 項目 | 内容 | 場所 |
|---|---|---|
| 5.8 曖昧入力 H-88・H-89 | 濁点系の「もしかして」、誤表示 20 文で 0〜2 件、強さ 3 段階、誤り辞書、個人化、学習全削除、パスワード欄、`retro_review`、体感 | §5.8（5.8.1〜5.8.10） |
| 5.6 フルアクセス系 | (a) OFF で漢字変換できるか（4.4.1 直結）、(b) アーカイブの `PrivacyInfo.xcprivacy`（要 Mac）、(c) IPA サイズ、(d) 文面に「必須」の断定が無いか | §5.6 |
| 5.5 `sync_budget_ms` | 既定 30ms のままでよいか（体感 or Probe）。未決 | §5.5 |
| スタイル・レイアウト残り | `look` の反映とテーマ追従、`metrics`/`background`、背景画像 fill/fit/tile、上限超過の拒否文言、4 枚 768KB でメモリ増 12MB 以内 | §3（未チェック 5 行） |
| #90 新機能 | アプリ内 4 モデルのダウンロードボタンと配布リンク、速打ち音/触覚、`exp.reconvert`、詳細設定、フルアクセス OFF 表示 | H-163〜H-167、W4-A |
| 5.10.2 | `commit_method` の insert/mark 比較は確認済み | §5.10 |
| 旧 H-58〜H-75 系 | クリップボード履歴、候補バー（💡・展開ボタン・`ExpandToggle`）、`symbol_position`、日付候補（H-72）とタイムゾーン追従、最下段フリック案内 など | `decisions.md` 各節 |

確認済み（2026-12-15〜16）: 5.9 英字予測・スペル訂正（H-146）、5.10.1・3・4・5（H-151・H-153・H-154）、フェーズ 2〜3 の描画・spaceDrag・longPress・rules など。

## Android（`android-v0.1.7`、全体が実機未確認）

参照: `mobile-roadmap.md` M1/M2、`android-release.md`、`decisions.md` H-76・H-78・H-80・H-86・H-146・H-151・H-153・H-160

1. APK を入れて IME を有効化し、フリック・変換・文節操作・ユーザー辞書・学習を確認
2. スペースのスライドとカーソル加速（H-80）
3. H-151: 候補の段階的拡充・`suggest_max` 200・末尾 5 表記・次語 `×`
4. H-153: QWERTY 上段上フリックの数字誤爆訂正
5. H-146: 英字の予測・スペル訂正・自動修正
6. H-160: `set_layout_geometry`・グライド入力・スタイル変換インジケータ・`data_assets`
7. 4 モデルのダウンロードボタンと配布リンク（W4-A）
8. 旧版からの上書き更新（アップデート画面 → ダウンロード → インストール）。keystore 固定が前提

## Windows

参照: `windows-verification.md`、`real-hardware-checklist.md` §8〜§10。0.1.16〜0.1.17 は 2026-11-21 に実機確認済み。

1. まず `nagi-settings --diag`（H-116）で一括確認
2. H-125〜H-131: 起動不可ホストのログ、エンジン停止理由、`indicator_icon="mono"`、登録カテゴリ、WebView2 設定画面（ダーク・DPI・モニター間）
3. H-137〜H-142: キー割当 UI、ユーザー辞書・抑制語、サイドバー、診断の想定内ホスト
4. §9 曖昧入力（H-88・H-89）、§10 英字スペル訂正（H-146、既定 OFF）
5. H-72 日付・時刻とタイムゾーン、夏時間地域の `GetDynamicTimeZoneInformation`
6. F-4（H-166）: 32bit（i686）ホストの WoW64 登録・ARM64X 登録（型検査と CI のみ）
7. モデルのダウンロードボタン（設定 UI）
8. IS_PASSWORD（値 31）のパスワード欄での挙動

## macOS（実機確認待ち）

IMKit 0.1.31（H-143〜H-145: 右⌘単独タップ・アプリ別モード記憶・変換文節の読み表示・`uninstall.sh`）、設定画面第 2 波（H-152）、モデルのダウンロードボタン、`nagi-live-bench` の p95（M1 基準機、H-75）、`real-hardware-checklist.md` §9・§10。

## Linux Fcitx5（H-163）

CI（`Linux frontend #1`）の実リンク・ステージングまで通過。実機（Fcitx5 環境）でのインストール・入力は未確認。

## コア・複数 OS 共通

`real-hardware-checklist.md` §1〜§7: ライブ変換の品質と負荷、Ctrl+Backspace、reconvert、文全体 N-best、ed25519 テスト、標準 IME との照合とレイテンシ、実辞書・`--features llama` のテスト。
Phase 7（H-164・H-165）: 符号付きコスト辞書（v4）での変換品質、`rerank_bench`、`dict-expand` の実データ確認。

## 外部手続き

| 対象 | 状態 | 手順 |
|---|---|---|
| iOS: 提出前の修正（§0.1・0.2・0.4・0.5） | コード対応済み。ITMS-91053 メールが来ないことを最終確認 | `ios-release.md` §0 |
| iOS: `/privacy`・`/support` の公開 | 済み | `ios-release.md` §2.1 |
| iOS: 外部テスト公開の全手順 | 詳細版を作成 | `ios-external-testflight.md` |
| iOS: Beta App Review 情報の記入（フィードバック用メール、連絡先 名・電話・メール、プライバシー URL） | **未（App Store Connect。人間が入力）** | §2.2・§2.3（英文メモ） |
| iOS: 外部グループ作成 → ビルド追加 → Beta App Review 提出 → 公開リンク/招待 | **未** | §2.5 |
| iOS: App Store 提出（年齢区分・カテゴリ・著作権・スクリーンショット） | **未**。未決: CC BY-SA モデルの IPA/ODR 配布の可否、公開リンクか招待制か、人数上限 | §1・§3・§5 |
| Windows: SignPath Foundation 申請 → 承認後の SignPath 設定 → GitHub Secrets/Variables 登録 → `windows-release.yml` で試験署名 | **未** | `code-signing.md` |
| Android | 追加の外部手続きなし（keystore・`NAGI_UPDATE_SIGNING_KEY` は登録済み。keystore のバックアップ確認） | `android-release.md` §1 |

## 文書の食い違い（未解決）

- Windows IS_PASSWORD: `windows-verification.md` は未チェック、`real-hardware-checklist.md` §8.5b は定数一致のみ確認済み
- `keyboard-style-spec.md` §11 の見出しが「H-??」のまま（`decisions.md` H-65〜H-67 との照合が要る）
