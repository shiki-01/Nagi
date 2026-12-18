<script lang="ts">
  import Meta from '$lib/components/Meta.svelte'
  import CodeExample from '$lib/components/site/CodeExample.svelte'
  import TableWrap from '$lib/components/site/TableWrap.svelte'
  import { ISSUES_URL, PRIVACY_PATH, RELEASES_URL, REPO_URL } from '$lib/site'

  const reportTemplate = `### 環境
- OS とバージョン: （例: Windows 11 24H2 x64 / macOS 15 / iOS 18 / Android 14 / Ubuntu 24.04 + Fcitx5）
- Nagi のバージョン・ビルド番号: （例: windows-v0.1.30 / macos-v0.1.31 / TestFlight #92 / android-v0.1.7）
- 変換モデル: （例: zenz-v3.1-small / zenz-v3.1-xsmall / 辞書のみ）
- 発生したアプリ: （例: メモ帳 / Safari / Discord / VS Code）

### 起きたこと
（何が起きたか）

### 再現手順
1.
2.
3.

### 期待した動作
（本来どうなってほしかったか）

### 診断出力・ログ（任意）
※ 公開前に個人情報や入力内容が含まれていないか確認してください。`
</script>

<Meta
  title="外部テストについて"
  path="/beta"
  description="Nagi 公開ベータ・外部テストの案内。対象 OS と現在の状態、既知の制限、標準 IME への戻し方、診断出力の取り方、不具合報告テンプレート。"
/>

