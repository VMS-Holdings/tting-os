#!/usr/bin/env python3
"""Draws the AS-IS and TO-BE topology (the running parts and which one calls which) as inline SVG and prints an HTML fragment.

    python3 -I topology.py spec.json [--lang ko|en] [--id topo] > topology.html     # next to doc.json; an include block pulls it in

--lang is the language of the title, the key and the 「추정:」 mark (default ko; give en for an English edition).
--id is the prefix of the element ids. A second topology in the same document needs another one (--id topo2), or its ids repeat.

spec.json:
{
  "asis": {                                # null (or omitted) only when none of these parts ran before
    "zones": [{"id": "ext", "name": "외부 서비스", "note": "지금 쓰는 계정"}],     # where a part runs: an account, a cluster, a device
    "nodes": [{"id": "sentry", "zone": "ext", "name": "Sentry", "sub": "sentry.io"}],   # sub: one string or a list of two
    "links": [{"from": "sentry", "to": "slack", "n": 1, "label": "알림을 보낸다"}]       # n: the order of the call
  },
  "tobe": { ... same shape ... },
  "asis_note": "이 일을 하던 구성 요소가 없었다 (docs/runbook.md:12)",                    # shown instead of a diagram when a side is null
  "keep_order": false                      # true keeps the zones and nodes in the order written
}

What to write
- A node is a part that runs on its own. A part inside another (an agent in a workflow, a tool run inside a build) is a sub line
  of that node, not a node. Work a person does by hand is not a part: draw the tool they used, in a zone named for where it ran,
  and say in its sub line that a person drives it.
- A link is one call from one part to another. Two calls between the same two parts at different moments are two links, each
  with its own number. "both": true is for one exchange that goes both ways.
- A link with "n" gets a numbered badge. One without is drawn thin: a connection that is not a step (a secret read, a model call).
  Give every numbered link a "label" and the script lists the steps under the diagram; labelling only some of them is an error.
  A label on a link without a number is listed after the steps. "est": true puts 추정: (Assumed:) before the label of a link
  you could not find evidence for.
- Write each side as it really is: a part that already exists goes on both sides under the same id.

What the script does
- It places the parts: zones are rows, the nodes of a zone sit side by side, nodes outside every zone share one row without a
  frame, and both sides share the columns, so a part that exists on both sides is at the same x on both. It tries the orders of the
  rows and of the nodes in each row and keeps the one with the fewest crossings and bends; with five rows or more (the zones,
  plus the row of nodes outside them) it starts from the order written and swaps rows from there. Never give coordinates and
  never edit the SVG.
- Lines are horizontal and vertical only. They run in the gaps between the boxes, one track each, and never pass through a box or
  through a zone that neither end is in. Crossings left in the grid drawing are counted on stderr.
- It compares the two sides and marks: + a part only TO-BE has, − one only AS-IS has, ~ one whose name or sub line differs.
  A link is new (or gone) when the other side has no link between the same two parts, in either direction; a changed number or
  label is not marked. A zone whose parts are all new (or gone) is drawn with the line of new (or gone) things.
- Limits: 12 nodes and 5 zones a side; 5 nodes in a zone (or outside every zone) on one side, 6 over both sides, since a zone
  is as wide as all the parts it holds on either side. Past that the script exits with an error: keep the parts that changed
  and their direct neighbours.
- Each side is drawn twice: the grid, and one column (parts stacked, lines down the sides) that the template shows instead on
  screens narrower than 760px. A diagram wider than half the page makes the pair stack (class "wide").
- Colours and fonts come from the template's CSS (.topo rules); the SVG carries classes only. Standard library only.
"""
import heapq
import html
import itertools
import json
import sys

GAP = 12                    # distance between two parallel lines: a badge on one of them leaves the next one free
CLEAR = 12                  # free space on each side of a bundle of lines
FP, FH, FB = 12, 30, 12     # zone frame: side padding, header (holds the zone name), bottom padding
MIN_GUT, MIN_CH = 56, 52    # narrowest gap between two columns, two rows: room for an arrow and a badge
MIN_BAND = 28               # free space between two frames, or a frame and a box: a badge fits on a line crossing it
BADGE = 9                   # radius of a number badge
STAGGER = 24                # extra room a gap gets for each further numbered line that crosses it beside another
STR = {
    'ko': {'none': '없음', 'title': '{side} 구성도', 'desc': '구역 {z}개, 구성 요소 {n}개, 연결 {l}개.', 'est': '추정:',
           'key_mark': '<b>+</b> 신설, <b>−</b> 삭제, <b>~</b> 변경.', 'key_line': '색이 든 굵은 선은 TO-BE 에만, 점선은 AS-IS 에만 있다.',
           'key_n': '번호는 호출 순서다.', 'key_thin': '번호 없는 가는 선은 순서와 무관한 연결이다.'},
    'en': {'none': 'None', 'title': '{side} topology', 'desc': '{z} zones, {n} parts, {l} links.', 'est': 'Assumed:',
           'key_mark': '<b>+</b> added, <b>−</b> removed, <b>~</b> changed.', 'key_line': 'A heavy coloured line is in TO-BE only, a dashed one in AS-IS only.',
           'key_n': 'Numbers give the order of the calls.', 'key_thin': 'A thin line without a number is a connection that is not a step.'},
}


def die(msg):
    sys.stderr.write(f'topology.py: {msg}\n')
    raise SystemExit(2)


def units(text):
    """Width of a string in half-width characters: a CJK character counts as two, a capital or another wide letter as one and a third."""
    return sum(2 if ord(c) > 0x2E7F else 1.5 if c in 'MW' else 1.35 if c in 'mw@%&' else 1.2 if c.isupper() else 1 for c in text)


def subs(node):
    s = node.get('sub') or []
    return [s] if isinstance(s, str) else list(s)


# ---------------------------------------------------------------- reading the spec

