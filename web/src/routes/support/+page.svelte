<script lang="ts">
  import Meta from '$lib/components/Meta.svelte'
  import { ISSUES_URL, REPO_URL } from '$lib/site'

  // 手動取得用のモデル一覧。URL・ファイル名・SHA-256 の正は core/datafetch/src/model.rs
  const MODELS = [
    {
      group: '変換モデル',
      name: 'zenz-v3.1-small（標準・推奨）',
      size: '約 70 MB',
      license: 'CC BY-SA 4.0',
      file: 'zenz-v3.1-small-Q5_K_M.gguf',
      download:
        'https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf/resolve/ddf6e44b2e05ab7ea9a3e31559c5e7948761365c/ggml-model-Q5_K_M.gguf',
      page: 'https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf',
      sha256: '4de930c06bef8c263aa1aa40684af206db4ce1b96375b3b8ed0ea508e0b14f6c'
    },
    {
      group: '変換モデル',
      name: 'zenz-v3.1-xsmall（軽量）',
      size: '約 20 MB',
      license: 'CC BY-SA 4.0',
      file: 'zenz-v3.1-xsmall-Q5_K_M.gguf',
      download:
        'https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf/resolve/5c0c4db8c8cc66a6ef01520475bebd56b41f6236/ggml-model-Q5_K_M.gguf',
      page: 'https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf',
      sha256: '189638370c43292fd54ba5e83854b24887ddd57e8914e19095514e663f60c7f5'
    },
    {
      group: 'スタイル変換モデル',
      name: 'Qwen2.5-1.5B-Instruct（標準）',
      size: '約 1.04 GB',
      license: 'Apache-2.0',
      file: 'qwen2.5-1.5b-instruct-q4_k_m.gguf',
      download:
        'https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf',
      page: 'https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF',
      sha256: '6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e'
    },
    {
      group: 'スタイル変換モデル',
      name: 'Qwen2.5-0.5B-Instruct（軽量）',
      size: '約 469 MB',
      license: 'Apache-2.0',
      file: 'qwen2.5-0.5b-instruct-q4_k_m.gguf',
      download:
        'https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf',
      page: 'https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF',
      sha256: '74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db'
    }
  ]
</script>

<Meta
  title="サポート"
  path="/support"
  description="Nagi のサポートページ。キーボードの追加方法、フルアクセスの設定、辞書・モデルの取り込みとダウンロード、変換が遅い・出ないときの対処、学習データの削除、レイアウトの取り込みについて。"
/>

