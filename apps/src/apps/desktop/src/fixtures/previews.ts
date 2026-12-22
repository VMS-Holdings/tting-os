// preview.* 고정 자료: 할 일 #T1002 의 결과물 넷(Run A 의 HTML · PDF · 그림, 할 일 대화의 문서)과 코멘트
import { emitLocal } from '../api'
import type { MarkRect, Preview, PreviewComment, PreviewKind, SentComment } from '../api-types'
import { push, simulateReply } from './chat-data'
import { EMPTY, iso, newId, RUNS, SESSIONS } from './data'
import { FixtureError, type Handlers } from './types'

// 디자인 시안 (스크립트 없음, data-anchor · data-addressed). 색은 시안 문서 자체의 값이다.
const PREVIEW_HTML = `<!doctype html><html lang="en"><head><meta charset="utf-8"><style>
:root{--accent:#0a7f5a}/* tokens-ok: 결과물 페이지 자체 변수 */
body{font-family:-apple-system,"Apple SD Gothic Neo",sans-serif;margin:0;padding:24px;background:#f6f7f9;color:#1d2330;word-break:keep-all}/* tokens-ok: 시안 문서 자체 색 */
h1{font-size:18px;margin:0 0 4px} .sub{color:#5b6372;font-size:13px;margin-bottom:20px}/* tokens-ok: 시안 문서 자체 색 */
.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:12px} .card{background:#fff;border:1px solid #e3e6eb;border-radius:12px;padding:16px}/* tokens-ok: 시안 문서 자체 색 */
.label{font-size:12px;color:#5b6372} .big{font-size:32px;font-weight:700;margin:6px 0} .delta{font-size:12px;color:#137a3f}/* tokens-ok: 시안 문서 자체 색 */
.bar{height:120px;display:flex;align-items:flex-end;gap:6px;margin-top:12px} .bar i{flex:1;background:#c9d4ff;border-radius:4px 4px 0 0}/* tokens-ok: 시안 문서 자체 색 */
table{width:100%;border-collapse:collapse;font-size:13px;margin-top:8px} td,th{padding:8px;border-bottom:1px solid #eef0f3;text-align:left}/* tokens-ok: 시안 문서 자체 색 */
[data-addressed]{outline:2px dashed #2f9e62;outline-offset:3px}/* tokens-ok: 시안 문서 자체 색 */
</style></head><body>
<header data-anchor="header"><h1>Campaign performance</h1><div class="sub">December 2026 · All advertisers · compared <span>vs. last week</span></div></header>
<section class="grid" data-anchor="kpi-row">
 <div class="card" data-anchor="cvr-card" data-addressed="c1"><div class="label">Conversion rate</div><div class="big">3.42%</div><div class="delta">▲ 0.31pp vs. last week</div></div>
 <div class="card" data-anchor="cpa-card"><div class="label">Cost per conversion</div><div class="big">$12.48</div><div class="delta">▼ $0.82</div></div>
 <div class="card" data-anchor="spend-card"><div class="label">Ad spend</div><div class="big">$48.1K</div><div class="delta">▲ 4.2%</div></div>
</section>
<section class="card" style="margin-top:12px" data-anchor="trend-chart"><div class="label">Daily conversions</div>
 <div class="bar"><i style="height:40%"></i><i style="height:55%"></i><i style="height:48%"></i><i style="height:70%"></i><i style="height:62%"></i><i style="height:84%"></i><i style="height:76%"></i></div></section>
<section class="card" style="margin-top:12px" data-anchor="top-campaigns"><div class="label">Top campaigns</div>
 <table><tr><th>Campaign</th><th>Conversions</th><th>CVR</th></tr><tr><td>Winter sale retargeting</td><td>1,204</td><td>4.8%</td></tr><tr><td>New sign-up push</td><td>882</td><td>3.1%</td></tr><tr><td>App install campaign</td><td>640</td><td>2.2%</td></tr></table></section>
</body></html>`

const NOTES_MD = `# Conversion rate card — decision notes

## Goal

Show yesterday's conversion rate at a glance, and how it moved against the comparison period.

## Options

- **A. Big number** — 3.42% at 40px, the delta below it at 12px.
- **B. Sparkline** — the number with a 14-day line under it.

## Recommendation

Option A for the top row of the dashboard; option B on the campaign detail page.

## Open questions

1. Should the delta use pp (percentage points) or %?
2. Do we show the comparison period inside the card?

## Sources

Mockup \`preview.html\` from Run A, and the spec \`cvr-card-spec.pdf\`.
`