def read_side(side, key):
    """Checks one side and returns (zones, nodes, links)."""
    if not isinstance(side, dict):
        die(f'{key}: must be an object with "zones", "nodes" and "links"')
    zones, nodes, links = side.get('zones') or [], side.get('nodes') or [], side.get('links') or []
    for what, items in (('zones', zones), ('nodes', nodes), ('links', links)):
        if not isinstance(items, list) or any(not isinstance(i, dict) for i in items):
            die(f'{key}: "{what}" must be a list of objects')
    zid = [z.get('id') for z in zones]
    nid = [n.get('id') for n in nodes]
    for ids, what in ((zid, 'zone'), (nid, 'node')):
        for i in ids:
            if not isinstance(i, str) or not i or i.startswith('~') or ids.count(i) > 1:
                die(f'{key}: every {what} needs an id of its own, a string that does not start with ~ (found {i!r})')
    if not nodes:
        die(f'{key}: no nodes. Leave the side out (null) and say why in "{key}_note"')
    if len(nodes) > 12 or len(zones) > 5:
        die(f'{key}: {len(nodes)} nodes in {len(zones)} zones. Keep the parts that changed and their direct neighbours '
            f'(12 nodes and 5 zones at most), or use a table.')
    for z in zones:
        if not isinstance(z.get('name', z['id']), str) or not isinstance(z.get('note') or '', str):
            die(f'{key}: the name and note of zone {z["id"]} must be strings')
    for n in nodes:
        if not isinstance(n.get('name'), str) or not n['name']:
            die(f'{key}: node {n["id"]} needs a name (a string)')
        if n.get('zone') is not None and n['zone'] not in zid:
            die(f'{key}: node {n["id"]} names zone {n["zone"]!r}, which is not listed')
        if not isinstance(n.get('sub') or [], (str, list)) or any(not isinstance(x, str) for x in subs(n)):
            die(f'{key}: the sub line of node {n["id"]} must be a string or a list of strings')
        if len(subs(n)) > 2:
            die(f'{key}: node {n["id"]} has {len(subs(n))} sub lines, two at most')
    for z in zid + [None]:
        k = sum(1 for n in nodes if n.get('zone') == z)
        if z is not None and not k:
            die(f'{key}: zone {z} has no nodes')
        if k > 5:
            die(f'{key}: {"zone " + z if z else "the nodes outside every zone"}: {k} nodes, five at most. '
                f'Split the zone or keep the parts that changed.')
    seen_n = set()
    for ln in links:
        for end in ('from', 'to'):
            if ln.get(end) not in nid:
                die(f'{key}: a link names node {ln.get(end)!r}, which is not listed')
        if ln['from'] == ln['to']:
            die(f'{key}: a link from {ln["from"]} to itself cannot be drawn; say it in the node\'s sub line')
        n = ln.get('n')
        if n is not None:
            if isinstance(n, bool) or not isinstance(n, int) or n < 1 or n > 99 or n in seen_n:
                die(f'{key}: link numbers must be whole numbers from 1 to 99, each used once (found {n!r})')
            seen_n.add(n)
        if not isinstance(ln.get('label') or '', str):
            die(f'{key}: the label of the link from {ln["from"]} to {ln["to"]} must be a string')
        if ln.get('est') and not ln.get('label'):
            die(f'{key}: the link from {ln["from"]} to {ln["to"]} is marked "est" but has no label to carry the mark')
    numbered = [ln for ln in links if ln.get('n') is not None]
    missing = [ln['n'] for ln in numbered if not ln.get('label')]
    if missing and len(missing) < len(numbered):
        die(f'{key}: links {", ".join(map(str, sorted(missing)))} have no label while others have one. Label every numbered link, or none: '
            f'the list of steps is printed only when it is complete.')
    return zones, nodes, links


def zone_key(node):
    """Zone id of a node; the nodes outside every zone share one row with no frame, kept under the key ~."""
    return node['zone'] if node.get('zone') is not None else '~'


def union(spec):
    """What both sides hold together: zone order, the nodes of each zone, node -> zone, and the links as unordered pairs."""
    sides = [spec[k] for k in ('tobe', 'asis') if spec.get(k)]
    sides.sort(key=lambda s: -len(s['nodes']))
    zorder, members, zone_of, pairs = [], {}, {}, {}
    for s in sides:
        for n in s['nodes']:
            z = zone_key(n)
            if zone_of.setdefault(n['id'], z) != z:
                die(f'node {n["id"]} is in zone {zone_of[n["id"]]} on one side and {z} on the other. '
                    f'A part that moved is two nodes with two ids.')
        # zones in the order written; a zone only the smaller side has goes after the zone written before it
        seq = [z['id'] for z in s.get('zones', [])]
        seq += [zone_key(n) for n in s['nodes'] if zone_key(n) not in seq]
        prev = None
        for z in seq:
            if z not in zorder:
                zorder.insert(zorder.index(prev) + 1 if prev is not None else 0, z)
            prev = z
        for n in s['nodes']:
            if n['id'] not in members.setdefault(zone_key(n), []):
                members[zone_key(n)].append(n['id'])
        for ln in s['links']:
            p = tuple(sorted((ln['from'], ln['to'])))
            pairs[p] = pairs.get(p, 0) + (2 if ln.get('n') is not None else 1)      # a step counts twice a plain connection
    for z, m in members.items():
        if len(m) > 6:
            die(f'{"zone " + z if z != "~" else "the row outside every zone"} holds {len(m)} nodes over both sides, six at most '
                f'(a row wider than that is drawn too small to read). Keep the parts that changed and their direct neighbours.')
    return zorder, members, zone_of, [(a, b, w) for (a, b), w in pairs.items()]


# ---------------------------------------------------------------- choosing rows and columns

def rough_cost(pos, span, pairs):
    """Cheap estimate of how bad an arrangement is: misaligned ends, rows skipped, crossings of the straight lines between ends."""
    cost, segs = 0.0, []
    for u, v, w in pairs:
        (ru, cu), (rv, cv) = pos[u], pos[v]
        dr, dc = abs(ru - rv), abs(cu - cv)
        if dr == 0:
            cost += w * (0 if dc == 1 else 3 + 0.5 * dc)        # not neighbours: the line has to leave the row and come back
            continue
        cost += w * (1.2 * dc + 1.5 * (dr - 1))
        if dr > 1:
            lo, hi = sorted((ru, rv))
            if not any(all(not span[r][0] <= c <= span[r][1] for r in range(lo + 1, hi)) for c in (cu, cv)):
                cost += 2 * w                                    # no straight way past the rows between
        segs.append((cu, ru, cv, rv))
    hits = 0
    for i, (ax, ay, bx, by) in enumerate(segs):
        for cx, cy, dx, dy in segs[i + 1:]:
            if (ax, ay) in ((cx, cy), (dx, dy)) or (bx, by) in ((cx, cy), (dx, dy)):
                continue                                         # two links of one part meet at it, they do not cross
            d1 = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
            d2 = (bx - ax) * (dy - ay) - (by - ay) * (dx - ax)
            if (d1 > 0) == (d2 > 0) or d1 == 0 or d2 == 0:
                continue
            d3 = (dx - cx) * (ay - cy) - (dy - cy) * (ax - cx)
            d4 = (dx - cx) * (by - cy) - (dy - cy) * (bx - cx)
            if (d3 > 0) != (d4 > 0) and d3 != 0 and d4 != 0:
                hits += 1
    return cost + 3 * hits


