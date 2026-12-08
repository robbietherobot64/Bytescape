import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Pause,
  Play,
  RotateCcw,
  Volume2,
  VolumeX,
} from 'lucide-react'
import { MazeEngine, type GameMode, type PlayState } from '../game/engine'
import type { DirectionName } from '../game/maze'

const clamp = (value: number) => Math.max(0, Math.min(1, value))
const KEY_DIRECTIONS: Record<string, DirectionName> = {
  ArrowUp: 'up',
  w: 'up',
  W: 'up',
  ArrowRight: 'right',
  d: 'right',
  D: 'right',
  ArrowDown: 'down',
  s: 'down',
  S: 'down',
  ArrowLeft: 'left',
  a: 'left',
  A: 'left',
}

type Handoff = 'none' | 'escape' | 'flight' | 'done'

type HoldDirectionButtonProps = {
  direction: DirectionName
  className: string
  label: string
  children: ReactNode
  onHold: (direction: DirectionName) => void
  onRelease: (direction: DirectionName) => void
}

function HoldDirectionButton({ direction, className, label, children, onHold, onRelease }: HoldDirectionButtonProps) {
  return (
    <button
      type="button"
      className={className}
      aria-label={label}
      onPointerDown={(event) => {
        event.preventDefault()
        event.currentTarget.setPointerCapture(event.pointerId)
        onHold(direction)
      }}
      onPointerUp={(event) => {
        event.preventDefault()
        onRelease(direction)
      }}
      onPointerCancel={() => onRelease(direction)}
      onLostPointerCapture={() => onRelease(direction)}
      onContextMenu={(event) => event.preventDefault()}
    >
      {children}
    </button>
  )
}

