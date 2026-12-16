<script lang="ts">
  import '../app.css'
  import { onNavigate } from '$app/navigation'
  import { page } from '$app/state'
  import { enableGentleInertia } from '$lib/motion'
  import { REPO_URL } from '$lib/site'
  import Logo from '$lib/components/site/Logo.svelte'

  let { children } = $props()

  // ホーム内で完結する見出し（スクロール位置に応じてハイライトを切り替える）
  const homeNav = [
    { id: 'download', href: '/#download', label: 'ダウンロード' },
    { id: 'features', href: '/#features', label: '特徴' },
    { id: 'capabilities', href: '/#capabilities', label: '機能' }
  ] as const

  // 独立ページへの導線（プライバシー・リファレンス等はフッターに集約）
  const pageNav = [
    { href: '/beta', label: '外部テスト' },
    { href: '/support', label: 'サポート' }
  ] as const

  const isHome = $derived(page.url.pathname === '/')
  // 編集ページは画面いっぱいを使うので、フッターの装飾と慣性スクロールを省く
  const isTool = $derived(page.url.pathname.startsWith('/custom-keyboard'))
  const isCurrentPage = (href: string) => page.url.pathname.replace(/\/$/, '') === href.replace(/\/$/, '')

  // ホーム表示中に現在見ているセクション ID（冒頭ヒーロー付近では null）
  let activeSection = $state<string | null>(null)

  // ページ遷移アニメーション（View Transitions API 対応ブラウザのみ。同一ページのハッシュ移動は除外）
  onNavigate((navigation) => {
    if (typeof document === 'undefined' || !('startViewTransition' in document)) return
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const fromPath = navigation.from?.url.pathname
    const toPath = navigation.to?.url.pathname
    if (!toPath || fromPath === toPath) return

    return new Promise<void>((resolve) => {
      document.startViewTransition(async () => {
        resolve()
        await navigation.complete
      })
    })
  })

  // 軽めの慣性スクロール（ツール画面を除く通常ページのみ）
  $effect(() => {
    if (isTool) return
    return enableGentleInertia()
  })

  // ホーム内セクションの現在位置に応じてヘッダーのハイライトを随時更新する
  $effect(() => {
    if (!isHome) {
      activeSection = null
      return
    }

    let raf = 0
    const updateActive = () => {
      raf = 0
      const threshold = 140
      let current: string | null = null
      for (const item of homeNav) {
        const el = document.getElementById(item.id)
        if (!el) continue
        if (el.getBoundingClientRect().top <= threshold) {
          current = item.id
        }
      }
      activeSection = current
    }

    const schedule = () => {
      if (!raf) raf = requestAnimationFrame(updateActive)
    }

    updateActive()
    window.addEventListener('scroll', schedule, { passive: true })
    window.addEventListener('resize', schedule, { passive: true })

    return () => {
      if (raf) cancelAnimationFrame(raf)
      window.removeEventListener('scroll', schedule)
      window.removeEventListener('resize', schedule)
    }
  })
</script>

<a class="skip-link" href="#main">本文へ移動</a>

