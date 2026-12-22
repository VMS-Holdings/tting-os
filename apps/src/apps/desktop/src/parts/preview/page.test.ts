import { describe, expect, it } from 'vitest'
import { BARE_RULES, BARE_VARS, followTheme, isBare } from './page'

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
