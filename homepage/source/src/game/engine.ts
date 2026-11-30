import { MazeAudio } from './audio'
import {
  COLS,
  ROWS,
  START,
  EXIT,
  VIRTUAL_EXIT,
  DIRECTIONS,
  createMaze,
  samePoint,
  type DirectionName,
  type Point,
} from './maze'

export type GameMode = 'scroll' | 'play'
export type PlayState = 'idle' | 'playing' | 'paused' | 'caught' | 'won'
export type EnemyKind = 'ads' | 'spyware' | 'slop'

type Callbacks = {
  onState: (state: PlayState) => void
  onCaught: () => void
  onWin: () => void
}

type Mover = {
  cell: Point
  from: Point
  to: Point
  t: number
  x: number
  y: number
  dir: Point
  desired: Point
  speed: number
}

type Enemy = Mover & {
  kind: EnemyKind
  decisions: number
  home: Point
}

const ZERO = { x: 0, y: 0 }
const DIRS = Object.values(DIRECTIONS)
const OPPOSITE = (dir: Point) => ({ x: -dir.x, y: -dir.y })
const DISTANCE = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y)
const FIXED_STEP = 1 / 60

function moverAt(point: Point, speed: number): Mover {
  return {
    cell: { ...point },
    from: { ...point },
    to: { ...point },
    t: 0,
    x: point.x,
    y: point.y,
    dir: { ...ZERO },
    desired: { ...ZERO },
    speed,
  }
}

export class MazeEngine {
  private canvas: HTMLCanvasElement
  private ctx: CanvasRenderingContext2D
  private callbacks: Callbacks
  private maze = createMaze()
  private solutionCells = new Set(this.maze.path.map((point) => `${point.x},${point.y}`))
  private route: Point[]
  private player = moverAt(START, 4.9)
  private enemies: Enemy[]
  private mode: GameMode = 'scroll'
  private state: PlayState = 'idle'
  private progress = 0
  private time = 0
  private lastTime = performance.now()
  private accumulator = 0
  private playElapsed = 0
  private frame = 0
  private active = true
  private reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  private destroyed = false
  private randomState = 0x45534341
  private heldDirections: DirectionName[] = []
  private logo = new Image()
  private resizeObserver: ResizeObserver
  private width = 0
  private height = 0
  private dpr = 1
  private fps = 60
  private fpsFrames = 0
  private fpsElapsed = 0
  readonly audio = new MazeAudio()

  constructor(canvas: HTMLCanvasElement, callbacks: Callbacks) {
    this.canvas = canvas
    this.callbacks = callbacks
    const context = canvas.getContext('2d')
    if (!context) throw new Error('Canvas 2D is unavailable')
    this.ctx = context
    this.route = [...this.maze.demoPath.map((point) => ({ ...point })), { ...VIRTUAL_EXIT }]
    this.enemies = this.createEnemies()
    this.logo.src = '/brand/logo-mark.svg'
    this.resizeObserver = new ResizeObserver(() => this.resize())
    this.resizeObserver.observe(canvas)
    this.resize()
    this.setProgress(0)
    this.frame = requestAnimationFrame(this.loop)
  }

  private random = () => {
    this.randomState = (Math.imul(this.randomState, 1664525) + 1013904223) >>> 0
    return this.randomState / 4294967296
  }

  private createEnemies(): Enemy[] {
    const used = new Set<string>([`${START.x},${START.y}`, `${EXIT.x},${EXIT.y}`])
    const solution = this.solutionCells
    const targets: Array<[EnemyKind, Point, number]> = [
      ['ads', { x: 1, y: 3 }, 1.25],
      ['spyware', { x: 13, y: 3 }, 1.4],
      ['slop', { x: 3, y: 9 }, 1.1],
    ]
    return targets.map(([kind, target, speed]) => {
      const candidates = this.maze.openCells
        .filter((point) => !used.has(`${point.x},${point.y}`) && !solution.has(`${point.x},${point.y}`))
        .sort((a, b) => DISTANCE(a, target) - DISTANCE(b, target))
      const home = { ...candidates[0] }
      used.add(`${home.x},${home.y}`)
      return { ...moverAt(home, speed), kind, decisions: 0, home }
    })
  }

  private resetActors() {
    this.heldDirections = []
    this.player = moverAt(START, 4.9)
    this.enemies = this.createEnemies()
    this.randomState = 0x45534341
    this.accumulator = 0
    this.playElapsed = 0
  }

  private setState(state: PlayState) {
    if (state !== 'playing') this.releaseAllInputs()
    this.state = state
    this.callbacks.onState(state)
  }

