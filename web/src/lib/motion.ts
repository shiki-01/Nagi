/**
 * サイト共通の控えめな動き（慣性スクロール・アコーディオン開閉）。
 * いずれも prefers-reduced-motion: reduce を尊重し、ツール画面や内部スクロールには干渉しない。
 */

const REDUCED_QUERY = '(prefers-reduced-motion: reduce)'

function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined' && window.matchMedia(REDUCED_QUERY).matches
}

/** イベント発生元の祖先に独自の縦スクロール領域があるか判定する。 */
function hasScrollableAncestor(el: Element | null): boolean {
  let cur = el
  while (cur && cur !== document.body && cur !== document.documentElement) {
    const style = getComputedStyle(cur)
    const overflowY = style.overflowY
    if ((overflowY === 'auto' || overflowY === 'scroll') && cur.scrollHeight > cur.clientHeight + 1) {
      return true
    }
    cur = cur.parentElement
  }
  return false
}

/**
 * 軽めのスムーズスクロールを有効にする（クリーンアップ関数を返す）。
 * ホイール入力を目標位置へフレームレート非依存の指数減衰で追従させ、
 * スクロールを終えたあとに少しだけ滑らかに減速して止まる手触りにする。
 */
export function enableGentleInertia(): () => void {
  if (typeof window === 'undefined') return () => {}

  let currentY = window.scrollY
  let targetY = window.scrollY
  let rafId = 0
  let lastTime = 0

  // 減衰係数（大きいほど早く止まる。10 前後で「少しだけ滑って止まる」軽めの効き）
  const DAMPING = 10

  const stop = () => {
    if (rafId) {
      cancelAnimationFrame(rafId)
      rafId = 0
    }
    lastTime = 0
  }

  const tick = (now: number) => {
    const dt = lastTime ? Math.min((now - lastTime) / 1000, 0.05) : 1 / 60
    lastTime = now

    const diff = targetY - currentY
    if (Math.abs(diff) < 0.25) {
      window.scrollTo({ top: targetY, behavior: 'instant' })
      currentY = targetY
      rafId = 0
      lastTime = 0
      return
    }

    const alpha = 1 - Math.exp(-DAMPING * dt)
    currentY += diff * alpha
    // html { scroll-behavior: smooth } と干渉しないよう instant で位置を更新する
    window.scrollTo({ top: currentY, behavior: 'instant' })
    rafId = requestAnimationFrame(tick)
  }

  const onWheel = (e: WheelEvent) => {
    if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return
    if (prefersReducedMotion()) return
    // 横スクロール主体や内部の独立スクロール領域には干渉しない
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return
    if (e.deltaY === 0) return
    if (hasScrollableAncestor(e.target as Element | null)) return

    e.preventDefault()

    const step =
      e.deltaMode === 1
        ? e.deltaY * 32
        : e.deltaMode === 2
          ? e.deltaY * window.innerHeight * 0.85
          : e.deltaY

    if (!rafId) {
      currentY = window.scrollY
      targetY = currentY
    }

    const maxScroll = Math.max(0, document.documentElement.scrollHeight - window.innerHeight)
    targetY = Math.min(maxScroll, Math.max(0, targetY + step))

    if (!rafId) {
      lastTime = 0
      rafId = requestAnimationFrame(tick)
    }
  }

  // キーボード・スクロールバー操作・タッチ・アンカー移動時は即座に追従を解除する
  const onInterrupt = () => {
    stop()
    currentY = window.scrollY
    targetY = currentY
  }

  window.addEventListener('wheel', onWheel, { passive: false })
  window.addEventListener('pointerdown', onInterrupt, { passive: true })
  window.addEventListener('keydown', onInterrupt, { passive: true })
  window.addEventListener('touchstart', onInterrupt, { passive: true })
  window.addEventListener('hashchange', onInterrupt, { passive: true })

  return () => {
    stop()
    window.removeEventListener('wheel', onWheel)
    window.removeEventListener('pointerdown', onInterrupt)
    window.removeEventListener('keydown', onInterrupt)
    window.removeEventListener('touchstart', onInterrupt)
    window.removeEventListener('hashchange', onInterrupt)
  }
}

/**
 * <details> 要素の開閉を滑らかにする Svelte action。
 * summary クリック時に高さをアニメーションし、完了後に open 属性とスタイルを整える。
 */
export function accordion(details: HTMLDetailsElement) {
  const summary = details.querySelector<HTMLElement>(':scope > summary')
  if (!summary) return {}

  let anim: Animation | null = null
  let isClosing = false
  let isExpanding = false

  const cleanup = (open: boolean) => {
    details.open = open
    anim = null
    isClosing = false
    isExpanding = false
    details.style.height = ''
    details.style.overflow = ''
  }

  const shrink = () => {
    isClosing = true
    const startHeight = `${details.offsetHeight}px`
    const endHeight = `${summary.offsetHeight}px`
    if (anim) anim.cancel()
    details.style.overflow = 'hidden'
    anim = details.animate(
      { height: [startHeight, endHeight] },
      { duration: 180, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }
    )
    anim.onfinish = () => cleanup(false)
    anim.oncancel = () => {
      isClosing = false
    }
  }

  const expand = () => {
    isExpanding = true
    const startHeight = `${details.offsetHeight}px`
    details.style.height = startHeight
    details.style.overflow = 'hidden'
    details.open = true

    requestAnimationFrame(() => {
      const endHeight = `${details.scrollHeight}px`
      if (anim) anim.cancel()
      anim = details.animate(
        { height: [startHeight, endHeight] },
        { duration: 220, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }
      )
      anim.onfinish = () => cleanup(true)
      anim.oncancel = () => {
        isExpanding = false
      }
    })
  }

  const onClick = (e: MouseEvent) => {
    if (prefersReducedMotion()) return
    e.preventDefault()
    if (isClosing || !details.open) {
      expand()
    } else if (isExpanding || details.open) {
      shrink()
    }
  }

  summary.addEventListener('click', onClick)
  return {
    destroy() {
      summary.removeEventListener('click', onClick)
      if (anim) anim.cancel()
    }
  }
}
