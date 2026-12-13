#!/usr/bin/env node
// 축약 조합 (pairwise, 탐욕법): 모든 요인 쌍의 값 조합이 한 번 이상 나오는 최소에 가까운 행 집합.
// 사용: node pairwise.mjs '{"os":["mac","linux"],"db":["pg","none"],"lang":["ko","en","ja"]}'
const input = JSON.parse(process.argv[2] ?? '{}');
const names = Object.keys(input);
const values = names.map((n) => input[n]);
const key = (i, a, j, b) => `${i}:${a}|${j}:${b}`;
const uncovered = new Set();
for (let i = 0; i < names.length; i++)
  for (let j = i + 1; j < names.length; j++)
    for (const a of values[i].keys()) for (const b of values[j].keys()) uncovered.add(key(i, a, j, b));
const rows = [];
const gain = (row) => {
  let g = 0;
  for (let i = 0; i < row.length; i++) for (let j = i + 1; j < row.length; j++) if (uncovered.has(key(i, row[i], j, row[j]))) g++;
  return g;
};
while (uncovered.size > 0 || rows.length === 0) {
  let row = values.map(() => 0);
  // 아직 안 덮인 쌍 하나에서 시작해 요인마다 이득이 가장 큰 값을 고른다
  const first = [...uncovered][0];
  const fixed = new Set();
  if (first) {
    const [[i, a], [j, b]] = first.split('|').map((p) => p.split(':').map(Number));
    row[i] = a;
    row[j] = b;
    fixed.add(i).add(j);
  }
  for (let k = 0; k < names.length; k++) {
    if (fixed.has(k)) continue;
    let best = 0, bestGain = -1;
    for (const v of values[k].keys()) {
      row[k] = v;
      const g = gain(row);
      if (g > bestGain) { best = v; bestGain = g; }
    }
    row[k] = best;
  }
  for (let i = 0; i < row.length; i++) for (let j = i + 1; j < row.length; j++) uncovered.delete(key(i, row[i], j, row[j]));
  rows.push(row);
  if (names.length < 2) break;
}
console.log(JSON.stringify(rows.map((r) => Object.fromEntries(r.map((v, i) => [names[i], values[i][v]]))), null, 2));
