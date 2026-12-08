export type Point = { x: number; y: number }

export const COLS = 15
export const ROWS = 11
export const START: Point = { x: 7, y: 1 }
export const EXIT: Point = { x: 7, y: 10 }
export const VIRTUAL_EXIT: Point = { x: 7, y: 11.35 }

const key = (p: Point) => `${p.x},${p.y}`
export const samePoint = (a: Point, b: Point) => a.x === b.x && a.y === b.y

function mulberry32(seed: number) {
  return () => {
    let t = (seed += 0x6d2b79f5)
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

export function createMaze() {
  const random = mulberry32(0x42595445)
  const grid = Array.from({ length: ROWS }, () => Array.from({ length: COLS }, () => 1))
  const visited = new Set<string>()
  const stack: Point[] = [{ ...START }]
  grid[START.y][START.x] = 0
  visited.add(key(START))
  const deltas = [
    { x: 0, y: -2 },
    { x: 2, y: 0 },
    { x: 0, y: 2 },
    { x: -2, y: 0 },
  ]

  while (stack.length) {
    const current = stack[stack.length - 1]
    const options = deltas
      .map((delta) => ({
        x: current.x + delta.x,
        y: current.y + delta.y,
        between: { x: current.x + delta.x / 2, y: current.y + delta.y / 2 },
      }))
      .filter(
        (next) =>
          next.x > 0 &&
          next.x < COLS - 1 &&
          next.y > 0 &&
          next.y < ROWS - 1 &&
          !visited.has(key(next)),
      )

    if (!options.length) {
      stack.pop()
      continue
    }

    const next = options[Math.floor(random() * options.length)]
    grid[next.between.y][next.between.x] = 0
    grid[next.y][next.x] = 0
    const cell = { x: next.x, y: next.y }
    visited.add(key(cell))
    stack.push(cell)
  }

  // Open a spread of walls to create twelve independent loops. Every loop is
  // another chance to turn around, lose a pursuer, or choose a longer safe route.
  const loopCandidates: Point[] = []
  const open = (x: number, y: number) => grid[y]?.[x] === 0
  for (let y = 1; y < ROWS - 1; y += 1) {
    for (let x = 1; x < COLS - 1; x += 1) {
      if (open(x, y)) continue
      const horizontal = open(x - 1, y) && open(x + 1, y) && !open(x, y - 1) && !open(x, y + 1)
      const vertical = open(x, y - 1) && open(x, y + 1) && !open(x - 1, y) && !open(x + 1, y)
      if (horizontal || vertical) loopCandidates.push({ x, y })
    }
  }
  for (let index = loopCandidates.length - 1; index > 0; index -= 1) {
    const other = Math.floor(random() * (index + 1))
    ;[loopCandidates[index], loopCandidates[other]] = [loopCandidates[other], loopCandidates[index]]
  }
  const loopWalls: Point[] = []
  for (const candidate of loopCandidates) {
    if (loopWalls.length === 12) break
    const spaced = loopWalls.every((wall) => Math.abs(wall.x - candidate.x) + Math.abs(wall.y - candidate.y) >= 3)
    if (spaced || loopCandidates.length - loopWalls.length <= 12) loopWalls.push(candidate)
  }
  for (const wall of loopWalls) grid[wall.y][wall.x] = 0
  grid[START.y][START.x] = 0
  grid[EXIT.y][EXIT.x] = 0

  const isOpen = (p: Point) =>
    p.x >= 0 && p.x < COLS && p.y >= 0 && p.y < ROWS && grid[p.y][p.x] === 0

  const path = findPath(START, EXIT, isOpen)
  const routeCount = countRoutes(START, EXIT, isOpen)
  // Passive scrolling follows the direct route: right, down, left, then down
  // through the bottom-center exit. Play mode still offers every maze route.
  const demoPath = path.map((point) => ({ ...point }))
  const openCells: Point[] = []
  for (let y = 0; y < ROWS; y += 1) {
    for (let x = 0; x < COLS; x += 1) {
      if (grid[y][x] === 0) openCells.push({ x, y })
    }
  }

  return { grid, isOpen, path, demoPath, openCells, random, routeCount }
}

function countRoutes(start: Point, end: Point, isOpen: (p: Point) => boolean, cap = 50) {
  let count = 0
  const visited = new Set<string>([key(start)])
  const directions = [
    { x: 0, y: -1 },
    { x: 1, y: 0 },
    { x: 0, y: 1 },
    { x: -1, y: 0 },
  ]
  const walk = (current: Point) => {
    if (count >= cap) return
    if (samePoint(current, end)) {
      count += 1
      return
    }
    for (const direction of directions) {
      const next = { x: current.x + direction.x, y: current.y + direction.y }
      const nextKey = key(next)
      if (!isOpen(next) || visited.has(nextKey)) continue
      visited.add(nextKey)
      walk(next)
      visited.delete(nextKey)
      if (count >= cap) return
    }
  }
  walk(start)
  return count
}

export function findPath(start: Point, end: Point, isOpen: (p: Point) => boolean) {
  const queue: Point[] = [{ ...start }]
  const cameFrom = new Map<string, string | null>([[key(start), null]])
  const points = new Map<string, Point>([[key(start), { ...start }]])
  const directions = [
    { x: 0, y: -1 },
    { x: 1, y: 0 },
    { x: 0, y: 1 },
    { x: -1, y: 0 },
  ]

  while (queue.length) {
    const current = queue.shift()!
    if (samePoint(current, end)) {
      const result: Point[] = []
      let cursor: string | null = key(end)
      while (cursor) {
        result.unshift(points.get(cursor)!)
        cursor = cameFrom.get(cursor) ?? null
      }
      return result
    }
    for (const direction of directions) {
      const next = { x: current.x + direction.x, y: current.y + direction.y }
      const nextKey = key(next)
      if (!isOpen(next) || cameFrom.has(nextKey)) continue
      cameFrom.set(nextKey, key(current))
      points.set(nextKey, next)
      queue.push(next)
    }
  }
  return [{ ...start }]
}

export const DIRECTIONS = {
  up: { x: 0, y: -1 },
  right: { x: 1, y: 0 },
  down: { x: 0, y: 1 },
  left: { x: -1, y: 0 },
} as const

export type DirectionName = keyof typeof DIRECTIONS
