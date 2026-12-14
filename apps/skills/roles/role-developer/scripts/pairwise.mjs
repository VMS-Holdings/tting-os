#!/usr/bin/env node
// Reduced combinations (pairwise, greedy): a near-minimal set of rows in which every value pair of every factor pair appears at least once.
// Usage: node pairwise.mjs '{"os":["mac","linux"],"db":["pg","none"],"lang":["ko","en","ja"]}'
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
  // Start from one uncovered pair and pick, for each factor, the value with the largest gain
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