export default function MazeIntro() {
  const sectionRef = useRef<HTMLElement>(null)
  const stageRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const engineRef = useRef<MazeEngine | null>(null)
  const modeRef = useRef<GameMode>('scroll')
  const handoffRef = useRef<Handoff>('none')
  const escapeCompletedRef = useRef(false)
  const lastScrollYRef = useRef(0)
  const timersRef = useRef<number[]>([])
  const flightLayerRef = useRef<HTMLDivElement | null>(null)
  const flightAnimationsRef = useRef<Animation[]>([])
  const flightIdRef = useRef(0)
  const landingScrollYRef = useRef<number | null>(null)
  const landingSettleTimerRef = useRef<number | null>(null)
  const engagedRef = useRef(false)
  const lockedRef = useRef(false)
  const skippedRef = useRef(false)
  const replayingRef = useRef(false)
  const lastTouchYRef = useRef<number | null>(null)
  const [mode, setMode] = useState<GameMode>('scroll')
  const [playState, setPlayState] = useState<PlayState>('idle')
  const [progress, setProgress] = useState(0)
  const [handoff, setHandoff] = useState<Handoff>('none')
  const [soundEnabled, setSoundEnabled] = useState(false)
  const [locked, setLocked] = useState(false)

  const updateHandoff = useCallback((value: Handoff) => {
    handoffRef.current = value
    setHandoff(value)
  }, [])

  const releaseMainLanding = useCallback((snap = false) => {
    if (landingSettleTimerRef.current !== null) {
      window.clearTimeout(landingSettleTimerRef.current)
      landingSettleTimerRef.current = null
    }
    const landingScrollY = landingScrollYRef.current
    landingScrollYRef.current = null
    if (snap && landingScrollY !== null) {
      window.scrollTo({ top: landingScrollY, behavior: 'instant' })
    }
  }, [])

  const lockMainLanding = useCallback((main: HTMLElement) => {
    // Land on the main page itself, not the root's anchor padding. Otherwise a
    // thin strip of the sticky maze remains visible above the site's top line.
    const mainDocumentTop = main.getBoundingClientRect().top + window.scrollY
    window.scrollTo({ top: mainDocumentTop, behavior: 'instant' })
    landingScrollYRef.current = window.scrollY
  }, [])

  const settleMainLanding = useCallback((main: HTMLElement | null, delay = 80) => {
    if (main) lockMainLanding(main)
    if (landingSettleTimerRef.current !== null) window.clearTimeout(landingSettleTimerRef.current)
    landingSettleTimerRef.current = window.setTimeout(() => releaseMainLanding(true), delay)
  }, [lockMainLanding, releaseMainLanding])

  const clearFlight = useCallback(() => {
    flightIdRef.current += 1
    releaseMainLanding()
    flightAnimationsRef.current.forEach((animation) => animation.cancel())
    flightAnimationsRef.current = []
    flightLayerRef.current?.remove()
    flightLayerRef.current = null
    document.getElementById('bytescape-title')?.classList.remove('is-receiving')
  }, [releaseMainLanding])

  const flyEscapeToTitle = useCallback(() => {
    clearFlight()
    const main = document.getElementById('main')
    const title = document.getElementById('bytescape-title')
    const sourceLetters = Array.from(stageRef.current?.querySelectorAll<HTMLElement>('.handoff-escape-letter') ?? [])
    const targetLetters = Array.from(title?.querySelectorAll<HTMLElement>('.title-letter') ?? [])
    if (!main || !title || sourceLetters.length !== 6 || targetLetters.length !== 9) {
      settleMainLanding(main, 120)
      title?.focus({ preventScroll: true })
      updateHandoff('done')
      return
    }

    const flightId = flightIdRef.current
    const sourceRects = sourceLetters.map((letter) => letter.getBoundingClientRect())
    lockMainLanding(main)
    title.focus({ preventScroll: true })
    const targetRects = targetLetters.map((letter) => letter.getBoundingClientRect())
    updateHandoff('flight')
    title.classList.add('is-receiving')

    const layer = document.createElement('div')
    layer.className = 'escape-flight'
    layer.setAttribute('aria-hidden', 'true')
    flightLayerRef.current = layer

    const animations = targetLetters.map((targetLetter, index) => {
      const targetRect = targetRects[index]
      const targetStyle = getComputedStyle(targetLetter)
      const letter = document.createElement('span')
      letter.className = 'escape-flight-letter'
      letter.textContent = targetLetter.textContent
      Object.assign(letter.style, {
        left: `${targetRect.left}px`,
        top: `${targetRect.top}px`,
        width: `${targetRect.width}px`,
        height: `${targetRect.height}px`,
        color: targetStyle.color,
        fontFamily: targetStyle.fontFamily,
        fontSize: targetStyle.fontSize,
        fontWeight: targetStyle.fontWeight,
        lineHeight: targetStyle.lineHeight,
        textShadow: targetStyle.textShadow,
      })
      layer.appendChild(letter)

      const sourceRect = index >= 3 ? sourceRects[index - 3] : null
      const initialTransform = sourceRect
        ? `translate(${sourceRect.left - targetRect.left}px, ${sourceRect.top - targetRect.top}px) scale(${sourceRect.width / targetRect.width}, ${sourceRect.height / targetRect.height})`
        : `translate(${-42 - index * 18}px, ${targetRect.height * 0.45}px) scale(0.72)`
      return letter.animate(
        [
          { transform: initialTransform, opacity: sourceRect ? 1 : 0 },
          { transform: 'translate(0px, 0px) scale(1, 1)', opacity: 1 },
        ],
        {
          duration: sourceRect ? 760 : 620,
          delay: sourceRect ? 0 : 120 + index * 70,
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          fill: 'forwards',
        },
      )
    })

    document.body.appendChild(layer)
    flightAnimationsRef.current = animations
    void Promise.allSettled(animations.map((animation) => animation.finished)).then(() => {
      if (flightIdRef.current !== flightId) return
      title.classList.remove('is-receiving')
      layer.remove()
      flightLayerRef.current = null
      flightAnimationsRef.current = []
      settleMainLanding(main)
      updateHandoff('done')
    })
  }, [clearFlight, lockMainLanding, settleMainLanding, updateHandoff])

  const switchToScroll = useCallback((suppressHandoff = false) => {
    timersRef.current.forEach(window.clearTimeout)
    timersRef.current = []
    clearFlight()
    escapeCompletedRef.current = suppressHandoff
    if (suppressHandoff) skippedRef.current = true
    modeRef.current = 'scroll'
    setMode('scroll')
    updateHandoff('none')
    engineRef.current?.setScrollMode()
  }, [clearFlight, updateHandoff])

  const completeEscape = useCallback(() => {
    if (handoffRef.current !== 'none' || escapeCompletedRef.current) return
    escapeCompletedRef.current = true
    const main = document.getElementById('main')
    const title = document.getElementById('bytescape-title')
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    if (engagedRef.current && !skippedRef.current && !reduced) {
      lockedRef.current = true
      setLocked(true)
    }
    if (reduced) {
      settleMainLanding(main, 120)
      title?.focus({ preventScroll: true })
      updateHandoff('done')
      return
    }
    updateHandoff('escape')
    const delay = modeRef.current === 'play' ? 280 : 0
    timersRef.current.push(window.setTimeout(flyEscapeToTitle, delay))
  }, [flyEscapeToTitle, settleMainLanding, updateHandoff])

  useEffect(() => {
    if (!canvasRef.current) return
    const engine = new MazeEngine(canvasRef.current, {
      onState: setPlayState,
      onCaught: () => undefined,
      onWin: completeEscape,
    })
    engineRef.current = engine
    ;(window as unknown as { __gameProbe: () => unknown }).__gameProbe = () => engine.getProbe()
    ;(window as unknown as { __MAZE_READY__: boolean }).__MAZE_READY__ = true
    const observer = new IntersectionObserver(([entry]) => engine.setActive(entry.isIntersecting), {
      threshold: 0.01,
    })
    if (stageRef.current) observer.observe(stageRef.current)
    return () => {
      observer.disconnect()
      engine.destroy()
      engineRef.current = null
      timersRef.current.forEach(window.clearTimeout)
      timersRef.current = []
      clearFlight()
    }
  }, [clearFlight, completeEscape])

  useEffect(() => {
    const lockEngaged = () => lockedRef.current && !skippedRef.current
    const preventWheelOrTouch = (event: Event) => {
      if (event.type === 'touchstart') {
        const touch = (event as TouchEvent).touches[0]
        lastTouchYRef.current = touch ? touch.clientY : null
        return
      }
      if (landingScrollYRef.current !== null) {
        event.preventDefault()
        return
      }
      if (!lockEngaged()) return
      if (event instanceof WheelEvent) {
        if (event.deltaY < 0) event.preventDefault()
        return
      }
      if (event instanceof TouchEvent) {
        const touch = event.touches[0]
        const previousY = lastTouchYRef.current
        if (touch) lastTouchYRef.current = touch.clientY
        if (touch && previousY !== null && touch.clientY < previousY) event.preventDefault()
      }
    }
    const preventScrollKey = (event: KeyboardEvent) => {
      if (landingScrollYRef.current !== null) {
        if (['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'PageDown', 'PageUp', 'Home', 'End', ' ', 'Spacebar'].includes(event.key)) {
          event.preventDefault()
        }
        return
      }
      if (!lockEngaged()) return
      if (!['ArrowUp', 'PageUp', 'Home'].includes(event.key)) return
      const target = event.target instanceof HTMLElement ? event.target : null
      if (target && target.closest('button, a, input, textarea, select')) return
      event.preventDefault()
    }
    const enforceScroll = () => {
      const landingScrollY = landingScrollYRef.current
      if (landingScrollY !== null) {
        if (Math.abs(window.scrollY - landingScrollY) > 0.5) {
          window.scrollTo({ top: landingScrollY, behavior: 'instant' })
        }
        return
      }
      if (!lockEngaged() || handoffRef.current !== 'done') return
      const main = document.getElementById('main')
      if (!main) return
      const min = main.getBoundingClientRect().top + window.scrollY
      if (window.scrollY < min - 0.5) window.scrollTo({ top: min, behavior: 'instant' })
    }
    // Cancel new upward gestures and correct any already-queued momentum while
    // the landing gate is active or the completed maze is locked. The scroll
    // listener also covers scrollbar drags and programmatic/native anchoring.
    window.addEventListener('wheel', preventWheelOrTouch, { capture: true, passive: false })
    window.addEventListener('touchmove', preventWheelOrTouch, { capture: true, passive: false })
    window.addEventListener('touchstart', preventWheelOrTouch, { capture: true, passive: true })
    window.addEventListener('keydown', preventScrollKey, { capture: true })
    window.addEventListener('scroll', enforceScroll, { passive: true })
    return () => {
      window.removeEventListener('wheel', preventWheelOrTouch, { capture: true })
      window.removeEventListener('touchmove', preventWheelOrTouch, { capture: true })
      window.removeEventListener('touchstart', preventWheelOrTouch, { capture: true })
      window.removeEventListener('keydown', preventScrollKey, { capture: true })
      window.removeEventListener('scroll', enforceScroll)
    }
  }, [])

  useEffect(() => {
    let scheduled = false
    const update = () => {
      scheduled = false
      const section = sectionRef.current
      if (!section) return
      const rect = section.getBoundingClientRect()
      const distance = Math.max(1, section.offsetHeight - window.innerHeight)
      const nextProgress = clamp(-rect.top / distance)
      const currentScrollY = window.scrollY
      const scrollingUp = currentScrollY < lastScrollYRef.current - 0.5
      lastScrollYRef.current = currentScrollY
      setProgress(nextProgress)
      engineRef.current?.setProgress(nextProgress)
      if (!skippedRef.current && nextProgress > 0.02 && nextProgress < 0.9) engagedRef.current = true
      if (replayingRef.current && currentScrollY < 16) replayingRef.current = false

      // Only an upward return to the top clears a completed handoff. The win
      // sequence itself starts scrolling downward from zero, so it must not
      // cancel its own ESCAPE → BYTESCAPE transition on the first scroll frame.
      if (handoffRef.current !== 'none' && currentScrollY < 16 && scrollingUp) {
        escapeCompletedRef.current = false
        updateHandoff('none')
        modeRef.current = 'scroll'
        setMode('scroll')
        engineRef.current?.setScrollMode()
      } else if (modeRef.current === 'play' && handoffRef.current === 'none' && currentScrollY > 16) {
        modeRef.current = 'scroll'
        setMode('scroll')
        engineRef.current?.setScrollMode()
        engineRef.current?.setProgress(nextProgress)
      }

      if (modeRef.current === 'scroll' && handoffRef.current === 'none' && !replayingRef.current && nextProgress >= 0.94) {
        completeEscape()
      }
    }
    const onScroll = () => {
      if (scheduled) return
      scheduled = true
      requestAnimationFrame(update)
    }
    update()
    window.addEventListener('scroll', onScroll, { passive: true })
    window.addEventListener('resize', onScroll)
    return () => {
      window.removeEventListener('scroll', onScroll)
      window.removeEventListener('resize', onScroll)
    }
  }, [completeEscape, updateHandoff])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (modeRef.current !== 'play' || handoffRef.current !== 'none') return
      const direction = KEY_DIRECTIONS[event.key]
      if (direction) {
        event.preventDefault()
        engineRef.current?.setInput(direction)
        return
      }
      if (event.key === 'p' || event.key === 'P' || event.key === ' ') {
        event.preventDefault()
        engineRef.current?.togglePause()
      } else if (event.key === 'Escape') {
        event.preventDefault()
        engineRef.current?.togglePause()
      } else if (event.key === 'r' || event.key === 'R') {
        event.preventDefault()
        engineRef.current?.startPlay()
      }
    }
    const onKeyUp = (event: KeyboardEvent) => {
      if (modeRef.current !== 'play') return
      const direction = KEY_DIRECTIONS[event.key]
      if (!direction) return
      event.preventDefault()
      engineRef.current?.releaseInput(direction)
    }
    const releaseAll = () => engineRef.current?.releaseAllInputs()
    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('keyup', onKeyUp)
    window.addEventListener('blur', releaseAll)
    return () => {
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('keyup', onKeyUp)
      window.removeEventListener('blur', releaseAll)
    }
  }, [])

  const startPlay = () => {
    timersRef.current.forEach(window.clearTimeout)
    timersRef.current = []
    clearFlight()
    escapeCompletedRef.current = false
    updateHandoff('none')
    window.scrollTo({ top: 0, behavior: 'auto' })
    setProgress(0)
    engagedRef.current = true
    modeRef.current = 'play'
    setMode('play')
    engineRef.current?.startPlay()
    canvasRef.current?.focus({ preventScroll: true })
  }

  const replayMaze = () => {
    lockedRef.current = false
    setLocked(false)
    skippedRef.current = false
    replayingRef.current = true
    escapeCompletedRef.current = false
    updateHandoff('none')
    modeRef.current = 'scroll'
    setMode('scroll')
    engineRef.current?.setScrollMode()
    engineRef.current?.setProgress(0)
    setProgress(0)
    window.scrollTo({ top: 0, behavior: 'smooth' })
  }

  const toggleSound = () => {
    const next = !soundEnabled
    setSoundEnabled(next)
    engineRef.current?.audio.setEnabled(next)
  }

  const setDirection = (direction: DirectionName) => engineRef.current?.setInput(direction)
  const releaseDirection = (direction: DirectionName) => engineRef.current?.releaseInput(direction)
  const autoEscapeOpacity = clamp((progress - 0.8) / 0.04)
  const overlayVisible = handoff === 'escape' || (handoff === 'none' && progress > 0.8)
  const escapeOpacity = handoff === 'escape' ? 1 : handoff === 'none' ? autoEscapeOpacity : 0

  return (
    <section id="top" ref={sectionRef} className="escape-scroll" aria-label="Bytescape maze introduction">
      <div ref={stageRef} className={`escape-stage mode-${mode}`}>
        <div className="stage-noise" aria-hidden="true" />
        <header className="intro-topbar">
          <div className="intro-signature">
            <span className="status-dot" />
            BYTESCAPE / PUBLIC GATE
          </div>
          <div className="intro-top-actions">
            <button
              type="button"
              className="icon-text-button sound-button"
              onClick={toggleSound}
              aria-label={soundEnabled ? 'Mute sound' : 'Enable sound'}
            >
              {soundEnabled ? <Volume2 size={15} /> : <VolumeX size={15} />}
              <span>{soundEnabled ? 'SOUND ON' : 'SOUND OFF'}</span>
            </button>
            <a className="skip-link" href="#main" onClick={() => switchToScroll(true)}>
              SKIP TO SITE <ArrowDown size={15} />
            </a>
          </div>
        </header>

        <div className="intro-heading">
          <h2>DODGE THE NOISE. TAKE YOUR DATA WITH YOU.</h2>
        </div>

        <div className="maze-column">
          <div className="maze-meta">
            <span className="maze-name">WALLED GARDEN</span>
            <span className="maze-threats" aria-hidden="true"><i className="threat-ads" />ADS <i className="threat-spy" />SPYWARE <i className="threat-slop" />AI SLOP</span>
          </div>
          <div className="maze-frame">
            <canvas
              ref={canvasRef}
              className="maze-canvas"
              tabIndex={0}
              role="application"
              aria-label="Bytescape escape maze. Scroll to move automatically, or choose Play the maze and hold arrow keys or WASD to move."
            />
            {mode === 'play' && (playState === 'paused' || playState === 'caught') && (
              <div className="game-state-overlay" role="dialog" aria-modal="false" aria-label={playState === 'paused' ? 'Game paused' : 'Caught by the noise'}>
                <p className="state-code">{playState === 'paused' ? '// TIMEOUT' : '// CONNECTION HIJACKED'}</p>
                <h2>{playState === 'paused' ? 'PAUSED' : 'CAUGHT BY THE NOISE.'}</h2>
                <p>{playState === 'paused' ? 'The garden can wait.' : 'Your archive is still yours. Try another route.'}</p>
                <div className="state-actions">
                  <button type="button" className="terminal-button primary" onClick={() => playState === 'paused' ? engineRef.current?.togglePause() : engineRef.current?.startPlay()}>
                    {playState === 'paused' ? <Play size={15} /> : <RotateCcw size={15} />}
                    {playState === 'paused' ? 'RESUME' : 'TRY AGAIN'}
                  </button>
                  <button type="button" className="terminal-button" onClick={() => switchToScroll()}>SCROLL INSTEAD</button>
                </div>
              </div>
            )}
          </div>
        </div>

        <div className="intro-control-area">
          {mode === 'scroll' ? (
            <>
              <button type="button" className="terminal-button play-mode-button" onClick={startPlay}>
                <Play size={15} fill="currentColor" /> PLAY THE MAZE
              </button>
            </>
          ) : (
            <>
              <div className="play-toolbar">
                <button type="button" className="terminal-button" onClick={() => engineRef.current?.togglePause()} disabled={playState === 'caught' || playState === 'won'}>
                  <Pause size={14} /> {playState === 'paused' ? 'RESUME' : 'PAUSE'}
                </button>
                <button type="button" className="terminal-button" onClick={() => engineRef.current?.startPlay()}>
                  <RotateCcw size={14} /> RESTART
                </button>
              </div>
              <div className="touch-dpad" aria-label="Hold a direction to move">
                <HoldDirectionButton direction="up" className="dpad-up" label="Move up" onHold={setDirection} onRelease={releaseDirection}><ArrowUp /></HoldDirectionButton>
                <HoldDirectionButton direction="left" className="dpad-left" label="Move left" onHold={setDirection} onRelease={releaseDirection}><ArrowLeft /></HoldDirectionButton>
                <HoldDirectionButton direction="down" className="dpad-down" label="Move down" onHold={setDirection} onRelease={releaseDirection}><ArrowDown /></HoldDirectionButton>
                <HoldDirectionButton direction="right" className="dpad-right" label="Move right" onHold={setDirection} onRelease={releaseDirection}><ArrowRight /></HoldDirectionButton>
              </div>
            </>
          )}
        </div>

        <div className="escape-progress" aria-label={`Escape progress ${Math.round(progress * 100)} percent`}>
          <span>{mode === 'scroll' ? 'SCROLL ROUTE' : playState === 'playing' ? 'MANUAL OVERRIDE' : playState.toUpperCase()}</span>
          <div className="progress-rail"><i style={{ transform: `scaleX(${mode === 'scroll' ? progress : playState === 'won' ? 1 : 0})` }} /></div>
          <span>{mode === 'scroll' ? `${String(Math.round(progress * 100)).padStart(2, '0')}%` : 'LIVE'}</span>
        </div>

        <div
          className={`handoff-overlay ${overlayVisible ? 'is-visible' : ''}`}
          style={{ opacity: escapeOpacity }}
          aria-hidden="true"
        >
          <div className="handoff-word handoff-escape" style={{ transform: `scale(${0.95 + escapeOpacity * 0.05})` }}>
            <span className="handoff-escape-word">
              {'ESCAPE'.split('').map((letter, index) => <span className="handoff-escape-letter" key={`${letter}-${index}`}>{letter}</span>)}
            </span>
            <ArrowDown />
          </div>
        </div>
      </div>
      {locked && (
        <button type="button" className="replay-maze-button" aria-label="play maze again" title="Play the maze again" onClick={replayMaze}>
          <RotateCcw size={16} />
          <span>replay maze</span>
        </button>
      )}
    </section>
  )
}