// 꾸밈이 없는 본문 조각 (AI 가 쓰다 만 파일도 결과물에 잡힌다)
const BARE_HTML = `<h1>Weekly rollup columns</h1>
<p>Columns the weekly billing report needs, from the <a href="#notes">planning notes</a>.</p>
<h2>Columns</h2>
<table><thead><tr><th>Column</th><th>Source</th></tr></thead><tbody>
<tr><td>Week</td><td><code>invoice.issued_at</code></td></tr>
<tr><td>Billed</td><td><code>invoice.total</code></td></tr>
</tbody></table>`

// 2쪽짜리 PDF (Helvetica, 글자를 고를 수 있다)
export const SPEC_PDF = 'JVBERi0xLjQKMSAwIG9iago8PCAvVHlwZSAvQ2F0YWxvZyAvUGFnZXMgMiAwIFIgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL1R5cGUgL1BhZ2VzIC9LaWRzIFszIDAgUiA0IDAgUl0gL0NvdW50IDIgPj4KZW5kb2JqCjMgMCBvYmoKPDwgL1R5cGUgL1BhZ2UgL1BhcmVudCAyIDAgUiAvTWVkaWFCb3ggWzAgMCA1OTUgODQyXSAvUmVzb3VyY2VzIDw8IC9Gb250IDw8IC9GMSA3IDAgUiAvRjIgOCAwIFIgPj4gPj4gL0NvbnRlbnRzIDUgMCBSID4+CmVuZG9iago0IDAgb2JqCjw8IC9UeXBlIC9QYWdlIC9QYXJlbnQgMiAwIFIgL01lZGlhQm94IFswIDAgNTk1IDg0Ml0gL1Jlc291cmNlcyA8PCAvRm9udCA8PCAvRjEgNyAwIFIgL0YyIDggMCBSID4+ID4+IC9Db250ZW50cyA2IDAgUiA+PgplbmRvYmoKNSAwIG9iago8PCAvTGVuZ3RoIDEyNTggPj4Kc3RyZWFtCkJUIC9GMiAyMiBUZiA2MCA3NzAgVGQgKENvbnZlcnNpb24gcmF0ZSBjYXJkKSBUaiBFVApCVCAvRjEgMTAgVGYgNjAgNzQ4IFRkIChTcGVjIGZvciBlbmdpbmVlcmluZyAtIFJ1biBBIC0gMTggRGVjIDIwMjYpIFRqIEVUCkJUIC9GMiAxMyBUZiA2MCA3MTIgVGQgKDEuIExheW91dCkgVGogRVQKQlQgL0YxIDExIFRmIDYwIDY5NCBUZCAoVGhlIGNhcmQgc2l0cyBpbiB0aGUgZmlyc3Qgc2xvdCBvZiB0aGUgS1BJIHJvdy4gV2lkdGggZm9sbG93cyB0aGUgZ3JpZDspIFRqIEVUCkJUIC9GMSAxMSBUZiA2MCA2ODAgVGQgKHRoZSBtaW5pbXVtIGlzIDE1MCBweC4pIFRqIEVUCkJUIC9GMiAxMyBUZiA2MCA2NDggVGQgKDIuIFR5cGUgYW5kIGNvbG9yKSBUaiBFVApCVCAvRjEgMTEgVGYgNjAgNjI4IFRkIChQYXJ0KSBUaiBFVApCVCAvRjEgMTEgVGYgMjAwIDYyOCBUZCAoU2l6ZSkgVGogRVQKQlQgL0YxIDExIFRmIDMwMCA2MjggVGQgKFdlaWdodCkgVGogRVQKQlQgL0YxIDExIFRmIDQwMCA2MjggVGQgKENvbG9yKSBUaiBFVAowLjg1IDAuODYgMC44OCBSRyAwLjggdyA2MCA2MjAgbSA1MzUgNjIwIGwgUwpCVCAvRjEgMTEgVGYgNjAgNjA0IFRkIChMYWJlbCkgVGogRVQKQlQgL0YxIDExIFRmIDIwMCA2MDQgVGQgKDEyIHB4KSBUaiBFVApCVCAvRjEgMTEgVGYgMzAwIDYwNCBUZCAoNDAwKSBUaiBFVApCVCAvRjEgMTEgVGYgNDAwIDYwNCBUZCAoaW5rMikgVGogRVQKQlQgL0YxIDExIFRmIDYwIDU4NCBUZCAoTnVtYmVyKSBUaiBFVApCVCAvRjEgMTEgVGYgMjAwIDU4NCBUZCAoNDAgcHgpIFRqIEVUCkJUIC9GMSAxMSBUZiAzMDAgNTg0IFRkICg3MDApIFRqIEVUCkJUIC9GMSAxMSBUZiA0MDAgNTg0IFRkIChpbmspIFRqIEVUCkJUIC9GMSAxMSBUZiA2MCA1NjQgVGQgKERlbHRhKSBUaiBFVApCVCAvRjEgMTEgVGYgMjAwIDU2NCBUZCAoMTIgcHgpIFRqIEVUCkJUIC9GMSAxMSBUZiAzMDAgNTY0IFRkICg0MDApIFRqIEVUCkJUIC9GMSAxMSBUZiA0MDAgNTY0IFRkIChvayAvIGRhbmdlcikgVGogRVQKQlQgL0YyIDEzIFRmIDYwIDUyOCBUZCAoMy4gRGVsdGEgcnVsZSkgVGogRVQKQlQgL0YxIDExIFRmIDYwIDUxMCBUZCAoU2hvdyB0aGUgY2hhbmdlIGluIHBlcmNlbnRhZ2UgcG9pbnRzIGFnYWluc3QgdGhlIHNhbWUgcGVyaW9kIGxhc3Qgd2Vlay4pIFRqIEVUCkJUIC9GMSAxMSBUZiA2MCA0OTYgVGQgKFVwIGlzIGdyZWVuLCBkb3duIGlzIG9yYW5nZS4pIFRqIEVUCkJUIC9GMSA5IFRmIDI5MiA0MCBUZCAoMSkgVGogRVQKZW5kc3RyZWFtCmVuZG9iago2IDAgb2JqCjw8IC9MZW5ndGggMTA3NCA+PgpzdHJlYW0KQlQgL0YyIDE2IFRmIDYwIDc3MCBUZCAoNC4gRGFpbHkgY29udmVyc2lvbnMpIFRqIEVUCkJUIC9GMSAxMCBUZiA2MCA3NTIgVGQgKExhc3QgNyBkYXlzLCBhbGwgYWR2ZXJ0aXNlcnMpIFRqIEVUCjAuOCAwLjgyIDAuODYgUkcgMC44IHcgOTAgNTIwIG0gNTM1IDUyMCBsIFMgOTAgNTIwIG0gOTAgNzIwIGwgUwowLjYyIDAuNyAxIHJnIDExMCA1MjAgNDAgODggcmUgZgowLjYyIDAuNyAxIHJnIDE3MCA1MjAgNDAgMTIxLjAwMDAwMDAwMDAwMDAxIHJlIGYKMC42MiAwLjcgMSByZyAyMzAgNTIwIDQwIDEwNS42MDAwMDAwMDAwMDAwMSByZSBmCjAuNjIgMC43IDEgcmcgMjkwIDUyMCA0MCAxNTQgcmUgZgowLjYyIDAuNyAxIHJnIDM1MCA1MjAgNDAgMTM2LjQgcmUgZgowLjYyIDAuNyAxIHJnIDQxMCA1MjAgNDAgMTg0LjggcmUgZgowLjYyIDAuNyAxIHJnIDQ3MCA1MjAgNDAgMTY3LjIwMDAwMDAwMDAwMDAyIHJlIGYKQlQgL0YxIDkgVGYgMTE4IDUwNiBUZCAoTW9uKSBUaiBFVApCVCAvRjEgOSBUZiAxNzggNTA2IFRkIChUdWUpIFRqIEVUCkJUIC9GMSA5IFRmIDIzOCA1MDYgVGQgKFdlZCkgVGogRVQKQlQgL0YxIDkgVGYgMjk4IDUwNiBUZCAoVGh1KSBUaiBFVApCVCAvRjEgOSBUZiAzNTggNTA2IFRkIChGcmkpIFRqIEVUCkJUIC9GMSA5IFRmIDQxOCA1MDYgVGQgKFNhdCkgVGogRVQKQlQgL0YxIDkgVGYgNDc4IDUwNiBUZCAoU3VuKSBUaiBFVApCVCAvRjEgOSBUZiA3MiA1MTYgVGQgKDApIFRqIEVUCkJUIC9GMSA5IFRmIDY2IDYyNiBUZCAoNTAwKSBUaiBFVApCVCAvRjEgOSBUZiA2NiA3MTIgVGQgKDkwMCkgVGogRVQKQlQgL0YyIDEzIFRmIDYwIDQ2MCBUZCAoNS4gRW1wdHkgYW5kIGVycm9yIHN0YXRlcykgVGogRVQKQlQgL0YxIDExIFRmIDYwIDQ0MiBUZCAoV2l0aCBubyBkYXRhLCB0aGUgY2FyZCBzaG93cyBhbiBlbSBkYXNoIGFuZCB0aGUgbGFiZWwgc3RheXMuKSBUaiBFVApCVCAvRjEgMTEgVGYgNjAgNDI4IFRkIChPbiBlcnJvciBpdCBrZWVwcyB0aGUgbGFzdCB2YWx1ZSBhbmQgYWRkcyBhIHJldHJ5IGxpbmsuKSBUaiBFVApCVCAvRjEgOSBUZiAyOTIgNDAgVGQgKDIpIFRqIEVUCmVuZHN0cmVhbQplbmRvYmoKNyAwIG9iago8PCAvVHlwZSAvRm9udCAvU3VidHlwZSAvVHlwZTEgL0Jhc2VGb250IC9IZWx2ZXRpY2EgL0VuY29kaW5nIC9XaW5BbnNpRW5jb2RpbmcgPj4KZW5kb2JqCjggMCBvYmoKPDwgL1R5cGUgL0ZvbnQgL1N1YnR5cGUgL1R5cGUxIC9CYXNlRm9udCAvSGVsdmV0aWNhLUJvbGQgL0VuY29kaW5nIC9XaW5BbnNpRW5jb2RpbmcgPj4KZW5kb2JqCnhyZWYKMCA5CjAwMDAwMDAwMDAgNjU1MzUgZiAKMDAwMDAwMDAwOSAwMDAwMCBuIAowMDAwMDAwMDU4IDAwMDAwIG4gCjAwMDAwMDAxMjEgMDAwMDAgbiAKMDAwMDAwMDI1NyAwMDAwMCBuIAowMDAwMDAwMzkzIDAwMDAwIG4gCjAwMDAwMDE3MDMgMDAwMDAgbiAKMDAwMDAwMjgyOSAwMDAwMCBuIAowMDAwMDAyOTI2IDAwMDAwIG4gCnRyYWlsZXIKPDwgL1NpemUgOSAvUm9vdCAxIDAgUiA+PgpzdGFydHhyZWYKMzAyOAolJUVPRgo='
// 막대 그래프 SVG (세로축 이름 없음)
const CHART_SVG = 'PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSIxMDgwIiBoZWlnaHQ9IjU0MCIgdmlld0JveD0iMCAwIDU0MCAyNzAiPjxyZWN0IHdpZHRoPSI1NDAiIGhlaWdodD0iMjcwIiBmaWxsPSIjZmZmIi8+PHRleHQgeD0iMjAiIHk9IjI2IiBmb250LWZhbWlseT0iSGVsdmV0aWNhLCBBcmlhbCwgc2Fucy1zZXJpZiIgZm9udC1zaXplPSIxNCIgZm9udC13ZWlnaHQ9IjcwMCIgZmlsbD0iIzFkMjMzMCI+RGFpbHkgY29udmVyc2lvbnM8L3RleHQ+PGxpbmUgeDE9IjU2IiB5MT0iMjMwIiB4Mj0iNTMwIiB5Mj0iMjMwIiBzdHJva2U9IiNjZmQ1ZGUiLz48bGluZSB4MT0iNTYiIHkxPSI1MCIgeDI9IjU2IiB5Mj0iMjMwIiBzdHJva2U9IiNjZmQ1ZGUiLz48ZyBmb250LWZhbWlseT0iSGVsdmV0aWNhLCBBcmlhbCwgc2Fucy1zZXJpZiIgZm9udC1zaXplPSIxMSIgZmlsbD0iIzViNjM3MiIgdGV4dC1hbmNob3I9ImVuZCI+PHRleHQgeD0iNDgiIHk9IjIzNCI+MDwvdGV4dD48dGV4dCB4PSI0OCIgeT0iMTM0Ij41MDA8L3RleHQ+PHRleHQgeD0iNDgiIHk9IjU0Ij45MDA8L3RleHQ+PC9nPjxnIGZpbGw9IiM5ZmIzZmYiPjxyZWN0IHg9IjcwIiB5PSIxNTAiIHdpZHRoPSI0NCIgaGVpZ2h0PSI4MCIgcng9IjQiLz48cmVjdCB4PSIxMzYiIHk9IjEyMCIgd2lkdGg9IjQ0IiBoZWlnaHQ9IjExMCIgcng9IjQiLz48cmVjdCB4PSIyMDIiIHk9IjEzNCIgd2lkdGg9IjQ0IiBoZWlnaHQ9Ijk2IiByeD0iNCIvPjxyZWN0IHg9IjI2OCIgeT0iOTAiIHdpZHRoPSI0NCIgaGVpZ2h0PSIxNDAiIHJ4PSI0Ii8+PHJlY3QgeD0iMzM0IiB5PSIxMDYiIHdpZHRoPSI0NCIgaGVpZ2h0PSIxMjQiIHJ4PSI0Ii8+PHJlY3QgeD0iNDAwIiB5PSI2MiIgd2lkdGg9IjQ0IiBoZWlnaHQ9IjE2OCIgcng9IjQiLz48cmVjdCB4PSI0NjYiIHk9Ijc4IiB3aWR0aD0iNDQiIGhlaWdodD0iMTUyIiByeD0iNCIvPjwvZz48ZyBmb250LWZhbWlseT0iSGVsdmV0aWNhLCBBcmlhbCwgc2Fucy1zZXJpZiIgZm9udC1zaXplPSIxMiIgZmlsbD0iIzViNjM3MiIgdGV4dC1hbmNob3I9Im1pZGRsZSI+PHRleHQgeD0iOTIiIHk9IjI1MiI+TW9uPC90ZXh0Pjx0ZXh0IHg9IjE1OCIgeT0iMjUyIj5UdWU8L3RleHQ+PHRleHQgeD0iMjI0IiB5PSIyNTIiPldlZDwvdGV4dD48dGV4dCB4PSIyOTAiIHk9IjI1MiI+VGh1PC90ZXh0Pjx0ZXh0IHg9IjM1NiIgeT0iMjUyIj5Gcmk8L3RleHQ+PHRleHQgeD0iNDIyIiB5PSIyNTIiPlNhdDwvdGV4dD48dGV4dCB4PSI0ODgiIHk9IjI1MiI+U3VuPC90ZXh0PjwvZz48L3N2Zz4K'