def arrangements(zorder, members, pairs, keep):
    """Candidate layouts, best first: (rows, node order per zone, column offset per zone)."""
    cols = max(len(m) for m in members.values())
    row_orders = [tuple(zorder)] if keep or len(zorder) > 4 else list(itertools.permutations(zorder))
    found = {}

    def measure(rows, order, off):
        pos, span = {}, {}
        for r, z in enumerate(rows):
            span[r] = (off[z], off[z] + len(order[z]) - 1)
            for i, n in enumerate(order[z]):
                pos[n] = (r, off[z] + i)
        tidy = sum(1 for z in rows for a, b in itertools.combinations(order[z], 2) if members[z].index(a) > members[z].index(b))
        tidy += sum(1 for a, b in itertools.combinations(rows, 2) if zorder.index(a) > zorder.index(b))
        return rough_cost(pos, span, pairs) + 0.01 * tidy          # equal layouts: the one closest to the order written

    for rows in row_orders:
        order = {z: list(members[z]) for z in rows}
        off = {z: 0 for z in rows}
        best = measure(rows, order, off)
        for _ in range(2):
            moved = False
            for z in rows:
                if keep:
                    perms = [list(members[z])]
                elif len(members[z]) <= 4:
                    perms = [list(p) for p in itertools.permutations(members[z])]
                else:                                              # too many orders to try all: swap two parts of the current one
                    perms = [list(order[z])]
                    for a, b in itertools.combinations(range(len(order[z])), 2):
                        q = list(order[z])
                        q[a], q[b] = q[b], q[a]
                        perms.append(q)
                for p in perms:
                    for o in range(cols - len(p) + 1):
                        if p == order[z] and o == off[z]:
                            continue
                        was = order[z], off[z]
                        order[z], off[z] = p, o
                        key = (rows, tuple((y, tuple(order[y]), off[y]) for y in rows))
                        if key not in found:
                            found[key] = measure(rows, order, off)
                        c = found[key]
                        if c < best - 1e-9:
                            best, moved = c, True
                        else:
                            order[z], off[z] = was
            if not moved:
                break
        key = (rows, tuple((z, tuple(order[z]), off[z]) for z in rows))
        found[key] = best
    ranked = sorted(found.items(), key=lambda kv: kv[1])[:16]
    return cols, [(list(k[0]), {z: list(o) for z, o, _ in k[1]}, {z: f for z, _, f in k[1]}) for k, _ in ranked]


# ---------------------------------------------------------------- routing on the grid

DIRS = ((1, 0), (-1, 0), (0, 1), (0, -1))


class Lattice:
    """Routing grid. A cell (row r, column c) has its centre at (2c+1, 2r+1). Even x is a gap between columns, even y a gap between rows."""

    def __init__(self, cells, zone_of, frames, cols, rows, narrow):
        self.zone_of, self.cols, self.rows, self.narrow = zone_of, cols, rows, narrow
        self.at = {n: (2 * c + 1, 2 * r + 1) for n, (r, c) in cells.items()}
        self.occ = {xy: n for n, xy in self.at.items()}
        self.rect = {}
        for n, (r, c) in cells.items():
            z = zone_of[n]
            if z not in frames:                                    # the row outside every zone has no frame: lines may pass between its boxes
                continue
            x0, x1, y0, y1 = self.rect.get(z, (99, -99, 99, -99))
            self.rect[z] = (min(x0, 2 * c + .25), max(x1, 2 * c + 1.75), min(y0, 2 * r + .25), max(y1, 2 * r + 1.75))
        self.hx, self.vy = (60, 46) if narrow else (100, 62)

    def route(self, links):
        """One path per link, as lattice points from the centre of the source to the centre of the target."""
        use, straight = {}, {}
        paths = [None] * len(links)
        order = sorted(range(len(links)), key=lambda i: (sum(abs(a - b) for a, b in zip(self.at[links[i]['from']], self.at[links[i]['to']])), i))
        for i in order:
            path = self.one(links[i]['from'], links[i]['to'], use, straight)
            paths[i] = path
            for a, b in zip(path, path[1:]):
                use[frozenset((a, b))] = use.get(frozenset((a, b)), 0) + 1
            for a, b, c in zip(path, path[1:], path[2:]):
                if (a[0] == b[0]) == (b[0] == c[0]):               # passes straight through b
                    k = (b, 'v' if a[0] == b[0] else 'h')
                    straight[k] = straight.get(k, 0) + 1
        return paths

    def one(self, s, t, use, straight):
        src, dst = self.at[s], self.at[t]
        own = {self.zone_of[s], self.zone_of[t]}
        walls = [r for z, r in self.rect.items() if z not in own]
        best, prev, n = {}, {}, 0
        heap = [(0.0, 0, src, -1)]
        while heap:
            cost, _, at, d = heapq.heappop(heap)
            if best.get((at, d), 1e18) < cost:
                continue
            if at == dst:
                path, k = [at], (at, d)
                while k in prev:
                    k = prev[k]
                    path.append(k[0])
                return path[::-1]
            for nd, (dx, dy) in enumerate(DIRS):
                if d >= 0 and nd == (d ^ 1):
                    continue
                to = (at[0] + dx, at[1] + dy)
                if not (0 <= to[0] <= 2 * self.cols and 0 <= to[1] <= 2 * self.rows):
                    continue
                if to in self.occ and to != dst:
                    continue
                mx, my = (at[0] + to[0]) / 2, (at[1] + to[1]) / 2
                if any(x0 <= mx <= x1 and y0 <= my <= y1 for x0, x1, y0, y1 in walls):
                    continue                                       # a zone neither end is in
                c = cost + (self.hx if dy == 0 else self.vy) + 20 * use.get(frozenset((at, to)), 0)
                if d >= 0 and nd != d:
                    c += 80
                if not self.narrow and dy == 0 and src[1] != dst[1] and (at == src or to == dst):
                    c += 60                                        # rows apart: use the top or bottom of the box, not its side
                if to != dst:
                    c += 90 * straight.get((to, 'v' if dy == 0 else 'h'), 0)
                if self.narrow and to[0] == 0:
                    c += 1                                         # one column: lines go down the right side first
                if c < best.get((to, nd), 1e18):
                    best[(to, nd)] = c
                    prev[(to, nd)] = (at, d)
                    n += 1
                    heapq.heappush(heap, (c, n, to, nd))
        die(f'no way to draw the link from {s} to {t}')


