<script lang="ts">
  import Meta from '$lib/components/Meta.svelte'
  import CodeExample from '$lib/components/site/CodeExample.svelte'
  import Minamo from '$lib/components/site/Minamo.svelte'
  import { accordion } from '$lib/motion'
  import { RELEASES_URL, REPO_URL } from '$lib/site'

  type OsId = 'windows' | 'macos' | 'ios' | 'android' | 'linux'

  // 閲覧端末の OS を判定して主ダウンロード導線を 1 つに絞る（SSR / 判定不能時は Windows）
  let selectedOs = $state<OsId>('windows')

  $effect(() => {
    const ua = navigator.userAgent || ''
    const platform = (navigator.platform || '').toLowerCase()
    if (/iphone|ipad|ipod/i.test(ua) || (platform === 'macintel' && navigator.maxTouchPoints > 1)) {
      selectedOs = 'ios'
    } else if (/android/i.test(ua)) {
      selectedOs = 'android'
    } else if (/mac/i.test(platform) || /mac os x/i.test(ua)) {
      selectedOs = 'macos'
    } else if (/linux/i.test(platform) || /linux/i.test(ua)) {
      selectedOs = 'linux'
    } else {
      selectedOs = 'windows'
    }
  })

  const osOrder: { id: OsId; label: string }[] = [
    { id: 'windows', label: 'Windows' },
    { id: 'macos', label: 'macOS' },
    { id: 'ios', label: 'iOS' },
    { id: 'android', label: 'Android' },
    { id: 'linux', label: 'Linux' }
  ]

  // 訴求の軸（3 点）。右側の見本（spec）は下のマークアップで key ごとに描く
  const pillars = [
    {
      key: 'range',
      title: '読みを保ったまま、文節・範囲単位で操作する',
      body: '入力中の文字列を、最初から「読み（ひらがな）と表記の列」として保持します。注目文節の移動、文節区切りの伸縮、複数文節の範囲選択、先頭文節だけの確定や再変換を、元の読みを失わずに操作できます。'
    },
    {
      key: 'core',
      title: '5 つの OS を、同一の Rust コアで賄う',
      body: 'Windows / macOS / iOS / Android / Linux（Fcitx5）のすべてで、状態機械・変換・学習・ユーザー辞書・キーマップ・環境適応のロジックを共通の Rust コアに集約しています。OS 側は入力の受け渡しと描画のみを担います。'
    },
    {
      key: 'local',
      title: '変換・学習は端末内完結。選択範囲へのローカル LLM スタイル変換も',
      body: '辞書と小型ローカル言語モデル（zenz-v3.1）による変換・学習はすべて端末内で完結し、入力内容を外部へ送りません。デスクトップ・Android・Linux 向けには、選択範囲をローカル LLM（Qwen2.5-Instruct）で書き換えるスタイル変換も備えています（iOS のスタイル変換実行 UI は未実装です）。'
    }
  ] as const

  // 機能一覧（既存の 6 点説明を引き継ぎつつ、現行の主要機能を整理）
  const capabilities = [
    {
      title: '文脈を読むニューラルかな漢字変換',
      body: '小型の言語モデル（zenz-v3.1-small）が文全体を見て変換します。Mozc OSS 辞書とビタビ探索も併用し、モデルが無い・使えないときは辞書だけで動きます。'
    },
    {
      title: '打つそばから変わるライブ変換',
      body: '入力中の読みを少しずつ変換して表示します。打った読みはそのまま保たれるので、いつでも文節単位で直せます。'
    },
    {
      title: '打ち間違いの「もしかして」と英語自動判定',
      body: '隣のキーへの打ち間違いを補った候補を「もしかして」として混ぜ、打った読みを勝手に置き換えません。英語の自動判定、英字の予測候補・スペル訂正（アプリ別上書きを含む）も備えています。'
    },
    {
      title: '選択範囲のローカル LLM スタイル変換',
      body: '選択した文節・範囲を、端末内のローカル LLM（Qwen2.5-1.5B / 0.5B-Instruct）で書き換えます。デスクトップ・Android・Linux 向けで、iOS のスタイル変換実行 UI は未実装です。'
    },
    {
      title: '次語予測',
      body: '確定直後に、学習したつながりやローカルモデルから次の語の候補を提示します。不要な候補はその場で破棄できます。'
    },
    {
      title: '端末内学習・候補の出どころ表示・抑制語',
      body: '確定した候補は端末内に学習し、次から上位に出します。各候補には出どころ（学習・ユーザー辞書・LLM・辞書など）を付け、出したくない語は抑制語として抑止できます。'
    },
    {
      title: 'Mozc TSV 互換のユーザー辞書と設定バックアップ',
      body: 'ユーザー辞書は Mozc の TSV 形式と互換でインポート・エクスポートできます。設定やユーザー辞書・学習データ等のバックアップと移行にも対応しています（Windows 0.1.30・macOS 設定画面は実機確認待ち）。'
    },
    {
      title: '端末の余力に合わせる 4 段階プロファイル',
      body: 'メモリや処理能力から quality / balanced / light / minimal の 4 段階を自動で選び、実行中にも切り替えます。余力が小さいときは辞書だけの軽い経路で動きます。'
    }
  ] as const

  // 計測値（測定条件を必ず併記し、他製品との比較表現にしない）
  const figures = [
    {
      value: '76.4',
      unit: '%',
      label: '文全体の変換正解率（辞書 + zenz-v3.1-small）',
      sub: 'Mozc 評価セット 609 件での計測（同一条件の辞書のみ経路は 66.0%）'
    },
    {
      value: '32',
      unit: 'ms',
      label: '文全体の変換時間（中央値）',
      sub: 'zenz-v3.1-small・開発機（Linux・CPU のみ）での計測。p95 は 56 ms'
    },
    {
      value: '70',
      unit: 'MB',
      label: '既定変換モデルの容量（約）',
      sub: 'zenz-v3.1-small（Q5_K_M）。初回導入時は辞書を含め約 150 MB を取得'
    },
    {
      value: '0',
      unit: '件',
      label: '外部へ送信する入力内容',
      sub: '変換・学習・ユーザー辞書・スタイル変換はすべて端末内完結'
    }
  ] as const

  // stage: 1 予定 / 2 開発 / 3 検証 / 4 配布
  const stages = ['予定', '開発', '検証', '配布']
  // 12 キーの配列（カスタムキーボードの紹介用。実際の既定配列とは細部が異なる）
  const kana = ['あ', 'か', 'さ', 'た', 'な', 'は', 'ま', 'や', 'ら', '小ﾞﾟ', 'わ', '、。?!']
  const macInstall = 'curl -fsSL https://nagi.shiki-01.com/install.sh | sh'
  const winInstall = 'irm https://nagi.shiki-01.com/install.ps1 | iex'

  // よくある質問。回答の事実は docs/windows-install.md・docs/ios-external-testflight.md に合わせる
  const faqs = [
    {
      id: 'faq-smartscreen',
      q: 'Windows で「Windows によって PC が保護されました」と表示されます',
      a: 'Authenticode（コード署名）なしで配布しているためで、現時点では署名の証明書を用意できていません。「詳細情報」→「実行」で進められます。ブラウザが「一般的にダウンロードされていません」と警告する場合、Edge ではダウンロード一覧の「…」→「保存」→「詳細表示」→「保持する」で保存できます。PowerShell の 1 行（irm | iex）で入れると、この警告の原因になる印は付きません。'
    },
    {
      id: 'faq-verify',
      q: 'ダウンロードしたファイルが正しいか確かめられますか',
      a: 'zip は、同じリリースに公開している latest.json の SHA-256 と照合できます。PowerShell で (Get-FileHash .\\Nagi-windows-X.Y.Z.zip -Algorithm SHA256).Hash を実行して比べてください。ソースコードも公開しているので、自分でビルドすることもできます。'
    },
    {
      id: 'faq-update',
      q: '更新はどうなりますか',
      a: 'Windows 版・macOS 版とも、新しい版があれば署名を検証してから適用します（更新の確認は設定で無効にできます）。Windows 版は、新しい Nagi-setup-X.Y.Z.exe をそのまま実行しても上書きできます。'
    },
    {
      id: 'faq-uninstall',
      q: 'アンインストールすると、学習データやユーザー辞書は消えますか',
      a: 'Windows 版は、設定 >「アプリ」>「インストールされているアプリ」の「Nagi（日本語入力）」から削除できます。設定・学習データ・ユーザー辞書・取得した辞書とモデルは、既定では残します（削除するかを確認する画面が出ます）。macOS 版も uninstall.sh は既定でデータを残します。'
    },
    {
      id: 'faq-data',
      q: '入力した文章は外部に送られますか',
      a: '送りません。変換・学習・辞書の処理はすべて端末内です。ネットワークを使うのは、辞書・モデルの取得と更新の確認だけです。'
    },
    {
      id: 'faq-trouble',
      q: 'うまく動かないとき・標準 IME に戻したいときは',
      a: '標準 IME への戻し方、診断出力の取り方、既知の制限と報告テンプレートは「外部テストについて」にまとめています。iOS 版の使い方や設定は「サポート」もご覧ください。'
    }
  ] as const