const RUN_DIR = '/Users/alex/.tting/workspace/acme/project/web/git/runs/r4003'
export const kindOf = (name: string): PreviewKind =>
  /\.(md|markdown|txt)$/i.test(name) ? 'doc' : /\.html?$/i.test(name) ? 'html' : /\.pdf$/i.test(name) ? 'pdf' : /\.(png|jpe?g|gif|webp|svg)$/i.test(name) ? 'image' : /\.(py|tsx?|jsx?|rs|sql|css|json|ya?ml|sh)$/i.test(name) ? 'code' : 'other'

type Row = { id: string; task_id: string; run_id: string | null; session_id: string | null; path: string; origin: Preview['origin']; seq: number | null; minAgo: number; size: number }
const ROWS: Row[] = EMPTY
  ? []
  : [
      { id: 'PV1', task_id: 'T1002', run_id: 'R4003', session_id: null, path: `${RUN_DIR}/preview.html`, origin: 'handed', seq: 2, minAgo: 80, size: 5_812 },
      { id: 'PV2', task_id: 'T1002', run_id: 'R4003', session_id: null, path: `${RUN_DIR}/out/cvr-card-spec.pdf`, origin: 'found', seq: null, minAgo: 75, size: 3_273 },
      { id: 'PV3', task_id: 'T1002', run_id: 'R4003', session_id: null, path: `${RUN_DIR}/out/daily-conversions.svg`, origin: 'found', seq: null, minAgo: 74, size: 1_296 },
      { id: 'PV4', task_id: 'T1002', run_id: null, session_id: 'S3002', path: '/Users/alex/.tting/workspace/acme/cvr-card-notes.md', origin: 'found', seq: 3, minAgo: 87, size: 642 },
      { id: 'PV5', task_id: 'T1016', run_id: null, session_id: 'S3207', path: '/Users/alex/.tting/workspace/acme/rollup-columns.html', origin: 'found', seq: null, minAgo: 60 * 24 * 30, size: 412 },
    ]

