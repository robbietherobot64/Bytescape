type Tone = 'start' | 'pause' | 'caught' | 'win' | 'enabled'

export class MazeAudio {
  private context: AudioContext | null = null
  private enabled = false

  setEnabled(enabled: boolean) {
    this.enabled = enabled
    if (enabled) {
      this.context ??= new AudioContext()
      void this.context.resume()
      this.play('enabled')
    }
  }

  play(tone: Tone) {
    if (!this.enabled || !this.context) return
    const patterns: Record<Tone, Array<[number, number, number]>> = {
      enabled: [[440, 0, 0.07]],
      start: [
        [220, 0, 0.06],
        [440, 0.07, 0.08],
      ],
      pause: [[260, 0, 0.08]],
      caught: [
        [160, 0, 0.12],
        [90, 0.09, 0.2],
      ],
      win: [
        [330, 0, 0.08],
        [440, 0.09, 0.08],
        [660, 0.18, 0.16],
      ],
    }
    for (const [frequency, delay, duration] of patterns[tone]) {
      const start = this.context.currentTime + delay
      const oscillator = this.context.createOscillator()
      const gain = this.context.createGain()
      oscillator.type = tone === 'caught' ? 'sawtooth' : 'square'
      oscillator.frequency.setValueAtTime(frequency, start)
      gain.gain.setValueAtTime(0.0001, start)
      gain.gain.exponentialRampToValueAtTime(0.055, start + 0.008)
      gain.gain.exponentialRampToValueAtTime(0.0001, start + duration)
      oscillator.connect(gain)
      gain.connect(this.context.destination)
      oscillator.start(start)
      oscillator.stop(start + duration + 0.02)
    }
  }

  destroy() {
    if (this.context) void this.context.close()
    this.context = null
  }
}
