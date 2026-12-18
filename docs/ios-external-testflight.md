# iOS TestFlight 外部テスト公開の手順（詳細版）

2026-12-16 時点。`docs/ios-release.md`（調査・文面の下書き）を、実際の操作順にまとめ直したもの。

> **状態（2026-12-18）**: Beta App Review 承認済み。外部グループ「Nagi IME 公開ベータ」でビルド 1.0.0 (92) を外部テスト中。パブリックリンク: https://testflight.apple.com/join/SteBd7Vz
App Store Connect の画面名・文言は変わるため、操作時に最新の画面で確認すること。

## 0. 公開に足りるか（判定）

**結論: 機能は足りている。外部テストに出す前に、下の「公開前に必ず済ませる 5 点」だけ片付ければ出せる。**

### 実装・検証の状況（足りているもの）

- 12 キー・フリック・変換・候補バー・部分変換・英字・QWERTY・予測・学習・ユーザー辞書・クリップボード履歴・設定画面は実機で動作確認済み（H-6〜H-33、フェーズ 2〜3 の描画、5.9 英字、5.10 Discord）
- ビルド・署名・アップロードは CI（`ios-testflight`）で自動化済み。ビルド #90 が TestFlight にある
- `PrivacyInfo.xcprivacy`・暗号化（`ITSAppUsesNonExemptEncryption=false`）・表示名 `Nagi`・iPhone 専用・ライセンス表示（NOTICE・依存一覧）は対応済み
- `/privacy`・`/support` は公開済み。内部テストは審査なしで既に回せている

### 公開前に必ず済ませる 5 点

| # | 内容 | 理由 | 所要 |
|---|---|---|---|
| 1 | ~~**フルアクセス OFF で漢字変換できるか実機確認**~~ 確認済み（2026-12-16、OFF でも動作）。（`ios-device-checklist.md` §5.6(a)） | 審査メモと `/privacy`・`/support` の文面（「許可しなくても変換できる / できない」）をこの結果で確定する。ガイドライン 4.4.1 に直結 | 5 分 |
| 2 | 審査メモ（§3.3）の `[...]` を確認結果で埋めて削除 | 確認していないことを断定で書かない | 10 分 |
| 3 | **フィードバック用メールアドレスと連絡先（名・姓・電話・メール）の用意** | Beta App Review 情報の必須欄。GitHub 以外の窓口が必要 | — |
| 4 | App Store Connect に TestFlight 用アプリ作成済みか、ビルドが「処理完了」しているか確認 | #90 が処理済みであること | 5 分 |
| 5 | 診断ログ（TestFlight は入力内容を含めて既定 ON、H-22）の開示がテスト内容の案内（§3.4）に入っていること | 外部の第三者に配るため。`/privacy` §7 とアプリの About に書いてあることを再確認 | 5 分 |

任意（出す前にやると安全）: PrivacyInfo の Mac での確認（§5.6(b)。メールが来ないことでも代替できる）、アイコンのダーク／ティント外観（§1.1）、メモリ警告時・パスワード欄の挙動。

### 審査（Beta App Review）で指摘されやすい点

- キーボード拡張が「フルアクセス無しでも機能する」こと（4.4.1）。#1 の結果で説明できるようにする
- アプリ内でモデルをダウンロードする（Hugging Face から）。**旧メモの「ネットワークアクセス無し」は誤りになった**ので、必ず §3.3 の新しい文面を使う。ネットワークを使うのはホストアプリだけで、キーボードは通信しない
- 診断ログ・クリップボード履歴の取り扱い（`/privacy` に記載済み）

## 1. 事前に Apple Developer / App Store Connect で確認するもの

- [ ] Apple Developer Program の有効期限内
- [ ] App ID が 2 つ（`com.shiki01.nagi`・`com.shiki01.nagi.keyboard`）と App Group `group.com.shiki01.nagi` が登録済み
- [ ] App Store Connect の「マイ App」に Nagi が作成済み（CI のアップロードが通っているので作成済みのはず）
- [ ] 契約（有料 App の契約は不要だが、利用規約への同意の更新が溜まっていないこと）
- [ ] CI の署名用シークレット（API キー・証明書・プロファイル）が有効