def plan(links, lattice):
    """Routes every link and gives each straight run a track of its own on the line it lies on."""
    paths = lattice.route(links)
    runs, lines = [], {}
    for i, path in enumerate(paths):
        mine, a = [], 0
        while a < len(path) - 1:
            axis = 'h' if path[a + 1][1] == path[a][1] else 'v'
            b = a + 1
            while b + 1 < len(path) and ('h' if path[b + 1][1] == path[b][1] else 'v') == axis:
                b += 1
            k = 0 if axis == 'h' else 1
            ends = [path[a][k], path[b][k]]
            step = .5 if ends[1] > ends[0] else -.5
            if a == 0:
                ends[0] += step                                    # it starts at the edge of the box, not at its centre
            if b == len(path) - 1:
                ends[1] -= step
            run = {'link': i, 'axis': axis, 'coord': path[a][1 - k], 'lo': min(ends), 'hi': max(ends), 'from': path[a], 'to': path[b]}
            mine.append(run)
            lines.setdefault((axis, run['coord']), []).append(run)
            a = b
        runs.append(mine)
    clusters = []
    for key, on in sorted(lines.items()):
        on.sort(key=lambda r: (r['lo'], r['hi'], r['link']))
        group = []                                                 # runs that touch or overlap share a cluster and need tracks of their own
        for r in on:
            if group and r['lo'] > max(x['hi'] for x in group):
                clusters.append(close(key, group))
                group = []
            taken = {x['track'] for x in group if x['hi'] >= r['lo']}
            r['track'] = next(t for t in range(len(group) + 1) if t not in taken)
            group.append(r)
        if group:
            clusters.append(close(key, group))
    return {'links': links, 'runs': runs, 'clusters': clusters}


def close(key, group):
    c = {'key': key, 'runs': group, 'n': max(r['track'] for r in group) + 1}
    c['slot'] = list(range(c['n']))
    for r in group:
        r['cluster'] = c
    return c


def tracks_on(plans, axis, coord):
    return max([c['n'] for p in plans for c in p['clusters'] if c['key'] == (axis, coord)] + [0])


def abreast(plans, axis, at):
    """The most numbered lines that cross the gap at lattice coordinate `at` side by side on one row or column of boxes."""
    most = 0
    for p in plans:
        count = {}
        for runs in p['runs']:
            for r in runs:
                if r['axis'] == axis and r['coord'] % 2 and r['lo'] < at < r['hi'] and p['links'][r['link']].get('n') is not None:
                    count[r['coord']] = count.get(r['coord'], 0) + 1
        most = max([most] + list(count.values()))
    return most


# ---------------------------------------------------------------- from the grid to pixels

def geometry(plans, mine, cells, edges, zone_of, frames, cols, rows, box_w, box_h):
    """Pixel positions of one side. Columns and the gaps between them come from both sides (`plans`, `edges`), so a part
    sits at the same x on both; rows come from this side alone (`mine`, `cells`), so a zone it lacks leaves no empty band."""
    row0, row1, col0, col1 = {}, {}, {}, {}
    for n, (r, c) in cells.items():
        z = zone_of[n]
        row0[z], row1[z] = min(row0.get(z, r), r), max(row1.get(z, r), r)
        col0[z], col1[z] = min(col0.get(z, c), c), max(col1.get(z, c), c)
    framed = [z for z in row0 if z in frames]
    g = {'w': box_w, 'h': box_h, 'colx': [], 'rowy': [], 'gx': [], 'cy': [], 'zone': {}}
    x = 0.0
    for i in range(cols + 1):
        left = FP if i - 1 in edges[1] else 0
        right = FP if i in edges[0] else 0
        t = tracks_on(plans, 'v', 2 * i)
        band = (t - 1) * GAP + 2 * CLEAR if t else 0
        if 0 < i < cols:
            band = max(band, MIN_BAND)
        width = left + right + band
        width = max(width, MIN_GUT + STAGGER * max(0, abreast(plans, 'h', 2 * i) - 1)) if 0 < i < cols else width + 4
        g['gx'].append(x + left + (width - left - right) / 2)
        x += width
        if i < cols:
            g['colx'].append(x)
            x += box_w
    g['width'] = x
    y = 0.0
    more = 0
    for k in range(rows + 1):
        above = FB if any(row1[z] == k - 1 for z in framed) else 0
        below = FH if any(row0[z] == k for z in framed) else 0
        t = tracks_on([mine], 'h', 2 * k)
        band = (t - 1) * GAP + 2 * CLEAR if t else 0
        if 0 < k < rows:
            more = STAGGER * max(0, abreast([mine], 'v', 2 * k) - 1)
            band = max(band, MIN_BAND + more)
        height = above + below + band
        height = max(height, MIN_CH + more) if 0 < k < rows else max(height + 4, 12)
        g['cy'].append(y + above + (height - above - below) / 2)
        y += height
        if k < rows:
            g['rowy'].append(y)
            y += box_h
    g['height'] = y
    for z in framed:
        fx, fy = g['colx'][col0[z]] - FP, g['rowy'][row0[z]] - FH
        g['zone'][z] = (fx, fy, g['colx'][col1[z]] + box_w + FP - fx, g['rowy'][row1[z]] + box_h + FB - fy)
    return g


def offset(run, g):
    c = run['cluster']
    if c['n'] == 1:
        return 0.0
    gap = GAP
    if run['coord'] % 2:                                           # a line through boxes: its tracks have to fit the side of a box
        gap = min(GAP, ((g['w'] - 28) if run['axis'] == 'v' else (g['h'] - 16)) / (c['n'] - 1))
        if gap < 5:
            die('too many lines meet one side of a part. Split the diagram or drop links that are not steps.')
    return (c['slot'][run['track']] - (c['n'] - 1) / 2) * gap