<main class="doc">
  <header class="doc-head">
    <p class="eyebrow">外部テスト</p>
    <h1>外部テストについて</h1>
    <p class="lead">
      Nagi は現在、公開ベータとして各 OS 向けに配布・検証を進めています。対象 OS の状態、既知の制限、標準 IME への戻し方、診断出力の取り方と不具合報告の手順をまとめます（2026年12月18日時点）。
    </p>
  </header>

  <div class="layout">
    <nav class="toc" aria-label="このページの目次">
      <p class="toc-title">目次</p>
      <ul>
        <li><a href="#targets">対象 OS と現在の状態</a></li>
        <li><a href="#limits">既知の制限</a></li>
        <li><a href="#recovery">標準 IME への戻し方（復旧手順）</a></li>
        <li><a href="#diag">診断出力の取り方</a></li>
        <li><a href="#report">不具合報告の方法とテンプレート</a></li>
      </ul>
    </nav>

    <div class="prose">
      <section aria-labelledby="targets">
        <h2 id="targets">対象 OS と現在の状態</h2>
        <p>
          実機確認が済んでいない機能や環境を含みます。日常利用の前に、下の「既知の制限」と「標準 IME への戻し方」をあわせて確認してください。
        </p>
        <TableWrap label="対象 OS と現在の状態">
          <table>
            <thead>
              <tr>
                <th>OS</th>
                <th>版・ビルド</th>
                <th>状態</th>
                <th>実機確認・補足</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>Windows</td>
                <td><code>0.1.30</code>（公開版）</td>
                <td>配布中（自動更新対応）</td>
                <td>
                  0.1.16〜0.1.28 の主要機能は実機確認済み。0.1.29〜0.1.30 の新機能、ARM64、32bit（WoW64）、ARM64X は実機未確認。未署名配布のため SmartScreen 警告が出ます。
                </td>
              </tr>
              <tr>
                <td>macOS</td>
                <td><code>0.1.31</code>（最新タグ） / <code>0.1.10</code>（署名・公証済みリリース）</td>
                <td>配布中（要実機確認）</td>
                <td>
                  0.1.31 の変更および設定画面第 2 波は CI のビルド・テスト通過済み、実機未確認です。
                </td>
              </tr>
              <tr>
                <td>iOS</td>
                <td>TestFlight <code>1.0.0 (92)</code></td>
                <td>外部テスト中（<a href="https://testflight.apple.com/join/SteBd7Vz" rel="noopener">参加リンク</a>）</td>
                <td>
                  主要な入力・変換機能およびフルアクセス OFF での同梱辞書変換は実機確認済み。曖昧入力等の一部機能は実機確認待ち。スタイル変換の実行 UI は未実装です。
                </td>
              </tr>
              <tr>
                <td>Android</td>
                <td><code>0.1.7</code>（<code>android-v0.1.7</code>）</td>
                <td>APK 配布中・検証協力募集</td>
                <td>全体が実機未確認です。実機での動作報告をお待ちしています。</td>
              </tr>
              <tr>
                <td>Linux</td>
                <td>Fcitx5 版（ソースビルド）</td>
                <td>検証中</td>
                <td>
                  CI での実リンク・ステージングまで通過済み。実機（Fcitx5 環境）での導入・入力は未確認です。手順は
                  <a href={REPO_URL + '/blob/main/frontend-linux/README.md'} rel="noopener">frontend-linux/README.md</a>。
                </td>
              </tr>
            </tbody>
          </table>
        </TableWrap>
        <p class="note">
          配布物は <a href={RELEASES_URL} rel="noopener">GitHub Releases</a> と<a href="/#download">トップページのダウンロード</a>から入手できます。
        </p>
      </section>

      <section aria-labelledby="limits">
        <h2 id="limits">既知の制限</h2>
        <ul>
          <li>
            <strong>Windows</strong>:
            Authenticode 署名なしで配布しているため、導入時に SmartScreen 警告が出ます（<a href="/code-signing">コード署名ポリシー</a>）。ARM64 版・32bit（WoW64）・ARM64X は実機未確認です。Windows の言語設定画面にある「オプション」ボタン（<code>ITfFnConfigure</code>）は現在表示されないため、設定はタスクバーの入力インジケーター右クリックまたはスタートメニューの「Nagi 設定」から開いてください。
          </li>
          <li>
            <strong>macOS</strong>:
            0.1.31（右⌘単独タップ・アプリ別モード記憶・文節の読み表示・<code>uninstall.sh</code>）および設定画面第 2 波は実機未確認です。
          </li>
          <li>
            <strong>iOS</strong>:
            外付けキーボードは iOS のサードパーティキーボード拡張の仕組み上、対象外です。スタイル変換の実行 UI は未実装です。他社キーボードとの併用時に iOS 側が別のキーボードへ切り替えることがあります。また、TestFlight 配布期間中は不具合調査のため診断ログが既定でオンになっており、入力途中の文字列が含まれる場合があります（端末内のみ保存・自動送信なし・パスワード欄は除外。<a href={PRIVACY_PATH + '#diag'}>プライバシーポリシー第 7 節</a>）。
          </li>
          <li>
            <strong>Android</strong>:
            全体が実機未確認です。カスタムキーボードレイアウトの見た目の細かい指定やツールバーには未対応です。
          </li>
          <li>
            <strong>Linux（Fcitx5）</strong>:
            配布パッケージは未作成で、ソースからのビルドが必要です。実機（Fcitx5 環境）での動作は未確認です。
          </li>
        </ul>
      </section>

      <section aria-labelledby="recovery">
        <h2 id="recovery">標準 IME への戻し方（復旧手順）</h2>
        <p>入力が不安定になったときや、いったん元の日本語入力へ戻したいときは、OS ごとに次の手順で切り替え・削除できます。</p>

        <h3>Windows</h3>
        <ol>
          <li><code>Win+Space</code>（またはタスクバー右下の入力インジケーター）で「Microsoft IME」に切り替えます。</li>
          <li>
            アンインストールする場合は、設定 &gt; アプリ &gt; インストールされているアプリ から「Nagi（日本語入力）」を削除します（設定・学習データ・ユーザー辞書は既定で残ります）。
          </li>
        </ol>

        <h3>macOS</h3>
        <ol>
          <li>メニューバーの入力メニュー（または <code>Ctrl+Space</code> 等）から標準の「日本語」へ切り替えます。</li>
          <li>
            アンインストールする場合は、ターミナルで次のコマンドを実行し、ログアウト後に再ログインしてください（設定・学習データも消す場合は末尾に <code>-s -- --purge</code> を付けます）。
          </li>
        </ol>
        <CodeExample code="curl -fsSL https://nagi.shiki-01.com/uninstall.sh | sh" />

        <h3>iOS</h3>
        <ol>
          <li>入力画面で 🌐 キーを押して標準の「日本語」キーボードへ戻します。</li>
          <li>一覧から外す場合は、設定 &gt; 一般 &gt; キーボード &gt; キーボード で「Nagi」を削除してください。</li>
        </ol>

        <h3>Android</h3>
        <ol>
          <li>入力中の画面右下のキーボード切替アイコンから標準キーボード（Gboard 等）へ戻します。</li>
          <li>無効化する場合は、設定 &gt; システム &gt; 言語と入力 &gt; 画面キーボード から「Nagi」をオフにします。</li>
        </ol>

        <h3>Linux（Fcitx5）</h3>
        <ol>
          <li><code>fcitx5-configtool</code> の「入力メソッド」から Nagi を外し、元の入力メソッド（Mozc 等）を有効にします。</li>
          <li><code>fcitx5 -rd</code> を実行して再読み込みします。</li>
        </ol>
      </section>

      <section aria-labelledby="diag">
        <h2 id="diag">診断出力の取り方</h2>
        <p>不具合を報告する際、次の方法で状態や診断出力を取得できます。</p>
        <ul>
          <li>
            <strong>Windows</strong>:
            設定画面（タスクバーの「あ / A」右クリック →「設定…」）の「動作確認」ページで「すべて確認」を押し、「レポートをコピー」または「レポートを保存」を使います。コマンドラインからは <code>nagi-settings.exe --diag</code> で同じ診断を実行できます（レポートに入力内容は含まれません）。ログは <code>%LOCALAPPDATA%\Nagi\logs\</code> にあります。
          </li>
          <li>
            <strong>macOS</strong>:
            メニューバーの入力メニューから状態表示を確認できます。<code>imserver</code> を端末から起動して標準エラー出力を確認することもできます。
          </li>
          <li>
            <strong>iOS</strong>:
            Nagi ホストアプリの「入力テスト」タブから診断ログをコピーできます。<strong>TestFlight 版の診断ログには不具合再現のため入力途中の文字列が含まれることがあるため、貼り付ける前に内容を確認し、個人情報や秘匿情報に当たる部分を削除してください。</strong>
          </li>
          <li>
            <strong>Android</strong>:
            端末の機種・Android バージョン・Nagi のバージョンと再現手順をお知らせください（可能であれば <code>adb logcat</code> の関連箇所）。
          </li>
          <li>
            <strong>Linux（Fcitx5）</strong>:
            端末から <code>fcitx5 -rd</code> を起動した際の出力、<code>pgrep -a nagi-linux-bridge</code>、<code>NAGI_IMSERVER</code> の設定状況を確認してください。
          </li>
        </ul>
      </section>

      <section aria-labelledby="report">
        <h2 id="report">不具合報告の方法とテンプレート</h2>
        <p>
          不具合・動作報告・実機検証の結果は <a href={ISSUES_URL} rel="noopener">GitHub Issues</a> へお寄せください（iOS の TestFlight テスターは TestFlight のスクリーンショット送信・フィードバックも利用できます）。
          下のテンプレートをコピーしてお使いください。
        </p>
        <CodeExample code={reportTemplate} />
        <p class="note">
          入力した文章や個人情報は Issues に書き込まないでください。プライバシーの取り扱いは<a href={PRIVACY_PATH}>プライバシーポリシー</a>に記載しています。
        </p>
      </section>
    </div>
  </div>
</main>

<style>
  .layout {
    display: grid;
    gap: 8px 72px;
  }
  @media (min-width: 960px) {
    .layout {
      grid-template-columns: 220px minmax(0, 1fr);
    }
    .toc {
      position: sticky;
      top: 84px;
      align-self: start;
    }
  }
  .toc {
    padding-top: 40px;
    font-size: 0.875rem;
  }
  .toc-title {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 0.75rem;
    letter-spacing: 0.08em;
  }
  .toc ul {
    list-style: none;
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--line);
  }
  .toc li {
    border-bottom: 1px solid var(--line);
  }
  .toc a {
    display: block;
    padding: 9px 0;
    color: var(--fg);
    text-decoration: none;
    line-height: 1.5;
  }
  .toc a:hover {
    color: var(--accent);
  }
  .prose :global(section:first-child h2) {
    margin-top: 40px;
  }
  .prose :global(.example) {
    margin: 14px 0;
  }
</style>