  startPlay() {
    this.mode = 'play'
    this.resetActors()
    this.setState('playing')
    this.audio.play('start')
  }

  setScrollMode() {
    this.mode = 'scroll'
    this.setState('idle')
    this.resetActors()
    this.setProgress(this.progress)
  }

  togglePause() {
    if (this.mode !== 'play') return
    if (this.state === 'playing') {
      this.setState('paused')
      this.audio.play('pause')
    } else if (this.state === 'paused') {
      this.setState('playing')
      this.lastTime = performance.now()
      this.audio.play('start')
    }
  }

  setInput(name: DirectionName) {
    if (this.mode !== 'play' || this.state !== 'playing') return
    this.heldDirections = [...this.heldDirections.filter((direction) => direction !== name), name]
    const desired = { ...DIRECTIONS[name] }
    if (this.player.t > 0 && samePoint(desired, OPPOSITE(this.player.dir))) {
      const from = this.player.from
      this.player.from = this.player.to
      this.player.to = from
      this.player.t = 1 - this.player.t
      this.player.dir = desired
    }
    this.player.desired = desired
  }

  releaseInput(name: DirectionName) {
    const wasCurrent = this.heldDirections[this.heldDirections.length - 1] === name
    this.heldDirections = this.heldDirections.filter((direction) => direction !== name)
    if (!wasCurrent) return
    const next = this.heldDirections[this.heldDirections.length - 1]
    if (next) this.setInput(next)
    else this.player.desired = { ...ZERO }
  }

  releaseAllInputs() {
    this.heldDirections = []
    this.player.desired = { ...ZERO }
  }

  setActive(active: boolean) {
    this.active = active
    this.lastTime = performance.now()
  }

  setProgress(progress: number) {
    this.progress = Math.max(0, Math.min(1, progress))
    if (this.mode !== 'scroll') return
    const routeProgress = Math.min(1, this.progress / 0.82)
    const position = routeProgress * (this.route.length - 1)
    const index = Math.min(this.route.length - 2, Math.floor(position))
    const t = Math.min(1, position - index)
    const from = this.route[index]
    const to = this.route[index + 1]
    this.player.x = from.x + (to.x - from.x) * t
    this.player.y = from.y + (to.y - from.y) * t
    this.player.cell = { ...to }
  }

  private choosePlayerDirection = (actor: Mover) => {
    const desiredCell = {
      x: actor.cell.x + actor.desired.x,
      y: actor.cell.y + actor.desired.y,
    }
    if ((actor.desired.x || actor.desired.y) && this.maze.isOpen(desiredCell)) {
      actor.dir = { ...actor.desired }
      return actor.desired
    }
    const forward = { x: actor.cell.x + actor.dir.x, y: actor.cell.y + actor.dir.y }
    if ((actor.dir.x || actor.dir.y) && this.maze.isOpen(forward)) return actor.dir
    return null
  }

  private enemyOptions(enemy: Enemy) {
    const reverse = OPPOSITE(enemy.dir)
    let options = DIRS.filter((direction) => {
      const next = { x: enemy.cell.x + direction.x, y: enemy.cell.y + direction.y }
      return (
        this.maze.isOpen(next) &&
        !samePoint(next, START) &&
        !samePoint(next, EXIT)
      )
    })
    const withoutReverse = options.filter((direction) => !samePoint(direction, reverse))
    if (withoutReverse.length) options = withoutReverse
    return options
  }

  private chooseEnemyDirection(enemy: Enemy) {
    const options = this.enemyOptions(enemy)
    if (!options.length) return null
    enemy.decisions += 1

    if (enemy.kind === 'spyware' && this.mode === 'play' && this.playElapsed > 2) {
      const distance = DISTANCE(enemy.cell, this.player.cell)
      if (distance < 8) {
        return [...options].sort(
          (a, b) =>
            DISTANCE(
              { x: enemy.cell.x + a.x, y: enemy.cell.y + a.y },
              this.player.cell,
            ) -
            DISTANCE(
              { x: enemy.cell.x + b.x, y: enemy.cell.y + b.y },
              this.player.cell,
            ),
        )[0]
      }
    }

    if (enemy.kind === 'slop') {
      return options[Math.floor(this.random() * options.length)]
    }

    if (enemy.kind === 'spyware' && this.mode === 'scroll') {
      return [...options].sort(
        (a, b) =>
          DISTANCE(
            { x: enemy.cell.x + b.x, y: enemy.cell.y + b.y },
            this.player,
          ) -
          DISTANCE(
            { x: enemy.cell.x + a.x, y: enemy.cell.y + a.y },
            this.player,
          ),
      )[0]
    }

    const straight = options.find((direction) => samePoint(direction, enemy.dir))
    if (straight && enemy.decisions % 4 !== 0) return straight
    return options[enemy.decisions % options.length]
  }

