import { describe, expect, it } from 'vitest'
import { BAR_STRIP, BARE_RULES, BARE_VARS, barRoom, followTheme, isBare, rollBy } from './page'

describe('isBare', () => {
  it('is true for a body fragment and a page with no styling at all', () => {
    expect(isBare('<h1>Title</h1><p>text <a href="#a">link</a></p><table><tr><td>1</td></tr></table>')).toBe(true)
    expect(isBare('<!doctype html><html><head><title>t</title><link rel="icon" href="x.png"></head><body><p>styled later</p></body></html>')).toBe(true)
  })
  it('is false once the page styles itself', () => {
    expect(isBare('<html><head><style>body{margin:0}</style></head><body></body></html>')).toBe(false)
    expect(isBare('<head><STYLE type="text/css">p{}</STYLE></head>')).toBe(false)
    expect(isBare('<head><link href="a.css" rel="stylesheet"></head><p>x</p>')).toBe(false)
    expect(isBare('<table><tr><td style="padding:4px">mail body</td></tr></table>')).toBe(false)
  })
})

describe('bare rules', () => {
  it('use only the colors the frame hands over', () => {
    const used = new Set([...BARE_RULES.matchAll(/var\(--([a-z0-9-]+)\)/g)].map((m) => m[1]!))
    for (const name of used) expect([...BARE_VARS, 'accent']).toContain(name)
  })
})

describe('followTheme', () => {
  const root = (attrs: Record<string, string>) => ({
    attrs,
    hasAttribute: (k: string) => k in attrs,
    setAttribute: (k: string, v: string) => void (attrs[k] = v),
  })
  it('tells the page the app theme and keeps following it', () => {
    const r = root({ lang: 'en' })
    followTheme(r, 'dark')
    expect(r.attrs['data-theme']).toBe('dark')
    followTheme(r, 'light')
    expect(r.attrs['data-theme']).toBe('light')
  })
  it('leaves a theme the page chose itself', () => {
    const r = root({ 'data-theme': 'light' })
    followTheme(r, 'dark')
    expect(r.attrs['data-theme']).toBe('light')
  })
})

describe('rollBy', () => {
  // 확대한 WKWebView 의 창: 자리는 화면 화소(1/zoom px)에 맞춰 잘리고, scrollX · scrollY 는 정수로 읽힌다
  const frame = (zoom: number, max: number) => {
    let [x, y] = [0, 0]
    const snap = (v: number) => Math.min(max, Math.max(0, Math.floor(v * zoom + 1e-6) / zoom))
    return {
      calls: [] as [number, number][],
      at: () => [x, y],
      get scrollX() {
        return Math.round(x)
      },
      get scrollY() {
        return Math.round(y)
      },
      scrollTo(...to: unknown[]) {
        this.calls.push(to as [number, number])
        ;[x, y] = [snap(to[0] as number), snap(to[1] as number)]
      },
    }
  }
  it('moves the page with scrollTo to where the wheel points', () => {
    const w = frame(1, 5000)
    expect(rollBy(w, 0, 120)).toEqual([0, 0])
    expect(rollBy(w, 30, -20)).toEqual([0, 0])
    expect(w.calls).toEqual([
      [0, 120],
      [30, 100],
    ])
  })
  it('carries what a zoomed page could not move, so small wheels add up to the full distance', () => {
    const w = frame(1.25, 5000)
    let left: [number, number] = [0, 0]
    for (let i = 0; i < 100; i++) left = rollBy(w, 0, 6.4, left)
    expect(w.at()[1]).toBeCloseTo(640, 0)
    // 자투리를 버리면 덜 간다
    const lossy = frame(1.25, 5000)
    for (let i = 0; i < 100; i++) rollBy(lossy, 0, 6.4)
    expect(lossy.at()[1]).toBeLessThan(620)
  })
  it('drops the rest at the end of the page', () => {
    const w = frame(1, 300)
    expect(rollBy(w, 0, 500)).toEqual([0, 0])
    expect(w.at()).toEqual([0, 300])
    expect(rollBy(w, 0, -100)).toEqual([0, 0])
    expect(w.at()).toEqual([0, 200])
  })
})

describe('barRoom', () => {
  // 창 414 × 590. 문서가 넘치는 쪽에 스크롤 막대가 생긴다
  const view = (bar: [number, number], over: [number, number]) => ({ clientWidth: 414 - bar[0], clientHeight: 590 - bar[1], scrollWidth: 414 - bar[0] + over[0], scrollHeight: 590 - bar[1] + over[1] })
  it('gives a scrollbar that takes room exactly its width', () => {
    expect(barRoom([414, 590], view([10, 0], [0, 5000]), BAR_STRIP)).toEqual([10, 0])
    expect(barRoom([414, 590], view([10, 10], [300, 5000]), BAR_STRIP)).toEqual([10, 10])
  })
  it('keeps a strip for a scrollbar that floats over the page, only on the side the page overflows', () => {
    expect(barRoom([414, 590], view([0, 0], [0, 5000]), BAR_STRIP)).toEqual([BAR_STRIP, 0])
    expect(barRoom([414, 590], view([0, 0], [300, 0]), BAR_STRIP)).toEqual([0, BAR_STRIP])
    expect(barRoom([414, 590], view([0, 0], [300, 5000]), 12.8)).toEqual([12.8, 12.8])
  })
  it('keeps nothing when the page fits, or when it shows no scrollbar on that side', () => {
    expect(barRoom([414, 590], view([0, 0], [0, 0]), BAR_STRIP)).toEqual([0, 0])
    expect(barRoom([414, 590], view([0, 0], [300, 5000]), BAR_STRIP, [true, false])).toEqual([0, BAR_STRIP])
    expect(barRoom([414, 590], view([0, 0], [300, 5000]), BAR_STRIP, [true, true])).toEqual([0, 0])
  })
  it('reads a zoomed frame whose sizes round a pixel apart as a floating scrollbar', () => {
    expect(barRoom([585, 390], { clientWidth: 586, clientHeight: 390, scrollWidth: 586, scrollHeight: 24090 }, BAR_STRIP / 1.25)).toEqual([12.8, 0])
  })
})