</script>

<Meta
  title="Nagi — 読みを保ち、端末内で完結する日本語 IME"
  path="/"
  description="読み（ひらがな）を保持したまま文節・範囲単位で操作でき、Windows / macOS / iOS / Android / Linux(Fcitx5) を同一 Rust コアで賄う日本語 IME。変換・学習・選択範囲のローカル LLM スタイル変換まで端末内で完結します。"
/>

<main>
  <Minamo>
    {#snippet eyebrow()}
      <p class="eyebrow">日本語入力システム・公開ベータ</p>
    {/snippet}
    {#snippet title()}
      <h1 id="hero-title"><span>読みを保ち、</span><span>端末の中で考える日本語入力。</span></h1>
    {/snippet}
    {#snippet lead()}
      <p class="lead">
        Nagi（凪）は、読み（ひらがな）を保持したまま文節・範囲単位で操作できるオープンソースの日本語 IME です。5 つの OS を同一の Rust コアで賄い、変換・学習・選択範囲のローカル LLM スタイル変換まで端末内で完結します。
      </p>
    {/snippet}
    {#snippet actions()}
      <p class="cta">
        <a class="btn primary" href="#download">ダウンロード</a>
        <a class="btn" href="/beta">外部テストについて</a>
        <a class="btn ghost" href={REPO_URL} rel="noopener">ソースコード</a>
      </p>
      <p class="avail">
        2026年12月16日時点: Windows 0.1.30 配布中・macOS 0.1.31 要実機確認・iOS TestFlight 審査申請済み・Android 0.1.7 検証協力募集・Linux（Fcitx5）検証中
      </p>
    {/snippet}
  </Minamo>

  <!--
    [実画面スクリーンショット差し替え手順]
    実機で撮影した画面（desktop-conversion.png / ios-keyboard.png 等）を `web/static/shots/` へ配置し、
    ここに <figure> で実画面セクションを追加する。台本デモや生成画像で代用しないこと。
  -->

  <section class="wrap block" id="download" aria-labelledby="download-h">
    <header class="block-head">
      <p class="eyebrow">ダウンロード</p>
      <h2 id="download-h"><span>お使いの環境で</span><span>試してみる</span></h2>
      <p class="block-lead">
        2026年12月16日時点の公開ベータです。実機未確認の機能・環境を含みます。初回導入時に辞書・変換モデル（約 150 MB）を配布元から取得します。既知の制限と復旧手順は<a href="/beta">外部テストについて</a>をご覧ください。
      </p>
    </header>

    <div class="os-switch" role="tablist" aria-label="表示する OS を選ぶ">
      {#each osOrder as os (os.id)}
        <button
          type="button"
          role="tab"
          aria-selected={selectedOs === os.id}
          class:active={selectedOs === os.id}
          onclick={() => (selectedOs = os.id)}
        >
          {os.label}
        </button>
      {/each}
    </div>

    <div class="primary-dl" role="tabpanel">
      {#key selectedOs}
        <div class="dl-panel">
          {#if selectedOs === 'windows'}
        <div class="dl-head">
          <div>
            <h3 id="windows">Windows</h3>
            <p class="req">Windows 10 22H2 以降 / 11（x64・ARM64）— 公開版 <code>0.1.30</code></p>
          </div>
          {@render track(4)}
        </div>
        <p class="cta dl-cta">
          <a class="btn primary" href={RELEASES_URL + '/download/windows-v0.1.30/Nagi-setup-0.1.30.exe'} rel="noopener"
            >Windows 版をダウンロード（Nagi-setup-0.1.30.exe）</a
          >
        </p>
        <div class="smartscreen">
          <p class="ss-title"><strong>SmartScreen の警告が出たときの手順（未署名配布）</strong></p>
          <ol class="steps">
            <li>
              ダウンロードした <code>Nagi-setup-0.1.30.exe</code> を実行します（GitHub Releases の <code>windows-v0.1.30</code>。x64・ARM64 共通）。
            </li>
            <li>
              「Windows によって PC が保護されました」と出たら、<strong>「詳細情報」→「実行」</strong>を押します（<a href="#faq-smartscreen">理由</a>・<a href="/code-signing">コード署名ポリシー</a>）。ブラウザが「一般的にダウンロードされていません」と警告する場合は、Edge ならダウンロード一覧の「…」→「保存」→「詳細表示」→「保持する」で進めます。
            </li>
            <li>ユーザーアカウント制御で「はい」を押し、ウィザードに従います（初回に辞書・モデル約 150 MB を取得）。</li>
            <li>
              設定 &gt; 時刻と言語 &gt; 言語と地域 &gt; 日本語 &gt; 言語のオプション &gt; キーボードを追加する で <strong>Nagi</strong> を選び、<code>Win+Space</code> で切り替えます。
            </li>
          </ol>
          <p class="small">
            zip の SHA-256 は各リリースの <code>latest.json</code> で照合できます。0.1.16〜0.1.28 の主要機能は実機確認済み、0.1.29〜0.1.30 の新機能・ARM64・32bit（WoW64）・ARM64X は実機未確認です。
          </p>
        </div>
        <details class="alt-install" use:accordion>
          <summary>ほかの入れ方（PowerShell 1 行・zip 手動導入）</summary>
          <p class="small">通常の PowerShell で実行します。CPU に合う最新 zip を取得し、SHA-256 を検証してから導入します（Mark of the Web が付かないため SmartScreen 警告は出ません）。</p>
          <CodeExample code={winInstall} />
          <p class="small">
            zip の手動導入やアンインストール手順は <a href={REPO_URL + '/blob/main/docs/windows-install.md'} rel="noopener">docs/windows-install.md</a> を参照してください。
          </p>
        </details>
      {:else if selectedOs === 'macos'}
        <div class="dl-head">
          <div>
            <h3 id="macos">macOS</h3>
            <p class="req">macOS 13 以降 — 最新タグ <code>0.1.31</code>（実機確認待ち） / 署名・公証済みリリース <code>0.1.10</code></p>
          </div>
          {@render track(4)}
        </div>
        <p class="cta dl-cta">
          <a class="btn primary" href={RELEASES_URL} rel="noopener">macOS 版の配布ページを開く（GitHub Releases）</a>
        </p>
        <p class="small">ターミナルで次の 1 行を実行すると、Developer ID 署名・公証済みのアプリを導入し、辞書とモデル（約 150 MB）を取得します（管理者権限は不要）。</p>
        <CodeExample code={macInstall} />
        <p class="small">
          0.1.31 の変更と設定画面第 2 波は CI ビルド・テスト通過済みですが実機未確認です。アンインストールは <code>curl -fsSL https://nagi.shiki-01.com/uninstall.sh | sh</code> で行えます。
        </p>
      {:else if selectedOs === 'ios'}
        <div class="dl-head">
          <div>
            <h3 id="ios">iOS</h3>
            <p class="req">iOS 16.1 以降 — TestFlight ビルド <code>#90</code>（Beta App Review 申請済み）</p>
          </div>
          {@render track(3)}
        </div>
        <p class="cta dl-cta">
          <a class="btn primary" href="/beta#targets">TestFlight 外部テストの状況を見る</a>
        </p>
        <!-- TODO: TestFlight Beta App Review 承認後、公開リンク（TestFlight Public Link）が決まったら主ボタンの href を差し替える -->
        <p class="small">
          TestFlight Beta App Review 申請済み（2026年12月16日提出、結果待ち）です。承認後に公開リンクをここへ掲載します。フルアクセス OFF でも同梱辞書で漢字変換できます（2026年12月16日実機確認済み）。スタイル変換の実行 UI は未実装です。
        </p>
      {:else if selectedOs === 'android'}
        <div class="dl-head">
          <div>
            <h3 id="android">Android</h3>
            <p class="req">Android 8.0 以降 — <code>android-v0.1.7</code>（APK 配布中・実機未確認）</p>
          </div>
          {@render track(3)}
        </div>
        <p class="cta dl-cta">
          <a class="btn primary" href={RELEASES_URL} rel="noopener">Android 版 APK をダウンロード（android-v0.1.7）</a>
        </p>
        <p class="small">
          GitHub Releases の <code>android-v0.1.7</code> から APK を入手できます。全体が実機未確認のため、実機での検証協力・不具合報告を募集しています（<a href="/beta#report">報告テンプレート</a>）。
        </p>
      {:else}
        <div class="dl-head">
          <div>
            <h3 id="linux">Linux（Fcitx5）</h3>
            <p class="req">Fcitx5 アドオン + 共通 Rust ブリッジ — 検証中（実機未確認）</p>
          </div>
          {@render track(3)}
        </div>
        <p class="cta dl-cta">
          <a class="btn primary" href={REPO_URL + '/blob/main/frontend-linux/README.md'} rel="noopener">Linux（Fcitx5）ビルド手順を見る</a>
        </p>
        <p class="small">
          CI での実リンク・ステージングまで通過済みですが、実機（Fcitx5 環境）での導入・入力は未確認です。配布パッケージは未作成のため、ソースからビルドして検証できます。
        </p>
          {/if}
        </div>
      {/key}
    </div>

    <h3 class="sub-list-title" id="status">全 OS の配布・検証状況</h3>
    <ul class="status">
      <li id="status-windows">
        <div class="pf">
          <h4>Windows</h4>
          <p class="req">Windows 10 22H2+ / 11<br /><code>0.1.30</code>（公開版）</p>
        </div>
        {@render track(4)}
        <div class="pf-body">
          <p>
            <strong>公開版を配布中</strong>（自動更新対応・未署名）。0.1.16〜0.1.28 の主要機能は実機確認済み、0.1.29〜0.1.30 の新機能と ARM64 / 32bit（WoW64） / ARM64X は実機未確認。
            <a href={RELEASES_URL} rel="noopener">GitHub Releases</a> の <code>windows-v0.1.30</code> から取得。
          </p>
        </div>
      </li>
      <li id="status-macos">
        <div class="pf">
          <h4>macOS</h4>
          <p class="req">macOS 13 以降<br /><code>0.1.31</code>（最新タグ）</p>
        </div>
        {@render track(4)}
        <div class="pf-body">
          <p>
            <strong>配布中（要実機確認）</strong>。<code>0.1.10</code> は Developer ID 署名・公証済みリリースを公開済み。<code>0.1.31</code> と設定画面第 2 波は CI 通過済み・実機未確認。
          </p>
          <CodeExample code={macInstall} />
        </div>
      </li>
      <li id="testflight">
        <div class="pf">
          <h4>iOS</h4>
          <p class="req">iOS 16.1 以降<br />TestFlight <code>#90</code></p>
        </div>
        {@render track(3)}
        <div class="pf-body">
          <p>
            <strong>TestFlight Beta App Review 申請済み</strong>（2026年12月16日提出、結果待ち）。主要な入力・変換とフルアクセス OFF での同梱辞書変換は実機確認済み。一部新機能は実機確認待ち、スタイル変換の実行 UI は未実装。
          </p>
          <p class="small">承認後、TestFlight の公開リンクをここに掲載します。</p>
        </div>
      </li>
      <li id="status-android">
        <div class="pf">
          <h4>Android</h4>
          <p class="req">Android 8.0 以降<br /><code>android-v0.1.7</code></p>
        </div>
        {@render track(3)}
        <div class="pf-body">
          <p>
            <strong>APK 配布中・検証協力募集</strong>。全体が実機未確認です。<a href={RELEASES_URL} rel="noopener">GitHub Releases</a> の <code>android-v0.1.7</code> から APK を入手できます。
          </p>
        </div>
      </li>
      <li id="status-linux">
        <div class="pf">
          <h4>Linux</h4>
          <p class="req">Fcitx5<br />ソースビルド</p>
        </div>
        {@render track(3)}
        <div class="pf-body">
          <p>
            <strong>Fcitx5 版を検証中</strong>。CI での実リンク・ステージングまで通過済み、実機未確認。手順は <a href={REPO_URL + '/blob/main/frontend-linux/README.md'} rel="noopener">frontend-linux/README.md</a>。
          </p>
        </div>
      </li>
    </ul>
    <p class="note">辞書（Mozc OSS 辞書）と変換モデル（zenz-v3.1）は配布元から取得します（iOS 版のみ辞書を同梱）。手動取得リンクは<a href="/support#models">サポート</a>にあります。</p>
  </section>

  <section class="wrap block" id="features" aria-labelledby="features-h">
    <header class="block-head">
      <p class="eyebrow">特徴</p>
      <h2 id="features-h"><span>読みは保ち、</span><span>表記だけを映す</span></h2>
      <p class="block-lead">
        Nagi が重視しているのは、次の 3 点です。内部では打った読み（ひらがな）が常に元の情報で、漢字まじりの表記はその写しとして扱います。
      </p>
    </header>
    <ul class="ledger">
      {#each pillars as p (p.key)}
        <li>
          <div class="txt">
            <h3>{p.title}</h3>
            <p>{p.body}</p>
          </div>
          <div class="spec" aria-hidden="true">
            {#if p.key === 'range'}
              <p class="rd">あしたのかいぎのしりょうをおくります</p>
              <p class="sf segs"><span>明日の</span><span class="sel">会議の</span><span class="sel">資料を</span><span>送ります</span></p>
              <p class="keys"><span><kbd>←</kbd><kbd>→</kbd>注目文節</span><span><kbd>Shift</kbd>区切り</span><span><kbd>Ctrl</kbd><kbd>Shift</kbd>範囲</span></p>
            {:else if p.key === 'core'}
              <p class="rd mono">core/ — Rust（状態機械・変換・学習・辞書・キーマップ）</p>
              <p class="sf os-row">
                <span>Windows</span><span>macOS</span><span>iOS</span><span>Android</span><span>Linux</span>
              </p>
            {:else}
              <p class="rd">あしたのしりょうおくるね</p>
              <p class="sf">明日の資料をお送りいたします<span class="tag">スタイル変換・端末内</span></p>
              <p class="keys"><span>辞書 + zenz-v3.1</span><span>Qwen2.5-Instruct（任意）</span><span>外部送信なし</span></p>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    <p class="note">見本は仕組みのイメージです。使える機能は OS によって異なります（iOS のスタイル変換実行 UI は未実装です）。</p>
  </section>

  <section class="wrap block" id="capabilities" aria-labelledby="capabilities-h">
    <header class="block-head">
      <p class="eyebrow">機能一覧</p>
      <h2 id="capabilities-h">日常の入力を支える機能</h2>
      <p class="block-lead">
        変換・予測・学習・辞書・バックアップまで、すべて端末内で動きます。一部機能は OS ごとに実機確認を進めています。
      </p>
    </header>
    <ul class="cap-grid">
      {#each capabilities as c (c.title)}
        <li>
          <h3>{c.title}</h3>
          <p>{c.body}</p>
        </li>
      {/each}
    </ul>
  </section>

  <section class="wrap block" aria-labelledby="figures">
    <header class="block-head">
      <p class="eyebrow">計測値</p>
      <h2 id="figures"><span>小さなモデルで、</span><span>手元で足りる</span></h2>
      <p class="block-lead">
        開発機（Linux・CPU のみ）で Mozc 評価セット 609 件と <code>zenz-v3.1-small</code> を使って計測した参考値です。
      </p>
    </header>
    <dl class="figures">
      {#each figures as fg (fg.label)}
        <div>
          <dt>{fg.label}</dt>
          <dd><span class="num">{fg.value}</span><span class="unit">{fg.unit}</span></dd>
          <dd class="sub">{fg.sub}</dd>
        </div>
      {/each}
    </dl>
    <p class="note">
      測定条件: Mozc 評価セット 609 件、システム辞書（Mozc OSS 辞書）+ <code>zenz-v3.1-small</code>（Q5_K_M）、開発機（Linux・CPU のみ）。端末や負荷・設定プロファイルによって変わります。
    </p>
  </section>

  {#snippet track(stage: number)}
    <ol class="track" aria-label="進み具合">
      {#each stages as st, i (st)}
        <li class:on={i < stage} class:now={i === stage - 1} aria-current={i === stage - 1 ? 'step' : undefined}>{st}</li>
      {/each}
    </ol>
  {/snippet}

  <section class="sea" aria-labelledby="privacy-h">
    <div class="wrap">
      <p class="eyebrow">プライバシー</p>
      <h2 id="privacy-h"><span>入力した文章は、</span><span>端末の外へ</span><span>出ません。</span></h2>

      <div class="inout" aria-hidden="true">
        <div class="device">
          <p class="cap">端末の中</p>
          <p class="flow"><span>入力</span><i></i><span>変換</span><i></i><span>学習</span><i></i><span>辞書</span></p>
        </div>
        <div class="wire">
          <p>モデル・辞書の取得</p>
          <p>更新の確認（無効にできます）</p>
        </div>
        <div class="outside">
          <p class="cap">外</p>
          <p class="none">入力内容は含みません</p>
        </div>
      </div>

      <ul class="sea-list">
        <li>入力した文章は端末の外に送信しません。変換・学習・スタイル変換は端末内のモデルと辞書だけで行います。</li>
        <li>
          ログは端末内にのみ保存します。App Store 配布版では入力内容を残しません。iOS の TestFlight 期間中のみ、診断ログに入力途中の文字列を含めることがあります（パスワード欄を除く。設定で無効化・消去できます）。
        </li>
        <li>学習データは端末内に保存し、設定画面またはコマンドからいつでも全削除できます。</li>
      </ul>
      <p class="sea-more">
        詳しくは<a href="/privacy">プライバシーポリシー</a>をご覧ください。テスト時の注意点は<a href="/beta">外部テストについて</a>、使い方は<a href="/support">サポート</a>にまとめています。
      </p>

      <div class="fullaccess">
        <div>
          <h3 id="fullaccess">iOS の「フルアクセス」について</h3>
          <p>
            iOS のキーボード拡張は、本体アプリが共有領域（App Group）に保存した変換モデルや設定を読むために「フルアクセスを許可」を使います。
            Nagi が許可をお願いする理由は、<strong>共有領域の辞書・モデルや設定を読み込むためだけ</strong>です。
          </p>
          <ul>
            <li>キーボードから通信は行いません。入力内容を外部へ送信しません。</li>
            <li>
              フルアクセスを許可しない場合でも、同梱の辞書で漢字変換できます（2026年12月16日実機確認済み）。ダウンロードした変換モデルや共有設定を使う場合にオンにしてください。
            </li>
            <li>モデルの取得や更新の確認は、キーボードではなく本体アプリが行います。</li>
          </ul>
        </div>
        <div class="settings" aria-hidden="true">
          <p class="path">設定 › 一般 › キーボード › Nagi</p>
          <div class="row"><span>Nagi</span><span class="toggle on"></span></div>
          <div class="row"><span>フルアクセスを許可</span><span class="toggle on"></span></div>
          <p class="why">用途: 共有領域のモデル・設定を読む（オフでも同梱辞書で変換可）</p>
        </div>
      </div>
    </div>
  </section>

  <section class="wrap block split" aria-labelledby="ck">
    <div>
      <p class="eyebrow">カスタムキーボード</p>
      <h2 id="ck">キーボードの配列を<br />自分で作る</h2>
      <p>
        モバイル版のキーボードは、配列とキーの動作を JSON で定義できます。<a href="/custom-keyboard">編集ページ</a
        >では、ブラウザだけでキーの配置・種類（文字入力・フリック・ショートカットなど）・幅・見た目を設定して書き出せます。
        データはブラウザ内にのみ保存され、サーバーには送信されません。
      </p>
      <p class="note">
        作ったレイアウトは、iOS 版では本体アプリの「レイアウト」タブ、Android 版ではリンクや QR コードから取り込めます（Android
        は見た目の細かい指定とツールバーに未対応です）。JSON の書式は<a href="/reference">リファレンス</a>にあります。
      </p>
      <p><a class="btn" href="/custom-keyboard">編集ページを開く</a></p>
    </div>
    <div class="kb" aria-hidden="true">
      <span class="k fn">☆123</span>
      {#each kana.slice(0, 3) as k (k)}<span class="k">{k}</span>{/each}
      <span class="k fn">⌫</span>
      <span class="k fn">ABC</span>
      {#each kana.slice(3, 6) as k (k)}
        {#if k === 'な'}
          <span class="k flick">
            <b>な</b><i class="u">ぬ</i><i class="l">に</i><i class="r">ね</i><i class="d">の</i>
          </span>
        {:else}
          <span class="k">{k}</span>
        {/if}
      {/each}
      <span class="k fn">空白</span>
      <span class="k fn">あいう</span>
      {#each kana.slice(6, 9) as k (k)}<span class="k">{k}</span>{/each}
      <span class="k accent tall">改行</span>
      <span class="k fn"
        ><svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.1"
          ><circle cx="8" cy="8" r="6.5" /><ellipse cx="8" cy="8" rx="3" ry="6.5" /><path d="M1.5 8h13M2.6 4.6h10.8M2.6 11.4h10.8" /></svg
        ></span
      >
      {#each kana.slice(9, 12) as k (k)}<span class="k small">{k}</span>{/each}
    </div>
  </section>

  <section class="wrap block" aria-labelledby="faq">
    <header class="block-head">
      <p class="eyebrow">よくある質問</p>
      <h2 id="faq">つまずきやすいところ</h2>
    </header>
    <div class="faq">
      {#each faqs as f (f.id)}
        <details id={f.id} use:accordion>
          <summary>{f.q}</summary>
          <p>{f.a}</p>
        </details>
      {/each}
    </div>
  </section>
</main>

<style>
  .wrap {
    max-width: var(--wrap);
    margin: 0 auto;
    padding: 0 var(--gutter);
    box-sizing: border-box;
  }
  h1,
  h2 {
    font-family: var(--font-serif);
    font-weight: 600;
    letter-spacing: 0.04em;
  }
  .note {
    color: var(--muted);
    font-size: 0.875rem;
  }

  /* ---- 冒頭（水面）に渡す中身 ---- */
  h1 {
    margin: 22px 0 0;
    font-size: clamp(1.5rem, 6.2vw, 4.75rem);
    line-height: 1.35;
    letter-spacing: 0.02em;
    font-feature-settings: 'palt';
  }
  h1 span {
    display: block;
  }
  .lead {
    max-width: 34em;
    margin: 28px 0 0;
    font-size: 1rem;
    line-height: 2;
    color: var(--muted);
  }
  .cta {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin: 32px 0 0;
  }
  .cta .btn {
    min-height: 48px;
    padding: 6px 22px;
  }
  .cta .btn.primary {
    font-weight: 600;
    padding-inline: 28px;
  }
  .btn.ghost {
    background: transparent;
    border-color: transparent;
    text-decoration: underline;
    text-underline-offset: 0.3em;
    text-decoration-thickness: 1px;
  }
  .avail {
    margin: 16px 0 0;
    font-size: 0.8125rem;
    color: var(--muted);
  }

  /* ---- 各節の共通 ---- */
  .block {
    padding-top: clamp(72px, 10vw, 128px);
    scroll-margin-top: 32px;
  }
  .block-head {
    display: grid;
    gap: 14px 48px;
    margin-bottom: 36px;
  }
  @media (min-width: 860px) {
    .block-head {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      align-items: end;
    }
    .block-head .eyebrow,
    .block-head:not(:has(.block-lead)) h2 {
      grid-column: 1 / -1;
    }
  }
  h2 {
    font-size: clamp(1.625rem, 4vw, 2.375rem);
    line-height: 1.5;
    margin: 0;
    text-wrap: balance;
  }
  h2 span {
    display: inline-block;
  }
  .block-lead {
    margin: 0;
    color: var(--muted);
    font-size: 0.9375rem;
  }
  .split h2 {
    margin: 12px 0 20px;
  }

  /* ---- ダウンロード: OS 判定による主導線 + 他 OS 一覧 ---- */
  .os-switch {
    display: flex;
    flex-wrap: wrap;
    gap: 0 22px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 0;
  }
  .os-switch button {
    position: relative;
    background: none;
    border: 0;
    padding: 10px 2px 12px;
    font-family: inherit;
    font-size: 0.9375rem;
    color: var(--muted);
    cursor: pointer;
  }
  .os-switch button:hover {
    color: var(--fg);
  }
  .os-switch button.active {
    color: var(--fg);
    font-weight: 600;
  }
  .os-switch button.active::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    background: var(--fg);
  }

  .primary-dl {
    padding: 28px 0 32px;
    border-bottom: 1px solid var(--line-strong);
  }
  .dl-panel {
    animation: panel-in 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  @keyframes panel-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
  .dl-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px 32px;
  }
  .primary-dl h3 {
    font-family: var(--font-serif);
    font-weight: 600;
    font-size: 1.625rem;
    line-height: 1.4;
    margin: 0;
    scroll-margin-top: 72px;
  }
  .dl-cta {
    margin: 20px 0 0;
  }
  .dl-cta .btn {
    max-width: 100%;
    height: auto;
    text-align: center;
    overflow-wrap: anywhere;
  }
  .smartscreen {
    margin-top: 20px;
    padding-top: 16px;
    border-top: 1px solid var(--line);
    max-width: 52em;
  }
  .ss-title {
    margin: 0 0 8px;
    font-size: 0.9375rem;
  }
  .steps {
    margin: 10px 0 14px;
    padding-left: 1.5em;
    font-size: 0.9375rem;
  }
  .steps li {
    margin: 8px 0;
    padding-left: 4px;
  }
  .steps li::marker {
    color: var(--accent);
    font-weight: 600;
  }
  .primary-dl .small {
    margin: 12px 0 0;
    font-size: 0.8125rem;
    color: var(--muted);
    max-width: 56em;
  }
  .primary-dl :global(.example) {
    margin: 12px 0;
    max-width: 44em;
  }
  .alt-install {
    margin-top: 18px;
    border-top: 1px solid var(--line);
    max-width: 52em;
  }
  .alt-install summary {
    padding: 12px 0;
    cursor: pointer;
    font-size: 0.9375rem;
    font-weight: 600;
  }
  .sub-list-title {
    font-family: var(--font-serif);
    font-weight: 600;
    font-size: 1.25rem;
    margin: 44px 0 16px;
    scroll-margin-top: 72px;
  }

  /* ---- 訴求 3 点: 左に説明、右に「読み／水平線／表記」の見本 ---- */
  .ledger {
    list-style: none;
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--line-strong);
  }
  .ledger > li {
    display: grid;
    gap: 18px 48px;
    padding: 28px 0 30px;
    border-bottom: 1px solid var(--line);
  }
  @media (min-width: 860px) {
    .ledger > li {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      align-items: center;
    }
  }
  .ledger h3 {
    font-family: var(--font-serif);
    font-weight: 600;
    font-size: 1.25rem;
    line-height: 1.6;
    letter-spacing: 0.03em;
    margin: 0 0 8px;
  }
  .ledger .txt p {
    margin: 0;
    max-width: 34em;
    font-size: 0.9375rem;
    color: var(--muted);
  }
  .spec {
    min-width: 0;
    font-family: var(--font-serif);
    overflow: hidden;
  }
  .spec p {
    margin: 0;
  }
  .rd {
    padding-bottom: 6px;
    border-bottom: 1px solid var(--fg);
    font-size: 0.875rem;
    letter-spacing: 0.12em;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rd.mono {
    font-family: var(--font-mono);
    letter-spacing: 0.04em;
    font-size: 0.8125rem;
  }
  .sf {
    padding-top: 6px;
    font-size: clamp(1.125rem, 2.8vw, 1.5rem);
    font-weight: 600;
    line-height: 1.6;
    letter-spacing: 0.04em;
    background: linear-gradient(var(--water), transparent);
  }
  .os-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    font-family: var(--font-sans);
    font-size: 1rem;
    font-weight: 600;
    letter-spacing: 0.02em;
  }
  .segs span {
    display: inline-block;
    margin-right: 0.16em;
    line-height: 1.35;
    box-shadow: 0 1.5px 0 var(--fg);
  }
  .segs .sel {
    box-shadow: 0 4px 0 var(--accent);
    background: var(--accent-soft);
  }
  .keys {
    margin-top: 12px !important;
    font-family: var(--font-sans);
    font-size: 0.75rem;
    color: var(--muted);
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
  }
  kbd {
    display: inline-block;
    min-width: 1.4em;
    margin: 0 3px 0 0;
    padding: 0 5px;
    border: 1px solid var(--line-strong);
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    line-height: 1.7;
    text-align: center;
    color: var(--fg);
  }
  .keys kbd:last-of-type {
    margin-right: 6px;
  }
  .tag {
    font-family: var(--font-sans);
    font-weight: 400;
    font-size: 0.6875rem;
    letter-spacing: 0.08em;
    color: var(--accent);
    margin-left: 12px;
    vertical-align: 0.2em;
  }

  /* ---- 機能一覧: 罫線のみで区切る 2 段組 ---- */
  .cap-grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0 48px;
    border-top: 1px solid var(--line-strong);
  }
  @media (min-width: 760px) {
    .cap-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .cap-grid li {
    padding: 22px 0 24px;
    border-bottom: 1px solid var(--line);
  }
  .cap-grid h3 {
    font-family: var(--font-serif);
    font-weight: 600;
    font-size: 1.0625rem;
    line-height: 1.5;
    margin: 0 0 8px;
  }
  .cap-grid p {
    margin: 0;
    font-size: 0.9375rem;
    color: var(--muted);
    max-width: 36em;
  }

  /* ---- 計測値 ---- */
  .figures {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    margin: 0;
    border-top: 1px solid var(--line-strong);
  }
  @media (min-width: 860px) {
    .figures {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
  .figures > div {
    display: flex;
    flex-direction: column;
    padding: 18px 16px 22px 0;
    border-bottom: 1px solid var(--line);
  }
  .figures > div + div {
    padding-left: 16px;
    border-left: 1px solid var(--line);
  }
  @media (max-width: 859px) {
    .figures > div:nth-child(odd) {
      padding-left: 0;
      border-left: 0;
    }
  }
  .figures dt {
    order: 2;
    font-size: 0.875rem;
    line-height: 1.6;
  }
  .figures dd {
    margin: 0;
  }
  .figures .num {
    font-family: var(--font-serif);
    font-size: clamp(2.5rem, 7vw, 4.25rem);
    line-height: 1.2;
    letter-spacing: 0.01em;
    font-variant-numeric: lining-nums;
  }
  .figures .unit {
    margin-left: 6px;
    font-family: var(--font-mono);
    font-size: 0.875rem;
    color: var(--muted);
  }
  .figures .sub {
    order: 3;
    margin-top: 4px;
    font-size: 0.75rem;
    line-height: 1.7;
    color: var(--muted);
  }

  /* ---- よくある質問 ---- */
  .faq {
    max-width: 52em;
    border-top: 1px solid var(--line-strong);
  }
  .faq details {
    border-bottom: 1px solid var(--line);
    scroll-margin-top: 72px;
  }
  .faq summary {
    padding: 16px 28px 16px 0;
    position: relative;
    cursor: pointer;
    font-weight: 600;
    list-style: none;
    line-height: 1.6;
  }
  .faq summary::-webkit-details-marker {
    display: none;
  }
  .faq summary::after {
    content: '+';
    position: absolute;
    right: 4px;
    top: 14px;
    font-family: var(--font-mono);
    color: var(--muted);
  }
  .faq details[open] summary::after {
    content: '−';
  }
  .faq details p {
    margin: 0 0 18px;
    font-size: 0.9375rem;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .faq summary:hover {
    color: var(--accent);
  }

  /* ---- 対応状況: 水平線の上を進む日で段階を示す ---- */
  .status {
    list-style: none;
    margin: 0 0 16px;
    padding: 0;
    border-top: 1px solid var(--line-strong);
  }
  .status > li {
    display: grid;
    gap: 14px 40px;
    padding: 22px 0;
    border-bottom: 1px solid var(--line);
    align-items: start;
    scroll-margin-top: 72px;
  }
  @media (min-width: 860px) {
    .status > li {
      grid-template-columns: 12em 13em minmax(0, 1fr);
    }
  }
  .status h4 {
    font-family: var(--font-serif);
    font-weight: 600;
    font-size: 1.25rem;
    line-height: 1.4;
    letter-spacing: 0.02em;
    margin: 0;
  }
  .req {
    margin: 2px 0 0;
    font-size: 0.75rem;
    color: var(--muted);
  }
  .pf-body {
    min-width: 0;
  }
  .pf-body p {
    margin: 0;
    font-size: 0.9375rem;
  }
  .pf-body .small {
    margin-top: 8px;
    font-size: 0.8125rem;
    color: var(--muted);
  }
  .pf-body :global(.example) {
    margin: 12px 0 0;
  }
  .track {
    list-style: none;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    margin: 0;
    padding: 12px 0 0;
    max-width: 15em;
  }
  .track li {
    position: relative;
    padding-top: 9px;
    border-top: 1px solid var(--line);
    font-size: 0.6875rem;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  .track li.on {
    border-top-color: var(--fg);
    color: var(--fg);
  }
  /* 通過した段階は線上の小さな印、現在の段階は水平線に掛かる日 */
  .track li.on::before {
    content: '';
    position: absolute;
    left: 0;
    top: -3px;
    width: 1px;
    height: 5px;
    background: var(--fg);
  }
  .track li.now::before {
    left: 0;
    top: -11px;
    width: 20px;
    height: 10px;
    border-radius: 10px 10px 0 0;
    background: var(--sun);
  }
  .track li.now {
    font-weight: 600;
  }

  /* ---- プライバシー: 夜の海の帯 ---- */
  .sea {
    margin-top: clamp(80px, 11vw, 136px);
    padding: clamp(64px, 9vw, 104px) 0 clamp(72px, 10vw, 112px);
    background: var(--sea);
    color: var(--sea-fg);
    --focus: #f3d98f;
  }
  .sea a {
    color: var(--sea-fg);
  }
  .sea .eyebrow {
    color: var(--sea-muted);
  }
  .sea .eyebrow::before {
    background: #f3d98f;
    box-shadow: 0 1px 0 var(--sea-fg);
  }
  .sea h2 span {
    display: inline-block;
  }
  .sea h2 {
    margin-top: 14px;
    font-size: clamp(1.875rem, 5.4vw, 3.25rem);
    line-height: 1.5;
  }
  /* 端末の中と外の図 */
  .inout {
    display: grid;
    margin-top: 44px;
    font-size: 0.8125rem;
    color: var(--sea-muted);
  }
  .inout p {
    margin: 0;
  }
  .device,
  .outside {
    padding: 16px 18px 18px;
    border: 1px solid var(--sea-line);
  }
  .device {
    border-color: var(--sea-fg);
  }
  .cap {
    font-size: 0.6875rem;
    letter-spacing: 0.14em;
  }
  .flow {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 10px !important;
    font-family: var(--font-serif);
    font-size: 1.125rem;
    color: var(--sea-fg);
    white-space: nowrap;
  }
  .flow i {
    flex: 1;
    max-width: 48px;
    height: 1px;
    background: var(--sea-muted);
  }
  .wire {
    display: grid;
    align-content: center;
    gap: 4px;
    padding: 14px 18px;
    border-left: 1px dashed var(--sea-muted);
    margin-left: 28px;
  }
  .none {
    margin-top: 10px !important;
    font-family: var(--font-serif);
    font-size: 1.125rem;
    color: var(--sea-fg);
  }
  @media (min-width: 860px) {
    .inout {
      grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 0.85fr);
    }
    .wire {
      margin: 0;
      border-left: 0;
      padding: 0 20px;
      text-align: center;
      background: linear-gradient(var(--sea-muted), var(--sea-muted)) center / 100% 1px no-repeat;
      background-image: repeating-linear-gradient(90deg, var(--sea-muted) 0 6px, transparent 6px 12px);
      background-size: 100% 1px;
      background-position: center;
      background-repeat: no-repeat;
      align-content: space-between;
      padding-block: 10px;
    }
  }
  .sea-list {
    list-style: none;
    padding: 0;
    margin: 40px 0 0;
    display: grid;
    gap: 0 40px;
  }
  @media (min-width: 760px) {
    .sea-list {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  .sea-list li {
    padding: 18px 0 20px;
    border-top: 1px solid var(--sea-line);
    font-size: 0.9375rem;
    color: var(--sea-muted);
  }
  .sea-more {
    font-size: 0.9375rem;
    margin: 24px 0 0;
  }
  .fullaccess {
    display: grid;
    gap: 32px 56px;
    margin-top: 72px;
    padding-top: 40px;
    border-top: 1px solid var(--sea-line);
    align-items: start;
  }
  @media (min-width: 860px) {
    .fullaccess {
      grid-template-columns: minmax(0, 1fr) 320px;
    }
  }
  .fullaccess h3 {
    font-family: var(--font-serif);
    font-weight: 600;
    font-size: 1.375rem;
    margin: 0 0 12px;
  }
  .fullaccess p,
  .fullaccess li {
    font-size: 0.9375rem;
    color: var(--sea-muted);
  }
  .fullaccess strong {
    color: var(--sea-fg);
    text-decoration: underline 2px #f3d98f;
    text-underline-offset: 0.3em;
  }
  .fullaccess ul {
    padding-left: 1.2em;
  }
  .settings {
    border: 1px solid var(--sea-line);
    padding: 14px 16px;
    font-size: 0.875rem;
  }
  .settings .path {
    margin: 0 0 10px;
    font-size: 0.75rem;
    color: var(--sea-muted);
  }
  .settings .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 0;
    border-top: 1px solid var(--sea-line);
  }
  .toggle {
    width: 38px;
    height: 22px;
    border-radius: 11px;
    background: var(--sea-line);
    position: relative;
  }
  .toggle.on {
    background: #f3d98f;
  }
  .toggle::after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--sea);
  }
  .toggle.on::after {
    left: 19px;
  }
  .settings .why {
    margin: 8px 0 0;
    font-size: 0.75rem;
    color: var(--sea-muted);
  }

  /* ---- 2 段組の節 ---- */
  .split {
    display: grid;
    gap: 32px 64px;
    align-items: center;
  }
  @media (min-width: 860px) {
    .split {
      grid-template-columns: minmax(0, 1fr) 360px;
    }
  }
  .split p {
    max-width: 38em;
  }

  /* ---- 12 キーの見本 ---- */
  .kb {
    display: grid;
    grid-template-columns: 1fr 1.2fr 1.2fr 1.2fr 1fr;
    grid-auto-rows: 46px;
    gap: 6px;
    padding: 8px;
    background: var(--kb-bg);
    border-radius: 4px;
  }
  .k {
    position: relative;
    display: grid;
    place-items: center;
    background: var(--key-bg);
    border-radius: 6px;
    box-shadow: 0 1px 0 rgba(0, 0, 0, 0.18);
    font-size: 1.0625rem;
  }
  .k.fn {
    background: var(--key-fn-bg);
    font-size: 0.75rem;
  }
  .k.small {
    font-size: 0.8125rem;
  }
  .k.accent {
    background: var(--key-accent-bg);
    color: var(--key-accent-fg);
    font-size: 0.75rem;
  }
  .k.tall {
    grid-row: span 2;
  }
  .flick {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    z-index: 1;
  }
  .flick i {
    position: absolute;
    font-style: normal;
    font-size: 0.6875rem;
    color: var(--muted);
  }
  .flick .u {
    top: 1px;
  }
  .flick .d {
    bottom: 1px;
  }
  .flick .l {
    left: 6px;
  }
  .flick .r {
    right: 6px;
  }
</style>