  private advance(actor: Mover, dt: number, choose: (actor: Mover) => Point | null) {
    let remaining = actor.speed * dt
    let guard = 0
    while (remaining > 0.00001 && guard < 8) {
      guard += 1
      if (actor.t === 0) {
        actor.from = { ...actor.cell }
        actor.to = { ...actor.cell }
        const direction = choose(actor)
        if (!direction) {
          actor.dir = { ...ZERO }
          break
        }
        actor.dir = { ...direction }
        actor.to = { x: actor.cell.x + direction.x, y: actor.cell.y + direction.y }
      }
      const step = Math.min(remaining, 1 - actor.t)
      actor.t += step
      remaining -= step
      if (actor.t >= 0.999999) {
        actor.cell = { ...actor.to }
        actor.from = { ...actor.to }
        actor.t = 0
      }
    }
    actor.x = actor.from.x + (actor.to.x - actor.from.x) * actor.t
    actor.y = actor.from.y + (actor.to.y - actor.from.y) * actor.t
  }

  private updatePlay(dt: number) {
    this.playElapsed += dt
    if (this.heldDirections.length) this.advance(this.player, dt, this.choosePlayerDirection)
    if (samePoint(this.player.cell, EXIT) && this.player.t === 0) {
      this.setState('won')
      this.audio.play('win')
      this.callbacks.onWin()
      return
    }
    for (const enemy of this.enemies) {
      this.advance(enemy, dt, () => this.chooseEnemyDirection(enemy))
      if (DISTANCE(this.player, enemy) < 0.56) {
        this.setState('caught')
        this.audio.play('caught')
        this.callbacks.onCaught()
        return
      }
    }
  }

  private updateDemo(dt: number) {
    if (this.reducedMotion) return
    for (const enemy of this.enemies) {
      this.advance(enemy, dt * 0.62, () => this.chooseEnemyDirection(enemy))
    }
  }