<main class="doc">
  <header class="doc-head">
    <p class="eyebrow">サポート</p>
    <h1>使い方と、困ったとき</h1>
    <p class="lead">
      Nagi（主に iOS 版）の使い方とよくある質問です。現在は TestFlight で外部テスト準備中（Beta App Review 申請済み）の開発版で、画面や手順が変わることがあります。
      各 OS の入手方法は<a href="/#download">ダウンロード</a>、既知の制限や復旧手順・不具合報告テンプレートは<a href="/beta">外部テストについて</a>をご覧ください。
    </p>
  </header>

  <div class="layout">
    <nav class="toc" aria-label="このページの目次">
      <p class="toc-title">目次</p>
      <ul>
        <li><a href="#add">キーボードを追加するには</a></li>
        <li><a href="#fullaccess">フルアクセスを許可するには</a></li>
        <li><a href="#data">辞書・モデルを取り込むには</a></li>
        <li><a href="#models">モデルのダウンロード（手動取得）</a></li>
        <li><a href="#slow">変換が遅い・候補が出ないとき</a></li>
        <li><a href="#delete">学習データを削除するには</a></li>
        <li><a href="#layout">キーボードのレイアウトを取り込むには</a></li>
        <li><a href="#contact">お問い合わせ</a></li>
      </ul>
    </nav>

    <div class="prose">

      <section aria-labelledby="add">
        <h2 id="add">キーボードを追加するには</h2>
        <ol>
          <li>iPhone の「設定」アプリで、一般 &gt; キーボード &gt; キーボード &gt; 新しいキーボードを追加 を開きます。</li>
          <li>一覧から「Nagi」を選びます。</li>
          <li>文字を入力できる画面で 🌐 キーを押し、「Nagi」に切り替えます。</li>
        </ol>
        <p>
          Nagi アプリのホームにも、同じ手順の案内（初回起動時に表示。ホームの「セットアップの案内を表示」からいつでも開けます）と、
          追加できているかの確認表示があります。追加後に一度キーボードを表示してからアプリに戻ると、確認が「OK」になります。
        </p>
      </section>

      <section aria-labelledby="fullaccess">
        <h2 id="fullaccess">フルアクセスを許可するには（何に使いますか）</h2>
        <ol>
          <li>設定 &gt; 一般 &gt; キーボード &gt; キーボード &gt; Nagi を開きます。</li>
          <li>「フルアクセスを許可」をオンにします。</li>
        </ol>
        <p>
          フルアクセスは、キーボードが<strong>本体アプリの保存した変換モデルや共有設定を App Group から読むため</strong>に使います。
          Nagi のキーボードは通信を行わず、入力内容を外部へ送信しません（<a href="/privacy">プライバシーポリシー</a>）。
        </p>
        <p>
          フルアクセスを許可しない場合でも、<strong>アプリに同梱されたシステム辞書で漢字変換できます</strong>（2026年12月16日実機確認済み）。
          ニューラル変換モデルや共有領域の設定・ユーザー辞書を使う場合にフルアクセスをオンにしてください。
        </p>
      </section>

      <section aria-labelledby="data">
        <h2 id="data">辞書・モデルを用意するには</h2>
        <p>
          iOS 版ではシステム辞書（Mozc OSS 辞書）をアプリに同梱しています。変換モデル（GGUF）は同梱しておらず、本体アプリからダウンロードまたは取り込みを行います（モデルが無くても辞書だけで変換できます）。
        </p>
        <ul>
          <li>
            <strong>辞書</strong>: 同梱の辞書でそのまま変換できます。共有領域へ配置する場合は、ホームタブの「データ」にある辞書配置の操作を使います。
          </li>
          <li>
            <strong>モデル</strong>: 本体アプリのダウンロードボタンから配布元（Hugging Face）より直接取得するか、「ファイル」アプリなどに置いた <code>.gguf</code> ファイルを「モデルをインポート」で選びます（コピーに数十秒かかることがあります）。
          </li>
          <li>
            「データ」タブで、辞書・モデルの有無、サイズ、使用中のモデルを確認できます。
          </li>
        </ul>
        <p>
          辞書とモデルの出典とライセンスは、アプリの About タブで確認できます。
        </p>
      </section>

      <section aria-labelledby="models">
        <h2 id="models">モデルのダウンロード（手動取得）</h2>
        <p>
          macOS・Windows・iOS・Android の本体アプリは、設定画面やホームからモデルを取得できます。ここでは手動で入手したい方向けに、
          配布元への直接リンクを載せます。ファイルは配布元（Hugging Face）から直接ダウンロードされ、Nagi は再配布しません。
          ダウンロードしたファイルは、データの置き場の <code>models</code> フォルダに、下の「配置先ファイル名」で置いてください。
          置いた後は <code>SHA-256</code> が一致するか確認できます。
        </p>
        <ul class="models">
          {#each MODELS as m (m.file)}
            <li class="model">
              <p class="model-name"><strong>{m.name}</strong> <span class="model-group">{m.group}</span></p>
              <p class="model-meta">サイズ: {m.size} / ライセンス: {m.license}</p>
              <p class="model-links">
                <a href={m.download} rel="noopener noreferrer" target="_blank">直接ダウンロード</a>
                <a href={m.page} rel="noopener noreferrer" target="_blank">配布ページ</a>
              </p>
              <dl class="model-detail">
                <dt>配置先ファイル名</dt>
                <dd><code>{m.file}</code></dd>
                <dt>SHA-256</dt>
                <dd><code class="hash">{m.sha256}</code></dd>
              </dl>
            </li>
          {/each}
        </ul>
        <p class="note">
          辞書（Mozc OSS 辞書）は複数のファイルから組み立てるため、アプリの取得機能をご利用ください。
          変換モデルは標準（small）と軽量（xsmall）のどちらか 1 つがあれば動きます。スタイル変換モデルは任意です。
        </p>
      </section>

      <section aria-labelledby="slow">
        <h2 id="slow">変換が遅い・候補が出ないとき</h2>
        <ul>
          <li>
            <strong>漢字に変換されない・モデルが効かない</strong>:
            同梱の辞書での変換はフルアクセスがオフでも動きます。変換モデルや設定の共有が効かない場合は、フルアクセスが許可されているか、モデルが配置されているかを確認してください（上の 2 項目）。
          </li>
          <li>
            <strong>候補が出るのに時間がかかる</strong>:
            モデル（LLM）による変換は、端末のメモリに余裕がないと使われず、辞書だけの変換になります。
            「データ」タブで「LLM が使える見込み」を確認できます。
            設定タブで、LLM の使用やプロファイルを軽い方へ変えると改善することがあります。
          </li>
          <li>
            <strong>キーボードが突然閉じる・切り替わる</strong>:
            iOS のキーボード拡張にはメモリの上限があり、超えると OS が終了させます。
            その場合は、モデルを小さいもの（xsmall）に替えるか、LLM を無効にしてください。
          </li>
          <li>
            <strong>部分変換（先頭の文節だけを選ぶ）で、残りの文字が二重に出る</strong>:
            以前の版にあった不具合で、現在の版では修正済みです。最新の版でも再現する場合は、下のお問い合わせでお知らせください。
          </li>
          <li>外付けキーボードでの入力は、キーボード拡張の仕組み上、対象外です（OS 標準の入力を使ってください）。</li>
        </ul>
      </section>

      <section aria-labelledby="delete">
        <h2 id="delete">学習データを削除するには</h2>
        <ol>
          <li>Nagi アプリの「設定」タブを開きます。</li>
          <li>「学習データをすべて削除」を選び、確認ダイアログで実行します。</li>
        </ol>
        <p>
          削除すると、以前の変換候補の順位は戻りません。学習データは端末内にのみあり、削除後は元に戻せません。
          パスワード欄などでは、もともと学習しません。アプリを削除すると、端末内の Nagi のデータはすべて消えます。
        </p>
      </section>

      <section aria-labelledby="layout">
        <h2 id="layout">キーボードのレイアウトを取り込むには</h2>
        <p>
          キーボードの配列は JSON で定義できます。<a href="/custom-keyboard">編集ページ</a>で作成して書き出したものを、
          本体アプリの「レイアウト」タブで取り込みます。
        </p>
        <ul>
          <li>JSON の貼り付け、またはファイルから取り込みます。不正な JSON のときは、理由が日本語で表示されます。</li>
          <li>
            <code>nagi://layout?data=…</code> 形式のリンクを Safari で開いても取り込めます。
          </li>
          <li>
            Android では、<a href="/custom-keyboard">編集ページ</a>の「アプリで開く」、または「リンクをコピー」「QR を表示」で、スマホの Nagi に直接渡せます
            （<code>https://nagi.shiki-01.com/layout#data=…</code> のリンクを開くと、確認画面のあとに取り込まれます）。
            Nagi が入っていない端末では、<a href="/layout">共有ページ</a>の案内が出ます。Android 版は<a href="{REPO_URL}/releases">配布ページ</a>の APK からインストールします。
          </li>
          <li>Android がまだ反映しない指定（見た目の細かい設定やツールバーなど）を含むレイアウトは、取り込みの確認画面にその一覧が出ます。</li>
          <li>
            取り込んだレイアウトは、設定タブの「かな」「英字」などの割り当てで選びます。反映は、キーボードを開き直したときです。
            不正なレイアウトは既定のものに戻ります。
          </li>
          <li>レイアウトは一覧から削除できます（割り当て中のものを消すと、既定に戻ります）。</li>
        </ul>
        <p class="note">この機能は開発中で、仕様や画面は変わることがあります。</p>
      </section>

      <section aria-labelledby="contact">
        <h2 id="contact">お問い合わせ</h2>
        <p>
          不具合のご報告やご質問は、GitHub の <a href={ISSUES_URL} rel="noopener">Issues</a>
          （<a href={REPO_URL} rel="noopener">{REPO_URL}</a>）にお寄せください。GitHub のアカウントが必要です。
        </p>
        <p>報告のときは、次の情報があると原因を調べやすくなります。</p>
        <ul>
          <li>端末の機種と iOS のバージョン、Nagi のバージョン（About タブ）</li>
          <li>何をしたら、どうなったか（再現手順）</li>
          <li>必要に応じて診断ログ（入力テストタブからコピーできます）</li>
        </ul>
        <p class="note">
          診断ログには、再現のために入力した文字列が含まれることがあります。公開の場に貼る前に内容を確認し、
          個人情報やパスワードに当たるものは削除してください。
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
    counter-reset: toc;
    border-top: 1px solid var(--line);
  }
  .toc li {
    counter-increment: toc;
    border-bottom: 1px solid var(--line);
  }
  .toc a {
    display: grid;
    grid-template-columns: 1.8em 1fr;
    padding: 9px 0;
    color: var(--fg);
    text-decoration: none;
    line-height: 1.5;
  }
  .toc a::before {
    content: counter(toc, decimal-leading-zero);
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    color: var(--muted);
    padding-top: 0.2em;
  }
  .toc a:hover {
    color: var(--accent);
  }
  .models {
    list-style: none;
    margin: 16px 0;
    padding: 0;
    display: grid;
    gap: 12px;
  }
  .model {
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .model p {
    margin: 0 0 6px;
  }
  .model-group {
    margin-left: 8px;
    color: var(--muted);
    font-size: 0.8125rem;
  }
  .model-meta {
    color: var(--muted);
    font-size: 0.875rem;
  }
  .model-links {
    display: flex;
    gap: 16px;
  }
  .model-detail {
    margin: 8px 0 0;
    font-size: 0.8125rem;
  }
  .model-detail dt {
    color: var(--muted);
  }
  .model-detail dd {
    margin: 0 0 6px;
  }
  .hash {
    word-break: break-all;
    user-select: all;
  }
  .prose :global(section:first-child h2) {
    margin-top: 40px;
  }
</style>