## 2. 外部テスト公開の手順（App Store Connect）

### 手順 1: 提出するビルドを決める

1. 最新の `main` で `gh workflow run ios-testflight.yml --ref main -f llama=true` を実行する（表示バージョンを付けたいときは先に `git tag ios-v0.1.0 && git push origin ios-v0.1.0`。外部テストは `0.x` でよい）
2. 完了後、App Store Connect → 対象アプリ → TestFlight → ビルド に出るまで待つ（処理に 5〜30 分）
3. 輸出コンプライアンスの質問が出ないことを確認する（`false` 設定済みなので出ない想定）。出たら「いいえ（独自・標準以外の暗号化を使っていない）」と答えず、**`docs/ios-release.md` §0.2 の根拠を読み直してから答える**
4. 「ビルドが無効」「Missing API declaration (ITMS-91053)」のメールが届いたら、PrivacyInfo の宣言を直して再ビルドする

### 手順 2: テスト情報（TestFlight → テスト情報）を記入する

左メニュー「テスト情報」（または TestFlight の「テスト情報」タブ）に次を入れる。

| 項目 | 入れる内容 |
|---|---|
| ベータ版 App の説明 | §3.1 の文面 |
| フィードバック用メールアドレス | **（自分で用意したメール）** |
| マーケティング URL | `https://nagi.shiki-01.com/` |
| プライバシーポリシー URL | `https://nagi.shiki-01.com/privacy` |
| 連絡先 名・姓・電話・メール | **（審査担当者が連絡する先）** |
| サインイン情報 | 「サインイン情報が必要」を**オフ**（アカウント無し） |
| レビューのメモ | §3.3 の英文（確認結果で `[...]` を埋めたもの） |
| 使用許諾契約 | 標準のままでよい |

### 手順 3: ビルドごとの「テスト内容」を書く

ビルドを開き「テスト内容（What to Test）」に §3.4 の文面を入れる。ビルドごとに必要（更新時は変更点を書く）。

### 手順 4: 外部グループを作る

1. TestFlight → 左の「外部テスト」の「+」→ グループ名（例: `Nagi 外部テスト`）
2. 「公開リンクを有効にする」を選ぶか、メールで招待するかを決める
   - 公開リンク: 人数上限（例: 20〜100 人）を設定できる。誰でも URL から参加できるので、上限と、必要なら条件（iOS のバージョン・デバイス）を設定する
   - メール招待: 確実に個人を絞れる。最大 10,000 人
3. 「ビルド」の「+」から手順 1 のビルドを追加する

### 手順 5: Beta App Review に提出する

1. グループにビルドを追加すると「審査に提出」の確認が出る。テスト情報の不足があればここで指摘される
2. 提出する。**各バージョンの最初の外部配布時にだけ**審査がある（以降の同バージョンのビルドは通常は審査なし）。審査は通常 24〜48 時間（要確認）
3. 却下されたら、Resolution Center のメッセージを読み、文面かコードを直して再提出する。よくある理由: 4.4.1（フルアクセス）、機能が試せない（審査員が辞書だけで評価できるか）

### 手順 6: 承認後

1. グループの公開リンクをコピーして配る（または招待メールが自動で送られる）
2. テスターは TestFlight アプリを入れ、リンクから Nagi を入れる。設定 → 一般 → キーボード → キーボード → 新しいキーボードを追加 → Nagi
3. ビルドの有効期間は **90 日**。期限切れ前に新しいビルドを上げる
4. フィードバックは TestFlight のスクリーンショット送信・メールで受ける。クラッシュは App Store Connect の「クラッシュ」に出る

## 3. 記入文面

### 3.1 ベータ版 App の説明

> 日本語入力キーボード Nagi のテスト版です。端末内で動くかな漢字変換（辞書と、任意でニューラルモデル）を試していただきます。入力内容は端末の外へ送信されません。

### 3.2 ホストアプリの審査対象の確認

審査員は次の手順で試せる。メモに書く。

1. 設定 → 一般 → キーボードで Nagi を追加し、🌐 で切り替える
2. アプリの「入力テスト」タブで入力欄を試す