const view = (r: Row): Preview => ({
  id: r.id,
  task: `#${r.task_id}`,
  run_id: r.run_id,
  session_id: r.session_id,
  path: r.path,
  name: r.path.split('/').pop() ?? r.path,
  kind: kindOf(r.path),
  origin: r.origin,
  size: r.size,
  mtime: iso(r.minAgo),
  exists: true,
  seq: r.seq,
  created_at: iso(r.minAgo),
  updated_at: iso(r.minAgo),
})

const row = (id: string): Row => {
  const r = ROWS.find((x) => x.id === id)
  if (!r) throw new FixtureError('not_found', `preview ${id}`)
  return r
}

const COMMENTS: PreviewComment[] = EMPTY
  ? []
  : [
      {
        id: 'pc1',
        n: 1,
        task: '#T1002',
        preview_id: 'PV1',
        run_id: 'R4003',
        anchor: 'cvr-card',
        quote: null,
        body: 'Make the conversion rate number bigger and the delta smaller.',
        sent_at: iso(90),
        sent_to: 'run:R4003',
        answer_state: 'addressed',
        answer: 'Set the number to 40px and the delta to 12px.',
        answered_at: iso(82),
        addressed: true,
        created_at: iso(95),
      },
      {
        id: 'pc2',
        n: 2,
        task: '#T1002',
        preview_id: 'PV1',
        run_id: 'R4003',
        anchor: null,
        quote: 'vs. last week',
        body: 'Change this to "WoW" so it matches the wording on the other screens.',
        sent_at: null,
        created_at: iso(30),
      },
    ]

