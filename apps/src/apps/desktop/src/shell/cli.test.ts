import { describe, expect, it } from 'vitest'
import { isDangerous, parseCommand, splitLine } from './cli'

// src-tauri/src/cli.rs 의 시험과 같은 경우
describe('CLI 명령 줄', () => {
  it('따옴표 · 역슬래시', () => {
    expect(splitLine('tting-os --version')).toEqual(['tting-os', '--version'])
    expect(splitLine(`tting-os api app.today '{"a": 1}'`)).toEqual(['tting-os', 'api', 'app.today', '{"a": 1}'])
    expect(splitLine(`a "b c" d\\ e ''`)).toEqual(['a', 'b c', 'd e', ''])
    expect(splitLine(`"x\\"y"`)).toEqual(['x"y'])
    expect(splitLine("a 'b")).toBeNull()
    expect(splitLine('a \\')).toBeNull()
    expect(splitLine('a; rm -rf | b')).toEqual(['a;', 'rm', '-rf', '|', 'b'])
  })
  it('앞 tting-os 떼기', () => {
    expect(parseCommand('tting-os kg health')).toEqual(['kg', 'health'])
    expect(parseCommand('kg health')).toEqual(['kg', 'health'])
    expect(parseCommand('tting-os')).toBeNull()
    expect(parseCommand('  ')).toBeNull()
  })
  it('위험 명령', () => {
    for (const d of ['vault upload', 'tting-os vault sync work', 'kg rebuild', '--json kg rebuild', 'plugins remove jin_stock', 'db restore x.dump'])
      expect(isDangerous(d), d).toBe(true)
    for (const s of ['kg health', 'vault list', 'plugins list', '--version', 'vault status', 'db', 'tting-os'])
      expect(isDangerous(s), s).toBe(false)
  })
})
