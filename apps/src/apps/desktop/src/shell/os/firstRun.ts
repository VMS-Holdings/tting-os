// 처음 켰을 때의 기본 구성: 바탕화면 폴더에 설명서와 차트 위젯이 읽는 예시 자료를 넣고 차트 위젯을 올린다. 코어가 한 번만 넣게 지킨다.
import { call } from '../../api'
import { showWidget } from './store'

/** 차트 위젯이 읽는 바탕화면 폴더의 CSV. 첫 칸이 이름, 둘째 칸이 값이다 */
export const CHART_FILE = 'sample-metrics.csv'
const CHART_TEXT = 'day,visits\nMon,120\nTue,180\nWed,150\nThu,210\nFri,260\nSat,90\nSun,70\n'

let asked = false

export function firstRun(guide: { name: string; text: string }): void {
  if (asked) return
  asked = true
  call('disk.seed', { files: [guide, { name: CHART_FILE, text: CHART_TEXT }] })
    .then((r) => r.seeded && showWidget('chart'))
    .catch(() => {
      /* 못 넣어도 앱은 그대로 쓴다. 다음 실행에서 다시 해 본다 */
    })
}