def points(p, i, g):
    """The corner points of link i in pixels, from the edge of the source box to the edge of the target box."""
    def lx(x):
        return g['colx'][(x - 1) // 2] + g['w'] / 2 if x % 2 else g['gx'][x // 2]

    def ly(y):
        return g['rowy'][(y - 1) // 2] + g['h'] / 2 if y % 2 else g['cy'][y // 2]

    def edge(run, node, toward):
        """Where a run meets the box at lattice point `node`, on the side facing `toward`."""
        bx, by = g['colx'][(node[0] - 1) // 2], g['rowy'][(node[1] - 1) // 2]
        if run['axis'] == 'v':
            return (lx(node[0]) + offset(run, g), by + (g['h'] if toward[1] > node[1] else 0))
        return (bx + (g['w'] if toward[0] > node[0] else 0), ly(node[1]) + offset(run, g))

    runs = p['runs'][i]
    pts = [edge(runs[0], runs[0]['from'], runs[0]['to'])]
    for a, b in zip(runs, runs[1:]):
        v, h = (a, b) if a['axis'] == 'v' else (b, a)
        pts.append((lx(v['coord']) + offset(v, g), ly(h['coord']) + offset(h, g)))
    pts.append(edge(runs[-1], runs[-1]['to'], runs[-1]['from']))
    return pts


def segments(pts):
    return [(a, b) for a, b in zip(pts, pts[1:]) if a != b]


def meet(s, t):
    """0 when two orthogonal segments stay apart, 1 when they cross, 3 when they lie on top of each other."""
    (ax, ay), (bx, by) = s
    (cx, cy), (dx, dy) = t
    sh, th = abs(ay - by) < .01, abs(cy - dy) < .01
    if sh != th:
        if th:
            (ax, ay), (bx, by), (cx, cy), (dx, dy) = (cx, cy), (dx, dy), (ax, ay), (bx, by)
        return 1 if min(ax, bx) + .5 < cx < max(ax, bx) - .5 and min(cy, dy) + .5 < ay < max(cy, dy) - .5 else 0
    if sh:
        return 3 if abs(ay - cy) < 4 and min(max(ax, bx), max(cx, dx)) - max(min(ax, bx), min(cx, dx)) > 1 else 0
    return 3 if abs(ax - cx) < 4 and min(max(ay, by), max(cy, dy)) - max(min(ay, by), min(cy, dy)) > 1 else 0


def score(p, g):
    """(crossings and overlaps, bends, length, off-centre straight links) of one drawn side; less is better."""
    segs = [segments(points(p, i, g)) for i in range(len(p['links']))]
    heavy = [2 if ln.get('n') is not None else 1 for ln in p['links']]                # a numbered link is read first: keep it short and straight
    bad = sum(meet(s, t) for a, b in itertools.combinations(range(len(segs)), 2) for s in segs[a] for t in segs[b])
    length = sum(w * (abs(a[0] - b[0]) + abs(a[1] - b[1])) for w, ss in zip(heavy, segs) for a, b in ss)
    drift = sum(abs(offset(r[0], g)) for r in p['runs'] if len(r) == 1)
    return bad, sum(w * (len(s) - 1) for w, s in zip(heavy, segs)), length, drift


def untangle(p, g, full):
    """Reorders the tracks of each bundle so lines that turn the same way nest instead of crossing.
    `full` tries every order of a bundle of up to three lines and swaps of two in a larger one, several times over;
    without it, one round of swaps."""
    count = len(p['links'])
    heavy = [2 if ln.get('n') is not None else 1 for ln in p['links']]

    def shape(i):
        ss = segments(points(p, i, g))
        drift = abs(offset(p['runs'][i][0], g)) if len(p['runs'][i]) == 1 else 0
        flat = [(True, a[1], min(a[0], b[0]), max(a[0], b[0])) if abs(a[1] - b[1]) < .01 else (False, a[0], min(a[1], b[1]), max(a[1], b[1]))
                for a, b in ss]                                    # (horizontal, the coordinate it keeps, where it starts, where it ends)
        return flat, heavy[i] * sum(e - b for _, _, b, e in flat) + 2 * drift

    def hit(s, t):
        """The same verdict as meet(), on the flattened form."""
        if s[0] != t[0]:
            h, v = (s, t) if s[0] else (t, s)
            return 1 if h[2] + .5 < v[1] < h[3] - .5 and v[2] + .5 < h[1] < v[3] - .5 else 0
        return 3 if -4 < s[1] - t[1] < 4 and min(s[3], t[3]) - max(s[2], t[2]) > 1 else 0

    now = [shape(i) for i in range(count)]
    for _ in range(4 if full else 1):
        moved = False
        for c in p['clusters']:
            if c['n'] < 2:
                continue
            touched = sorted({r['link'] for r in c['runs']})
            rest = [i for i in range(count) if i not in touched]

            def cost(shapes):
                bad = sum(hit(s, t) for a in touched for b in rest for s in shapes[a][0] for t in now[b][0])
                bad += sum(hit(s, t) for a, b in itertools.combinations(touched, 2) for s in shapes[a][0] for t in shapes[b][0])
                return bad * 10000 + sum(shapes[a][1] for a in touched)

            best, keep, kept = cost({a: now[a] for a in touched}), c['slot'], None
            tries = itertools.permutations(range(c['n'])) if full and c['n'] <= 3 else (
                [c['slot'][:a] + [c['slot'][b]] + c['slot'][a + 1:b] + [c['slot'][a]] + c['slot'][b + 1:]
                 for a, b in itertools.combinations(range(c['n']), 2)])
            for t in tries:
                c['slot'] = list(t)
                shapes = {a: shape(a) for a in touched}
                v = cost(shapes)
                if v < best - 1e-6:
                    best, keep, kept, moved = v, list(t), shapes, True
            c['slot'] = keep
            for a, sh in (kept or {}).items():
                now[a] = sh
        if not moved:
            break


# ---------------------------------------------------------------- drawing

def rounded(pts, r=7):
    d = [f'M{pts[0][0]:.1f} {pts[0][1]:.1f}']
    for (x0, y0), (x1, y1), (x2, y2) in zip(pts, pts[1:], pts[2:]):
        a = min(r, (abs(x1 - x0) + abs(y1 - y0)) / 2, (abs(x2 - x1) + abs(y2 - y1)) / 2)
        n1, n2 = (abs(x1 - x0) + abs(y1 - y0)) or 1, (abs(x2 - x1) + abs(y2 - y1)) or 1
        d.append(f'L{x1 - (x1 - x0) / n1 * a:.1f} {y1 - (y1 - y0) / n1 * a:.1f}')
        d.append(f'Q{x1:.1f} {y1:.1f} {x1 + (x2 - x1) / n2 * a:.1f} {y1 + (y2 - y1) / n2 * a:.1f}')
    d.append(f'L{pts[-1][0]:.1f} {pts[-1][1]:.1f}')
    return ' '.join(d)


def pull(tip, back, by):
    """The point `by` pixels from `tip` toward `back`."""
    n = (abs(back[0] - tip[0]) + abs(back[1] - tip[1])) or 1
    return (tip[0] + (back[0] - tip[0]) / n * by, tip[1] + (back[1] - tip[1]) / n * by)


def head(tip, back):
    ux, uy = pull((0, 0), (back[0] - tip[0], back[1] - tip[1]), 1)
    bx, by = tip[0] + ux * 9, tip[1] + uy * 9
    return f'M{tip[0]:.1f} {tip[1]:.1f}L{bx - uy * 4.5:.1f} {by + ux * 4.5:.1f}L{bx + uy * 4.5:.1f} {by - ux * 4.5:.1f}Z'


def near(pt, seg):
    (ax, ay), (bx, by) = seg
    return max(min(ax, bx) - pt[0], 0, pt[0] - max(ax, bx)) + max(min(ay, by) - pt[1], 0, pt[1] - max(ay, by))


def draw(side_key, spec, lay, lang, uid, narrow, crowded):
    side = spec[side_key]
    other = spec.get('tobe' if side_key == 'asis' else 'asis')
    t = STR[lang]
    cells, p, g = lay['cells'], lay['plan'], lay['g']
    mark = 'del' if side_key == 'asis' else 'add'
    there = {n['id']: n for n in (other or {}).get('nodes', [])}
    there_links = {frozenset((ln['from'], ln['to'])) for ln in (other or {}).get('links', [])}

    def state(n):
        if n['id'] not in there:
            return mark
        o = there[n['id']]
        return 'mod' if (n['name'], subs(n)) != (o['name'], subs(o)) else ''

    states = {n['id']: state(n) for n in side['nodes']}
    box = {n['id']: (g['colx'][cells[n['id']][1]], g['rowy'][cells[n['id']][0]]) for n in side['nodes']}
    lines = [points(p, i, g) for i in range(len(p['links']))]
    all_segs = [segments(pts) for pts in lines]
    out = []

    # zone frames, then their names where no line runs through the header
    names, label_boxes = [], []
    for z in side.get('zones', []):
        fx, fy, fw, fh = g['zone'][z['id']]
        inside = [n['id'] for n in side['nodes'] if n.get('zone') == z['id']]
        zs = mark if all(states[n] == mark for n in inside) else ''
        out.append(f'<rect class="zone {zs}" x="{fx:.1f}" y="{fy:.1f}" width="{fw:.1f}" height="{fh:.1f}" rx="10"/>')
        label = html.escape(z.get('name', z['id']))
        note = html.escape(z.get('note') or '')
        width = units(z.get('name', z['id'])) * 6.4 + (units(z.get('note') or '') * 5.9 + 14 if note else 0)
        through = sorted(a[0] for ss in all_segs for a, b in ss if abs(a[0] - b[0]) < .01
                         and min(a[1], b[1]) < fy + FH - 4 and max(a[1], b[1]) > fy + 2 and fx < a[0] < fx + fw)
        x, fits = fx + 11, False
        for stop in through + [fx + fw - 2]:
            if stop - 7 - x >= width:
                fits = True
                break
            x = max(x, stop + 7)
        if not fits:
            x = fx + 11
        tail = f'<tspan class="zt" dx="7">{note}</tspan>' if note else ''
        names.append(f'<text class="zl{"" if fits else " over"}" x="{x:.1f}" y="{fy + 16:.1f}">{label}{tail}</text>')
        label_boxes.append((x - 3, fy + 4, x + width + 3, fy + 21))

    # links
    badges = []
    for i, ln in enumerate(p['links']):
        pts = list(lines[i])
        ls = mark if not other or frozenset((ln['from'], ln['to'])) not in there_links else ''
        cls = f'ln {ls}' + ('' if ln.get('n') is not None else ' thin')
        tip_b, tip_a = pts[-1], pts[0]
        heads = [head(pull(tip_b, pts[-2], 1.5), pts[-2])]
        pts[-1] = pull(tip_b, pts[-2], 7)
        if ln.get('both'):
            heads.append(head(pull(tip_a, pts[1], 1.5), pts[1]))
            pts[0] = pull(tip_a, pts[1], 7)
        out.append(f'<path class="{cls.strip()}" d="{rounded(pts)}"/>')
        out += [f'<path class="ah {ls}{"" if ln.get("n") is not None else " thin"}" d="{h}"/>' for h in heads]
        if ln.get('n') is not None:
            badges.append((i, ln, ls))

    # number badges: each goes where it keeps the most room from other lines, arrowheads, frames and zone names,
    # and never on a box, on another badge, or against its own arrowhead
    placed = []
    frame_edges = []
    for fx, fy, fw, fh in g['zone'].values():
        frame_edges += [((fx, fy), (fx + fw, fy)), ((fx, fy + fh), (fx + fw, fy + fh)), ((fx, fy), (fx, fy + fh)), ((fx + fw, fy), (fx + fw, fy + fh))]
    tips = [[lines[i][-1]] + ([lines[i][0]] if ln.get('both') else []) for i, ln in enumerate(p['links'])]
    heads_at = [[(lines[i][-1], pull(lines[i][-1], lines[i][-2], 11))] + ([(lines[i][0], pull(lines[i][0], lines[i][1], 11))] if ln.get('both') else [])
                for i, ln in enumerate(p['links'])]                # each arrowhead as its tip and the middle of its base

    def room(pt, i, half):
        """Free space around a badge centred at pt on link i; negative when it would cover something."""
        least = 99.0
        for q in (pt,):
            for j, ss in enumerate(all_segs):
                if j != i:
                    least = min([least] + [near(q, s) - BADGE for s in ss])
                    least = min([least] + [abs(q[0] - e[0]) + abs(q[1] - e[1]) - BADGE - 8 for e in tips[j]])
            least = min([least] + [near(q, e) - BADGE + 3 for e in frame_edges])
            least = min([least] + [max(x0 - q[0], 0, q[0] - x1) + max(y0 - q[1], 0, q[1] - y1) - BADGE for x0, y0, x1, y1 in label_boxes])
        return least

    def allowed(pt, i, half, strict):
        if any(x - half - 2 < pt[0] < x + g['w'] + half + 2 and y - BADGE - 2 < pt[1] < y + g['h'] + BADGE + 2 for x, y in box.values()):
            return False
        if any(abs(pt[0] - q[0]) < half + h2 + 2 and abs(pt[1] - q[1]) < 2 * BADGE + 2 for q, h2 in placed):
            return False
        if strict > 2 and any(near(pt, sg) < BADGE + 2 for j, ss in enumerate(all_segs) if j != i for sg in ss):
            return False                                           # on the line of another link: the number would read as that link's
        if strict > 1 and any(abs(pt[0] - e[0]) < half + 8 and abs(pt[1] - e[1]) < BADGE + 8
                              for j, hs in enumerate(heads_at) if j != i for h in hs for e in h):
            return False                                           # on the arrowhead of another link (it is 9 wide around its line)
        return not strict or all(abs(pt[0] - e[0]) + abs(pt[1] - e[1]) >= half + 13 for e in tips[i])

    def span(i):
        return sum(abs(a[0] - b[0]) + abs(a[1] - b[1]) for a, b in all_segs[i])

    for i, ln, ls in sorted(badges, key=lambda b: (span(b[0]), b[1]['n'])):                 # the shortest line has the fewest places: it goes first
        half = BADGE
        lean = .5 if ln.get('both') else .4                        # a little toward where the call starts
        spot = None
        for strict in (3, 2, 1, 0):
            best = None
            for a, b in all_segs[i]:
                length = abs(a[0] - b[0]) + abs(a[1] - b[1])
                for k in range(int(length // 2) + 1):
                    f = k * 2 / max(length, 1)
                    pt = (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)
                    if not allowed(pt, i, half, strict):
                        continue
                    key = (min(room(pt, i, half), 5.0), length * (1 - abs(f - lean)))        # room first, then a long stretch
                    if best is None or key > best[0]:
                        best = (key, pt)
            if best:
                spot = best[1]
                break
        if not spot:                                               # no place clear of boxes and badges: the line is too short for its number
            a, b = max(all_segs[i], key=lambda s: abs(s[0][0] - s[1][0]) + abs(s[0][1] - s[1][1]))
            spot = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
            crowded.append(ln['n'])
        placed.append((spot, half))
        two = ' two' if ln['n'] > 9 else ''                         # two digits are set smaller, so every badge is the same circle
        out.append(f'<rect class="bd {ls}" x="{spot[0] - BADGE:.1f}" y="{spot[1] - BADGE:.1f}" width="{2 * BADGE}" height="{2 * BADGE}" rx="{BADGE}"/>'
                   f'<text class="bt {ls}{two}" x="{spot[0]:.1f}" y="{spot[1] + (3.5 if two else 4):.1f}" text-anchor="middle">{ln["n"]}</text>')

    # boxes
    for n in side['nodes']:
        x, y = box[n['id']]
        st = states[n['id']]
        rows_ = [n['name']] + subs(n)
        base = y + (g['h'] - 16 * len(rows_)) / 2 + 12.5
        out.append(f'<g class="nd {st}"><rect class="box" x="{x:.1f}" y="{y:.1f}" width="{g["w"]}" height="{g["h"]}" rx="7"/>')
        out.append(f'<text class="nm" x="{x + g["w"] / 2:.1f}" y="{base:.1f}" text-anchor="middle">{html.escape(n["name"])}</text>')
        for k, s in enumerate(subs(n)):
            out.append(f'<text class="sb" x="{x + g["w"] / 2:.1f}" y="{base + 16 * (k + 1):.1f}" text-anchor="middle">{html.escape(s)}</text>')
        if st:
            sym = {'add': '+', 'del': '−', 'mod': '~'}[st]
            out.append(f'<rect class="mk" x="{x + g["w"] - 25:.1f}" y="{y - 8:.1f}" width="16" height="16" rx="4"/>'
                       f'<text class="ms" x="{x + g["w"] - 17:.1f}" y="{y + 4:.1f}" text-anchor="middle">{sym}</text>')
        out.append('</g>')
    out += names

    label = 'AS-IS' if side_key == 'asis' else 'TO-BE'
    title = html.escape(t['title'].format(side=label))
    desc = html.escape(t['desc'].format(z=len(side.get('zones', [])), n=len(side['nodes']), l=len(side['links'])))
    w, h = g['width'], g['height']
    wrap = 'erd-wrap erd-n' if narrow else 'erd-wrap erd-w'
    return w, (f'<div class="{wrap}"><svg class="topo" role="img" aria-labelledby="{uid}-title {uid}-desc" viewBox="0 0 {w:.0f} {h:.0f}" '
               f'width="{w:.0f}" height="{h:.0f}" style="min-width: {min(w, 300 if narrow else max(340, w * 0.75)):.0f}px">'
               f'<title id="{uid}-title">{title}</title><desc id="{uid}-desc">{desc}</desc>\n' + '\n'.join(out) + '\n</svg></div>')


def steps(side, t):
    """The numbered links as a list when every one of them has a label, then the labelled links that have no number."""
    name = {n['id']: n['name'] for n in side['nodes']}

    def row(ln, attr=''):
        mark = f'{t["est"]} ' if ln.get('est') else ''
        return (f'<li{attr}><b>{html.escape(name[ln["from"]])} {"↔" if ln.get("both") else "→"} {html.escape(name[ln["to"]])}</b> '
                f'{mark}{html.escape(ln["label"])}</li>')

    numbered = sorted([ln for ln in side['links'] if ln.get('n') is not None], key=lambda ln: ln['n'])
    out = ''
    if numbered and all(ln.get('label') for ln in numbered):
        out += '<ol class="topo-steps">' + ''.join(row(ln, f' value="{ln["n"]}"') for ln in numbered) + '</ol>'
    plain = [ln for ln in side['links'] if ln.get('n') is None and ln.get('label')]
    if plain:
        out += '<ul class="topo-steps">' + ''.join(row(ln) for ln in plain) + '</ul>'
    return out


def build(spec, lang, uid):
    sides = {k: spec[k] for k in ('asis', 'tobe') if spec.get(k)}
    for k, s in sides.items():
        s['zones'], s['nodes'], s['links'] = read_side(s, k)
    zorder, members, zone_of, pairs = union(spec)
    frames = {z['id'] for s in sides.values() for z in s['zones']}
    every = [n for s in sides.values() for n in s['nodes']]
    lines_n = 1 + max(len(subs(n)) for n in every)
    box_h = 24 + 16 * lines_n
    longest = max([units(n['name']) * 7.0 for n in every] + [units(s) * 6.1 for n in every for s in subs(n)])
    if longest > 196:
        die('a node name or sub line is too long for a box. Keep names within about 28 characters (14 Korean ones, fewer in capitals) '
            'and sub lines within 32.')
    box_w = int(max(132, longest + 28) // 4 * 4)

    def make(rows, order, off, narrow, full=True):
        lay, plans = {}, []
        for k, s in sides.items():
            has = {n['id'] for n in s['nodes']}
            mine = [z for z in rows if any(n in has for n in order[z])]
            if narrow:                                             # one column: the parts this side has, stacked
                seq = [n for z in mine for n in order[z] if n in has]
                cells, cols, nrows = {n: (i, 0) for i, n in enumerate(seq)}, 1, len(seq)
            else:                                                  # a part keeps its column; the place of one only the other side has stays free
                cells = {n: (r, off[z] + i) for r, z in enumerate(mine) for i, n in enumerate(order[z]) if n in has}
                cols, nrows = wide_cols, len(mine)
            lay[k] = {'cells': cells, 'cols': cols, 'rows': nrows, 'plan': plan(s['links'], Lattice(cells, zone_of, frames, cols, nrows, narrow))}
            plans.append(lay[k]['plan'])
        edges = (set(), set())                                     # columns where a frame of either side starts, and where one ends
        for v in lay.values():
            for z in {zone_of[n] for n in v['cells']} & frames:
                cs = [c for n, (r, c) in v['cells'].items() if zone_of[n] == z]
                edges[0].add(min(cs))
                edges[1].add(max(cs))
        for v in lay.values():
            v['g'] = geometry(plans, v['plan'], v['cells'], edges, zone_of, frames, v['cols'], v['rows'], box_w, box_h)
            untangle(v['plan'], v['g'], full)
        total = [sum(x) for x in zip(*(score(v['plan'], v['g']) for v in list(lay.values())))]
        swapped = sum(1 for a, b in itertools.combinations(rows, 2) if zorder.index(a) > zorder.index(b))
        lay['score'] = (total[0], total[1], swapped, total[2], total[3])     # equal crossings and bends: the zone order written wins
        return lay

    keep = bool(spec.get('keep_order'))
    wide_cols, cands = arrangements(zorder, members, pairs, keep)
    best, arr = None, None
    for rows, order, off in cands:
        lay = make(rows, order, off, False)
        if best is None or lay['score'] < best['score']:
            best, arr = lay, (rows, order, off)

    def moves(rows, order, off):
        """Layouts one step away: a zone shifted a column, two parts of a zone swapped, two rows swapped."""
        for z in rows:
            for o in (off[z] - 1, off[z] + 1):
                if 0 <= o <= wide_cols - len(order[z]):
                    yield rows, order, {**off, z: o}
            if not keep:
                for a, b in itertools.combinations(range(len(order[z])), 2):
                    swapped = list(order[z])
                    swapped[a], swapped[b] = swapped[b], swapped[a]
                    yield rows, {**order, z: swapped}, off
        if not keep:
            for a, b in itertools.combinations(range(len(rows)), 2):
                swapped = list(rows)
                swapped[a], swapped[b] = swapped[b], swapped[a]
                yield swapped, order, off

    for _ in range(6):                                             # the estimate picked the start; now the drawing itself is measured
        better = None
        for cand in moves(*arr):
            lay = make(*cand, False)
            if lay['score'] < (better or (best,))[0]['score']:
                better = (lay, cand)
        if not better:
            break
        best, arr = better
    best = make(arr[0], arr[1], arr[2], False, True)
    slim = make(arr[0], arr[1], arr[2], True, True)

    t = STR[lang]
    solo = len(sides) == 1
    parts, widest = [], 0
    for key, cls, label in (('asis', 'a', 'AS-IS'), ('tobe', 'b', 'TO-BE')):
        if key not in sides:
            continue
        crowded = []
        w, svg = draw(key, spec, best[key], lang, f'{uid}-{key}', False, crowded)
        widest = max(widest, w)
        _, thin = draw(key, spec, slim[key], lang, f'{uid}-n-{key}', True, crowded)
        parts.append(f'<div class="side {cls}"><i class="lt {cls}">{label}</i>{svg}{thin}{steps(sides[key], t)}</div>')
        if crowded:
            sys.stderr.write(f'topology.py: {key}: no free place for the number of link {", ".join(map(str, sorted(set(crowded))))}; '
                             f'it may cover another mark. Drop a link between the same two parts, or split the diagram.\n')
        crossings = score(best[key]['plan'], best[key]['g'])[0]
        if crossings:
            sys.stderr.write(f'topology.py: {key}: {crossings} crossing(s) left in the grid drawing. Drop a link that is not a step, '
                             f'or split the diagram, if it is hard to follow.\n')
    kind = ' solo' if solo else (' wide' if widest > 540 else '')
    html_out = [f'<div class="split erd-pair topo-pair{kind}">'] + parts + ['</div>']
    for key, label in (('asis', 'AS-IS'), ('tobe', 'TO-BE')):
        if key not in sides:
            note = html.escape(spec.get(key + '_note') or '')
            if not note:
                die(f'{key} is empty: say why in "{key}_note" (what did the work before, or what does it after)')
            html_out.insert(0, f'<p class="missing">{label} {t["none"]}: {note}</p>')
    links = [ln for s in sides.values() for ln in s['links']]
    key_line = [t['key_mark']] + ([] if solo else [t['key_line']]) + ([t['key_n']] if any(ln.get('n') is not None for ln in links) else []) + (
        [t['key_thin']] if any(ln.get('n') is None for ln in links) else [])
    html_out.append(f'<p class="erd-key">{" ".join(key_line)}</p>')
    return '\n'.join(html_out)


def main(argv):
    args, lang, uid, i = [], 'ko', 'topo', 1
    while i < len(argv):
        if argv[i] in ('--lang', '--id') and i + 1 < len(argv):
            lang, uid = (argv[i + 1], uid) if argv[i] == '--lang' else (lang, argv[i + 1])
            i += 2
        else:
            args.append(argv[i])
            i += 1
    if len(args) != 1 or lang not in STR:
        die('usage: topology.py spec.json [--lang ko|en] [--id topo]')
    with open(args[0], encoding='utf-8') as f:
        spec = json.load(f)
    if not spec.get('asis') and not spec.get('tobe'):
        die('both sides are empty')
    print(build(spec, lang, uid))


if __name__ == '__main__':
    if {'-h', '--help'} & set(sys.argv[1:]):
        print(__doc__.strip())
        raise SystemExit(0)
    main(sys.argv)