### 3.3 レビューのメモ（英語。2026-12-16 版。ネットワーク利用を反映）

> `[...]` は §0 の #1 の結果で埋める。確認前は断定しない。

```
Nagi is a Japanese input method (custom keyboard extension). The app has no account, no ads and no analytics.

HOW TO ADD THE KEYBOARD
1. Open Settings > General > Keyboard > Keyboards > Add New Keyboard... and choose "Nagi".
2. Open any text field (e.g., Notes), tap the globe key, and select "Nagi". It starts in the Japanese 12-key flick layout (tap and flick the keys to type kana; candidates appear in the bar above the keys).
3. The host app also has an "Input test" tab with a text field, so you can try the keyboard without leaving the app.

FULL ACCESS ("Allow Full Access")
The keyboard requests Full Access. It is used only to read the dictionary and model files that the host app stores in the shared App Group container (group.com.shiki01.nagi), and to write small setup-status markers and settings there. The keyboard extension does not use the network and does not transmit anything the user types. Without Full Access the keyboard still works: it converts using the dictionary bundled with the app.

NETWORK USE (HOST APP ONLY)
The host app can optionally download conversion models (GGUF files) from Hugging Face when the user taps a download button. The download contains no user input. The keyboard extension never uses the network. Nothing typed by the user leaves the device.

DICTIONARY AND MODEL
- The system dictionary is bundled with the app. Conversion works with the dictionary alone: type "きょうはいいてんきですね" and tap a candidate. [CONFIRM: no extra setup needed beyond adding the keyboard.]
- The neural models are optional and are not bundled. Without a model the keyboard is fully functional in dictionary-only mode. You do not need to download a model to review the app.
- Licenses of the dictionary and models are shown in the host app: About > Licenses.

PASSWORD FIELDS
In password fields, the keyboard does not learn, does not read surrounding text, and does not log.

EXTERNAL KEYBOARDS
Hardware keyboards are not supported by third-party keyboard extensions; use the on-screen keyboard.
```

### 3.4 テスト内容（ビルドの「What to Test」。日本語）

```
Nagi（日本語キーボード）のテスト版です。

【キーボードの追加】
設定 > 一般 > キーボード > キーボード > 新しいキーボードを追加 > Nagi。文字入力できる画面で 🌐 を押して Nagi に切り替えます。アプリのホームにも手順があります。

【フルアクセス】
辞書・モデルを共有領域から読むために「フルアクセスを許可」をお願いしています。キーボードは通信せず、入力内容を外に送りません。許可しなくても、同梱の辞書で漢字変換できます。

【見てほしいこと】
・12 キー・フリックの入力しやすさ、変換候補の精度
・キーボードが突然閉じる・切り替わる（メモリ不足）
・入力した文字が消えたり二重になったりする
・Discord・LINE など、アプリごとの入力の癖

【データ】
辞書は同梱されています。変換モデルは同梱されていません。使う場合は、アプリのホームからダウンロードします（無くても辞書だけで動きます。ダウンロードは Wi-Fi 推奨、数十〜数百 MB）。

【診断ログについて】
テスト期間中は、不具合調査のため診断ログに入力内容が含まれます（端末内のみに保存され、自動では送信されません）。共有する前に内容を確認してください。パスワード欄は記録しません。詳しくは https://nagi.shiki-01.com/privacy をご覧ください。

【フィードバック】
スクリーンショットを撮ると TestFlight から送れます。
```

## 4. 公開後の運用

- 不具合の報告は TestFlight のフィードバック・メール・GitHub Issues
- 新しいビルドは `ios-testflight` を再実行し、「テスト内容」に変更点を書く
- 同じバージョンの 2 回目以降のビルドは通常、再審査なし。バージョン（`ios-vX.Y.Z`）を上げると再審査
- 90 日で失効するため、最低でも 2 か月に 1 回は新ビルドを出す

## 5. App Store 公開（参考。外部テストの後）

`ios-release.md` §3・§5 を参照。スクリーンショット（iPhone 6.9 インチ等）、説明文・キーワード、年齢区分、カテゴリ、著作権、サポート URL、モデル配布方針の最終決定（CC BY-SA の再配布可否）が必要。