  private resize() {
    const rect = this.canvas.getBoundingClientRect()
    this.width = Math.max(1, rect.width)
    this.height = Math.max(1, rect.height)
    this.dpr = Math.min(2, window.devicePixelRatio || 1)
    const width = Math.round(this.width * this.dpr)
    const height = Math.round(this.height * this.dpr)
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width
      this.canvas.height = height
    }
  }

  private loop = (now: number) => {
    if (this.destroyed) return
    const dt = Math.min(0.05, Math.max(0, (now - this.lastTime) / 1000))
    this.lastTime = now
    if (this.active && !document.hidden) {
      this.time += dt
      this.fpsFrames += 1
      this.fpsElapsed += dt
      if (this.fpsElapsed >= 0.75) {
        this.fps = Math.round(this.fpsFrames / this.fpsElapsed)
        this.fpsFrames = 0
        this.fpsElapsed = 0
      }
      if (this.mode === 'play' && this.state === 'playing') {
        this.accumulator += dt
        while (this.accumulator >= FIXED_STEP) {
          this.updatePlay(FIXED_STEP)
          this.accumulator -= FIXED_STEP
          if (this.state !== 'playing') break
        }
      } else if (this.mode === 'scroll') {
        this.updateDemo(dt)
      }
      this.render()
    }
    this.frame = requestAnimationFrame(this.loop)
  }

  private render() {
    const ctx = this.ctx
    const width = this.width
    const height = this.height
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0)
    ctx.clearRect(0, 0, width, height)
    ctx.fillStyle = '#050806'
    ctx.fillRect(0, 0, width, height)

    const cell = Math.min(width / (COLS + 0.3), height / (ROWS + 1.65))
    const mazeWidth = cell * COLS
    const mazeHeight = cell * ROWS
    const ox = (width - mazeWidth) / 2
    const oy = Math.max(4, (height - mazeHeight - cell * 1.2) / 2)
    const px = (point: Point) => ({
      x: ox + (point.x + 0.5) * cell,
      y: oy + (point.y + 0.5) * cell,
    })

    ctx.lineCap = 'square'
    ctx.lineJoin = 'miter'
    ctx.strokeStyle = '#e09020'
    ctx.lineWidth = Math.max(1.25, cell * 0.055)
    ctx.shadowColor = '#ffb000'
    ctx.shadowBlur = cell * 0.09
    ctx.beginPath()
    for (let y = 0; y < ROWS; y += 1) {
      for (let x = 0; x < COLS; x += 1) {
        if (this.maze.grid[y][x] !== 1) continue
        if (x === 0 || x === COLS - 1 || y === 0 || y === ROWS - 1) continue
        const left = ox + x * cell
        const top = oy + y * cell
        const neighbors = [
          { x, y: y - 1, a: [left, top], b: [left + cell, top] },
          { x: x + 1, y, a: [left + cell, top], b: [left + cell, top + cell] },
          { x, y: y + 1, a: [left, top + cell], b: [left + cell, top + cell] },
          { x: x - 1, y, a: [left, top], b: [left, top + cell] },
        ]
        for (const neighbor of neighbors) {
          const open =
            neighbor.x >= 0 &&
            neighbor.x < COLS &&
            neighbor.y >= 0 &&
            neighbor.y < ROWS &&
            this.maze.grid[neighbor.y][neighbor.x] === 0
          if (!open) continue
          ctx.moveTo(neighbor.a[0], neighbor.a[1])
          ctx.lineTo(neighbor.b[0], neighbor.b[1])
        }
      }
    }

    // Draw the outside as one continuous rectangular wall instead of letting
    // corridor-adjacent boundary cells create small indentations. Keep only
    // the intentional bottom-center exit opening.
    const frameLeft = ox + cell
    const frameTop = oy + cell
    const frameRight = ox + (COLS - 1) * cell
    const frameBottom = oy + (ROWS - 1) * cell
    const exitLeft = ox + EXIT.x * cell
    const exitRight = exitLeft + cell
    ctx.moveTo(frameLeft, frameTop)
    ctx.lineTo(frameRight, frameTop)
    ctx.lineTo(frameRight, frameBottom)
    ctx.moveTo(frameLeft, frameTop)
    ctx.lineTo(frameLeft, frameBottom)
    ctx.lineTo(exitLeft, frameBottom)
    ctx.moveTo(exitRight, frameBottom)
    ctx.lineTo(frameRight, frameBottom)
    ctx.stroke()
    ctx.shadowBlur = 0

    ctx.fillStyle = 'rgba(255,176,0,.22)'
    const dotSize = Math.max(1.25, cell * 0.055)
    for (const point of this.maze.openCells) {
      if (samePoint(point, START) || samePoint(point, EXIT)) continue
      const center = px(point)
      ctx.fillRect(center.x - dotSize / 2, center.y - dotSize / 2, dotSize, dotSize)
    }

    if (this.mode === 'scroll') {
      const visible = Math.floor(Math.min(1, this.progress / 0.82) * (this.route.length - 1))
      ctx.fillStyle = 'rgba(74,144,247,.72)'
      for (let index = 0; index <= visible; index += 1) {
        const center = px(this.route[index])
        const size = Math.max(2, cell * 0.09)
        ctx.fillRect(center.x - size / 2, center.y - size / 2, size, size)
      }
    }

    const exit = px(EXIT)
    const pulse = this.reducedMotion ? 1 : 0.82 + Math.sin(this.time * 4) * 0.18
    ctx.fillStyle = `rgba(51,255,102,${pulse})`
    ctx.font = `${Math.max(9, cell * 0.25)}px "Press Start 2P", monospace`
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    ctx.fillText('ESCAPE', exit.x, oy + (ROWS + 0.63) * cell)
    const arrowY = oy + (ROWS + 1.02) * cell
    ctx.beginPath()
    ctx.moveTo(exit.x - cell * 0.14, arrowY - cell * 0.08)
    ctx.lineTo(exit.x + cell * 0.14, arrowY - cell * 0.08)
    ctx.lineTo(exit.x, arrowY + cell * 0.11)
    ctx.closePath()
    ctx.fill()

    this.enemies.forEach((enemy, index) => this.drawEnemy(enemy, index, px, cell))
    this.drawPlayer(px(this.player), cell)
  }

  private drawPlayer(center: Point, cell: number) {
    const ctx = this.ctx
    const size = cell * 0.78
    ctx.save()
    ctx.shadowColor = '#4a90f7'
    ctx.shadowBlur = cell * (this.reducedMotion ? 0.24 : 0.24 + Math.sin(this.time * 5) * 0.04)
    if (this.logo.complete && this.logo.naturalWidth) {
      ctx.drawImage(this.logo, center.x - size / 2, center.y - size / 2, size, size)
    } else {
      ctx.fillStyle = '#2d78e5'
      ctx.fillRect(center.x - size / 2, center.y - size / 2, size, size)
      ctx.fillStyle = '#f4f7ff'
      ctx.font = `bold ${size * 0.7}px monospace`
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText('B', center.x, center.y)
    }
    ctx.restore()
  }

  private drawEnemy(
    enemy: Enemy,
    index: number,
    px: (point: Point) => Point,
    cell: number,
  ) {
    const ctx = this.ctx
    const center = px(enemy)
    if (!this.reducedMotion) center.y += Math.sin(this.time * 3.2 + index * 1.8) * cell * 0.035
    const size = cell * 0.66
    const labels: Record<EnemyKind, string> = { ads: 'ADS', spyware: 'SPYWARE', slop: 'AI SLOP' }
    const colors: Record<EnemyKind, string> = {
      ads: '#ff5964',
      spyware: '#f05cff',
      slop: '#62e6ff',
    }
    const color = colors[enemy.kind]
    ctx.save()
    ctx.shadowColor = color
    ctx.shadowBlur = cell * 0.17

    if (enemy.kind === 'ads') {
      ctx.fillStyle = '#351318'
      ctx.fillRect(center.x - size / 2, center.y - size / 2, size, size)
      ctx.fillStyle = color
      ctx.fillRect(center.x - size / 2, center.y - size / 2, size, size * 0.2)
      ctx.fillRect(center.x - size * 0.33, center.y - size * 0.04, size * 0.66, size * 0.1)
      ctx.fillRect(center.x - size * 0.33, center.y + size * 0.18, size * 0.44, size * 0.09)
    } else if (enemy.kind === 'spyware') {
      ctx.strokeStyle = color
      ctx.lineWidth = Math.max(1.5, cell * 0.07)
      ctx.beginPath()
      ctx.moveTo(center.x - size / 2, center.y)
      ctx.quadraticCurveTo(center.x, center.y - size * 0.62, center.x + size / 2, center.y)
      ctx.quadraticCurveTo(center.x, center.y + size * 0.62, center.x - size / 2, center.y)
      ctx.stroke()
      ctx.fillStyle = color
      ctx.beginPath()
      ctx.arc(center.x, center.y, size * 0.18, 0, Math.PI * 2)
      ctx.fill()
      ctx.fillStyle = '#050806'
      ctx.beginPath()
      ctx.arc(center.x, center.y, size * 0.075, 0, Math.PI * 2)
      ctx.fill()
    } else {
      ctx.fillStyle = 'rgba(98,230,255,.35)'
      ctx.fillRect(center.x - size * 0.55, center.y - size * 0.3, size * 0.9, size * 0.62)
      ctx.fillStyle = color
      ctx.fillRect(center.x - size * 0.38, center.y - size * 0.46, size * 0.76, size * 0.72)
      ctx.fillStyle = '#f05cff'
      ctx.fillRect(center.x - size * 0.5, center.y - size * 0.05, size * 0.24, size * 0.13)
      ctx.fillRect(center.x + size * 0.2, center.y + size * 0.29, size * 0.34, size * 0.1)
      ctx.fillStyle = '#050806'
      ctx.fillRect(center.x - size * 0.18, center.y - size * 0.23, size * 0.12, size * 0.12)
      ctx.fillRect(center.x + size * 0.13, center.y - size * 0.23, size * 0.12, size * 0.12)
    }
    ctx.restore()

    const fontSize = Math.max(8, Math.min(11, cell * 0.2))
    ctx.font = `${fontSize}px "Share Tech Mono", monospace`
    ctx.textAlign = 'center'
    ctx.textBaseline = 'bottom'
    const labelWidth = ctx.measureText(labels[enemy.kind]).width + 8
    ctx.fillStyle = 'rgba(5,8,6,.9)'
    ctx.fillRect(center.x - labelWidth / 2, center.y - size * 0.86 - fontSize, labelWidth, fontSize + 3)
    ctx.fillStyle = color
    ctx.fillText(labels[enemy.kind], center.x, center.y - size * 0.82)
  }

  getProbe() {
    return {
      mode: this.mode,
      state: this.state,
      progress: this.progress,
      player: { x: this.player.x, y: this.player.y, cell: { ...this.player.cell } },
      enemies: this.enemies.map((enemy) => ({ kind: enemy.kind, x: enemy.x, y: enemy.y })),
      path: this.maze.path.map((point) => ({ ...point })),
      fps: this.fps,
      entities: this.enemies.length + 1,
      routeCount: this.maze.routeCount,
    }
  }

  destroy() {
    this.destroyed = true
    cancelAnimationFrame(this.frame)
    this.resizeObserver.disconnect()
    this.audio.destroy()
  }
}