<header class="site-header">
  <div class="inner" class:wide={isTool}>
    <a class="brand" href="/" aria-label="Nagi ホーム">
      <Logo />
    </a>
    <nav aria-label="メインメニュー">
      <ul class="nav">
        {#each homeNav as item (item.id)}
          <li>
            <a
              href={item.href}
              aria-current={isHome && activeSection === item.id ? 'location' : undefined}
            >
              {item.label}
            </a>
          </li>
        {/each}
        {#each pageNav as item (item.href)}
          <li>
            <a href={item.href} aria-current={isCurrentPage(item.href) ? 'page' : undefined}>
              {item.label}
            </a>
          </li>
        {/each}
        <li class="nav-ext">
          <a href="/custom-keyboard" target="_blank" rel="noopener">
            <span>カスタムキーボード</span>
            <svg
              class="ext-icon"
              width="12"
              height="12"
              viewBox="0 0 12 12"
              fill="none"
              stroke="currentColor"
              stroke-width="1.35"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d="M5 2.5H2.5v7h7V7" />
              <path d="M7 2.5h2.5V5" />
              <path d="M5.25 6.75 9.5 2.5" />
            </svg>
            <span class="sr-only">（新しいタブで開く）</span>
          </a>
        </li>
      </ul>
    </nav>
  </div>
</header>

<div id="main" tabindex="-1">
  {@render children()}
</div>

<footer class="site-footer" class:tool={isTool}>
  <div class="inner">
    {#if !isTool}
      <div class="mark"><Logo size="1.75rem" /></div>
    {/if}
    <div class="sign">
      <p class="word"><span>なぎ</span>【凪】</p>
      <p class="def">風がやみ、波が静まること。</p>
    </div>
    <p class="about">
      Nagi は個人で開発しているオープンソースの日本語入力システムです。<br />
      コードのライセンスは MIT OR Apache-2.0 です（<a href={REPO_URL} rel="noopener">ソースコード</a>）。
    </p>
    <ul class="links">
      <li><a href="/#download">ダウンロード</a></li>
      <li><a href="/beta">外部テストについて</a></li>
      <li><a href="/support">サポート</a></li>
      <li><a href="/privacy">プライバシーポリシー</a></li>
      <li><a href="/custom-keyboard" target="_blank" rel="noopener">カスタムキーボード</a></li>
      <li><a href="/reference">リファレンス</a></li>
      <li><a href="/code-signing">コード署名ポリシー</a></li>
      <li><a href={REPO_URL} rel="noopener">GitHub</a></li>
    </ul>
  </div>
</footer>

<style>
  .site-header {
    position: sticky;
    top: 0;
    z-index: 10;
    background: color-mix(in srgb, var(--bg) 86%, transparent);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
  }
  .inner {
    max-width: var(--wrap);
    margin: 0 auto;
    padding: 0 var(--gutter);
    box-sizing: border-box;
  }
  .inner.wide {
    max-width: none;
  }
  .site-header .inner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px 24px;
    min-height: 56px;
    flex-wrap: wrap;
  }
  .brand {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    color: var(--fg);
    text-decoration: none;
    padding: 6px 0;
  }
  .nav {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    align-items: center;
    gap: 2px 22px;
    flex-wrap: wrap;
  }
  .nav a {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 10px 0;
    color: var(--muted);
    text-decoration: none;
    font-size: 0.875rem;
    transition: color 180ms ease;
  }
  .nav a:hover {
    color: var(--fg);
  }
  .nav a[aria-current] {
    color: var(--fg);
  }
  /* 現在のページ・位置は、変換中の文節のような太い下線で滑らかに示す */
  .nav a::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 4px;
    height: 2px;
    background: var(--fg);
    transform: scaleX(0);
    transform-origin: left center;
    transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .nav a[aria-current]::after {
    transform: scaleX(1);
  }
  .nav-ext {
    padding-left: 16px;
    border-left: 1px solid var(--line);
  }
  .ext-icon {
    flex-shrink: 0;
    opacity: 0.72;
    transition: transform 180ms ease, opacity 180ms ease;
  }
  .nav-ext a:hover .ext-icon {
    opacity: 1;
    transform: translate(1px, -1px);
  }
  /* 狭い画面ではメニューを 1 行に収め、はみ出す分は横スクロールにする */
  @media (max-width: 640px) {
    .site-header .inner {
      padding-top: 4px;
      min-height: 0;
    }
    nav {
      width: calc(100% + var(--gutter) * 2);
      margin: 0 calc(var(--gutter) * -1);
      overflow-x: auto;
      scrollbar-width: none;
    }
    .nav {
      flex-wrap: nowrap;
      gap: 0 18px;
      padding: 0 var(--gutter);
      white-space: nowrap;
    }
    .nav a {
      padding: 8px 0 10px;
    }
    .nav-ext {
      padding-left: 14px;
    }
  }

  .site-footer {
    margin-top: clamp(88px, 12vw, 144px);
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: 0.875rem;
  }
  .site-footer.tool {
    margin-top: 0;
    border-top: 1px solid var(--line);
  }
  .site-footer .inner {
    display: grid;
    gap: 20px 48px;
    grid-template-columns: minmax(0, 1fr);
    padding-top: 40px;
    padding-bottom: 44px;
  }
  .mark {
    grid-column: 1 / -1;
    padding-bottom: 8px;
  }
  .site-footer.tool .inner {
    padding-top: 28px;
  }
  @media (min-width: 760px) {
    .site-footer .inner {
      grid-template-columns: auto minmax(0, 1fr) auto;
      align-items: start;
    }
  }
  .sign p {
    margin: 0;
    line-height: 1.6;
  }
  .word {
    font-family: var(--font-serif);
    color: var(--fg);
    font-size: 1rem;
  }
  .word span {
    font-weight: 600;
  }
  .def {
    margin-top: 4px !important;
    font-size: 0.8125rem;
  }
  .about {
    margin: 0;
    line-height: 1.8;
  }
  .links {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 20px;
  }
  @media (min-width: 760px) {
    .links {
      flex-direction: column;
      gap: 4px;
    }
  }
  .links a {
    color: var(--muted);
    text-decoration: none;
  }
  .links a:hover {
    color: var(--fg);
    text-decoration: underline;
  }
</style>