/** 고친 것을 보여 주려고 보낸 뒤 바꾸는 내용 */
const FIXED = new Set<string>()

function changed() {
  emitLocal({ kind: 'changed', data: { scope: 'previews' } })
}

const taskOfRef = (ref: string) => ref.replace(/^#/, '')
const commentsOfTask = (task: string) => COMMENTS.filter((c) => c.task === `#${task}`)

function target(c: PreviewComment): string {
  if (c.quote) return `${c.page ? `p${c.page} ` : ''}"${c.quote}"`
  if (c.anchor) return c.anchor.startsWith('L') ? c.anchor : `#${c.anchor}`
  if (c.mark === 'text') return 'text on image'
  if (c.mark === 'pin') return 'point'
  if (c.rect) return c.page ? `p${c.page} region` : 'region'
  return ''
}

function deliver(list: PreviewComment[], to: string, said: string) {
  const at = new Date().toISOString()
  for (const c of list) {
    c.sent_at = at
    c.sent_to = to
  }
  const comments: SentComment[] = list.map((c) => ({ n: c.n, file: row(c.preview_id ?? '').path.split('/').pop() ?? '', target: target(c), body: c.body }))
  const run = to.startsWith('run:') ? RUNS.find((r) => `run:${r.id}` === to) : undefined
  const session = run ? run.session_id : to.replace(/^chat:/, '')
  if (!session) return
  push(session, 'user', `[Comments] ${list.length}\n${said}`, { comments, said, ...(run ? { run: run.id } : {}) })
  simulateReply(session, `Read ${list.length} comment(s). Applying them now.`)
  setTimeout(() => {
    for (const c of list) {
      c.answer_state = 'addressed'
      c.answer = 'Applied.'
      c.answered_at = new Date().toISOString()
      if (c.quote === 'vs. last week') FIXED.add('wow')
    }
    changed()
  }, 2600)
}

const HIDDEN = new Set<string>()

export default {
  'preview.list': ({ task }) => ({ items: ROWS.filter((r) => !HIDDEN.has(r.id) && (`#${r.task_id}` === task || r.task_id === task)).map(view) }),
  'preview.get': ({ id }) => {
    const r = row(id)
    const p = view(r)
    if (p.kind === 'doc') return { preview: p, text: NOTES_MD }
    if (id === 'PV5') return { preview: p, html: BARE_HTML, addressed: [] }
    if (p.kind === 'html') {
      const html = FIXED.has('wow') ? PREVIEW_HTML.replaceAll('vs. last week', 'WoW') : PREVIEW_HTML
      return { preview: p, html, addressed: [...html.matchAll(/data-addressed="(c\d+)"/g)].map((m) => m[1]!) }
    }
    return { preview: p }
  },
  'preview.file': ({ id }) => {
    const p = view(row(id))
    if (p.kind === 'pdf') return { url: `data:application/pdf;base64,${SPEC_PDF}` }
    if (p.kind === 'image') return { url: `data:image/svg+xml;base64,${CHART_SVG}` }
    throw new FixtureError('invalid', 'no file view for this kind')
  },
  'preview.comments': (a) => {
    const items =
      'task' in a ? commentsOfTask(taskOfRef(a.task)) : 'preview' in a ? COMMENTS.filter((c) => c.preview_id === a.preview) : COMMENTS.filter((c) => c.run_id === a.run)
    return { items: items.filter((c) => !c.preview_id || !HIDDEN.has(c.preview_id)).sort((x, y) => x.n - y.n) }
  },
  'preview.add': (a) => {
    const r = row(a.preview)
    const n = Math.max(0, ...commentsOfTask(r.task_id).map((c) => c.n)) + 1
    const c: PreviewComment = {
      id: newId('PC'),
      n,
      task: `#${r.task_id}`,
      preview_id: r.id,
      run_id: r.run_id,
      anchor: a.anchor ?? null,
      quote: a.quote ?? null,
      page: a.page ?? null,
      rect: (a.rect as MarkRect | undefined) ?? null,
      mark: a.mark ?? null,
      body: a.body.trim(),
      sent_at: null,
      created_at: new Date().toISOString(),
    }
    if (!c.body) throw new FixtureError('invalid', 'comment is empty')
    COMMENTS.push(c)
    changed()
    return c
  },
  'preview.edit': ({ id, body }) => {
    const c = COMMENTS.find((x) => x.id === id)
    if (!c) throw new FixtureError('not_found', `comment ${id}`)
    if (c.sent_at) throw new FixtureError('conflict', 'already sent')
    c.body = body.trim()
    changed()
    return c
  },
  'preview.remove': ({ id }) => {
    const i = COMMENTS.findIndex((x) => x.id === id)
    if (i < 0) throw new FixtureError('not_found', `comment ${id}`)
    if (COMMENTS[i]!.sent_at) throw new FixtureError('conflict', 'already sent')
    COMMENTS.splice(i, 1)
    changed()
    return { ok: true }
  },
  'preview.hide': ({ id }) => {
    HIDDEN.add(row(id).id)
    changed()
    return { ok: true }
  },
  'preview.show': ({ id }) => {
    HIDDEN.delete(row(id).id)
    changed()
    return { ok: true }
  },
  'preview.send': ({ task, to, ids, text }) => {
    const unsent = commentsOfTask(taskOfRef(task)).filter((c) => !c.sent_at && (!ids || ids.includes(c.id)))
    if (!unsent.length) throw new FixtureError('invalid', 'no comments to send')
    const chat = SESSIONS.find((s) => s.kind === 'app' && s.task_id === taskOfRef(task))
    const placeOf = (c: PreviewComment) => (to === 'maker' ? (c.run_id ? `run:${c.run_id}` : `chat:${chat?.id ?? ''}`) : to === 'chat' ? `chat:${chat?.id ?? ''}` : to)
    const groups = new Map<string, PreviewComment[]>()
    for (const c of unsent) groups.set(placeOf(c), [...(groups.get(placeOf(c)) ?? []), c])
    for (const [place, list] of groups) deliver(list, place, text ?? '')
    changed()
    emitLocal({ kind: 'changed', data: { scope: 'chat' } })
    return { sent: unsent.length, to: [...groups.keys()] }
  },
} satisfies Handlers
