#!/usr/bin/env python3
"""Run one mechanical pass over a finished document's structure. Checks the rules the template states in prose (badge, warnings, scenario rails, stages, impact path, sections) and reports each break.

    python3 -I structure_lint.py <doc.html>

What it finds:
- placeholder: a {{ or }} is left in the text or an attribute. Fill it or delete the element. Not counted: line diffs (.dv) and <pre>, which hold real code; inline <code> still counts
- comment: an HTML comment is left. build.py removes the template's comments, so this document was not built by it or was edited afterwards. Build it again from doc.json
- badge: not exactly one .brk, or it does not carry exactly one of yes, ord, upd, no. Keep one badge with one class
- phase: a .downtime that is not a span right after the badge, is not worded 중단 필요 / Needs downtime, or sits on a badge other than ord or yes.
  Also: the Data or API spec layer is on and the decision card does not have exactly one span.phase right after the badge, its class is not
  one of expand, migrate, contract, swap, or its text is not that class's label (확장 단계, 옮기기 단계, 축소 단계, 한 번에 교체 / Expand step,
  Migrate step, Contract step, Swap in one release). Also: a .phase while both layers are off, and an expand step whose badge is yes or ord,
  or whose rollback is 되돌리기 불가 / No rollback, with no sentence starting 확장 단계지만 / Expand step, yet that says why.
  Rules: references/compatibility.md, "Change phase"
- badge-compat: the badge is not the worst value in the compatibility table's 2nd column (yes > ord > upd > no), the table is missing while the badge is not no, or a row has no known .yn value. Change the badge or the row.
  Also: a 확인하지 못함 / Not verified row under the badge no. Make the row 아니오 with evidence that nothing it could use changed, or the
  badge yes (a contract change with a consumer you could not look at). With such a row, yes is allowed above the worst checked row
- yn-class: a breaking value (예, 순서를 어기면, … 전까지) lacks class "yn yes", or another value lacks "yn no". Fix the class
- warn: the decision card has no breakage .warn while the badge is not no (or has one while it is no), a 리포 밖 호출처 / Outside the repo
  .warn with no 확인하지 못함 / Not verified row in the compatibility table, or the rollback block (.warn.back) is missing, doubled, mislabelled, or its "ok" class does not match 되돌리기 가능 / Rollback possible
- ship-or-table: the summary has both or neither of the one-line p.ship and the rollout order table. Keep exactly one
- uc-rows: the 「사용자에게 달라지는 것」 table has more than six rows. Keep the six that matter most
- asks: the question cards are not ask-decide, ask-read, ask-check in that order, or a card shows more than three <li> outside <details>. Fold the rest
- scope: p.scope is missing, not right after section.sum, a data-k number is missing or not a number, or a count differs from the one counted in the document (one per tr, li, p, or div carrying the mark; section leads and legends are not counted). Copy the counted number
- rail: a scenario does not have six a.step (data-step 1..6, href #s<N>-p<k>), six .panel (s<N>-p1..p6), or the s<N>-p7 head. Restore the skeleton
- tally: .tally is not "n/6 바뀜" (n = changed steps) or 신설 / New. Recount
- pills: a changed step lacks .pill.b (or .pill.a outside 신설), an unchanged step lacks .pill.m, or a 신설 step keeps .pill.a. Fix the chips
- default: data-default names a step that did not change. Point it at the most important changed step
- pick: the selection card of a scenario is missing or doubled, its mini rail is not six <i> with one i.d per changed step, or its tally differs from the scenario's. Make them agree
- panel-state: a panel head's .st has class d on an unchanged step, or lacks it on a changed step
- chip-long: a chip is longer than 14 characters (18 for en). Shorten it to about ten
- same-evidence: a .side.same does not start with 같음. / 해당 없음. (Same. / Not applicable.) or has no evidence after it. Add the line of evidence
- scn-id: running text names a scenario as s1, s2 … Write 시나리오 N / Scenario N
- marks: the callout list of a stage does not have exactly one <li> per number on the frames, or the numbers are not 1..k. Add, remove, or renumber
- solo: a .stage.solo does not have one frame and a p.missing, or a two-sided stage does not have two frames
- img: a capture has no alt, width, or height
- pair-size: the two captures of a stage differ in width or height. Crop them to the same size
- no-marks: a two-sided stage has no .mark box. Mark what changed (a .stage.same, two identical captures shown as evidence, has none)
- chain-len: an impact path branch has more than seven nodes, or there are more than three branches. Merge or split
- chain-focal: the whole path has not one or two .focal nodes
- chain-label: with two or more branches, a branch is not preceded by its p.src 「갈래 n: …」 / "Branch n: …" label
- chain-ev: a node with a change marker has no .ev evidence row and no 추정: / Assumed: in its claim
- layer-pill: a layer pill has neither on nor off, a pill named like a section is off, or an off layer is not listed under 변경 없는 레이어 / Unchanged layers.
  Also: a section whose lead starts with 변경 없음 / No change (it belongs under 변경 없는 레이어, pill off), and a 화면 / Screen pill that disagrees with the
  scenarios (off while a scenario's 화면 cell changed, or on with no changed 화면 cell and no section)
- lead: an h2 is not directly followed by p.lead (변경 없는 레이어 and 의도 밖 변경 excepted)
- unfolded: an open table.ft in a layer section has more than four rows. Fold it in <details> (the compatibility table with a breaking badge and the base tables excepted)
- hand-svg: a figure that scripts/erd.py or scripts/topology.py did not print: an <svg> whose class is neither erd nor topo or that is
  not inside the div.erd-wrap those scripts print, or an SVG file shown through img, object, embed, iframe, or source. Give the parts and links to topology.py, or write the
  figure as a table; never place boxes and lines by hand. It reads the shape, so a hand-made SVG dressed as script output passes
- dup-id: the same id is used twice
- dead-link: href="#x" points at no id
- lang: <html lang> is neither ko nor en

Output: one line per finding, `kind | where | detail` (where is an id, a section title, or summary). The last line is a JSON of counts per kind, zero included. Exit code 0 unless the file cannot be read.
Dependencies: standard library only.
"""
import json
import re
import sys
from html.parser import HTMLParser

# Every language-specific string. Regexes are matched against whitespace-normalised text
LANG = {
    'ko': {
        'consumer': '호출처',
        'yn': [('yes', r'^예$'), ('ord', r'^순서를 어기면$'), ('upd', r'^((새로고침|재시작|업데이트|만료) 전까지|배포가 끝날 때까지)$'), ('no', r'^아니오$')],
        'yn_skip': r'^(해당 없음|확인하지 못함)$',
        'existing': '기존 데이터',
        'outside': '리포 밖 호출처',
        'yn_unv': r'^확인하지 못함$',
        'back': ['되돌리기 가능', '되돌리기 불가', '되돌리기 확인하지 못함'],
        'back_ok': '되돌리기 가능',
        'order_head': ('순서', '먼저 끝낼 것'),
        'tally': r'^(\d+)/6 바뀜(\s*\(.*\))?$',
        'new': '신설',
        'same': ('같음.', '해당 없음.'),
        'est': r'추정:',
        'unv': r'확인하지 못함',
        'na': r'실물 없음',
        'not_rerun': r'^다시 돌리지 않음$',
        'branch': r'^갈래 \d+',
        'unchanged': '변경 없는 레이어',
        'nochange': r'^(현재 데이터로는 )?변경 없음',
        'screen': '화면',
        'unintended': '의도 밖 변경',
        'chip_max': 14,
        'phase': {'expand': '확장 단계', 'migrate': '옮기기 단계', 'contract': '축소 단계', 'swap': '한 번에 교체'},
        'phase_layers': ('데이터', 'API 스펙'),
        'phase_why': r'확장 단계지만',
        'downtime': '중단 필요',
        'back_no': '되돌리기 불가',
    },
    'en': {
        'consumer': 'Consumer',
        'yn': [('yes', r'^yes$'), ('ord', r'^(breaks )?(if|when) (the )?(rollout |deploy )?order is (wrong|violated|broken|not kept)$'),
               ('upd', r'^until (re)?(loaded|reloaded|restarted|updated|expired)$|^until the deploy ends$'), ('no', r'^no$')],
        'yn_skip': r'^(not applicable|not verified)$',
        'existing': 'Existing data',
        'outside': 'Outside the repo',
        'yn_unv': r'^not verified$',
        'back': ['Rollback possible', 'No rollback', 'Rollback not verified'],
        'back_ok': 'Rollback possible',
        'order_head': ('Order', 'Finish first'),
        'tally': r'^(\d+)/6 changed(\s*\(.*\))?$',
        'new': 'New',
        'same': ('Same.', 'Not applicable.'),
        # The English mark for 추정: is "Assumed:"; "Estimate:" and "Estimated:" also count
        'est': r'\b(Assumed|Estimated?):',
        'unv': r'Not verified|Rollback not verified',
        'na': r'Not available|No real artifact',
        'not_rerun': r'(?i)^not re-?run$',
        'branch': r'^Branch \d+',
        'unchanged': 'Unchanged layers',
        'nochange': r'(?i)^no change(?!d)',
        'screen': 'Screen',
        'unintended': 'Unintended changes',
        'chip_max': 18,
        'phase': {'expand': 'Expand step', 'migrate': 'Migrate step', 'contract': 'Contract step', 'swap': 'Swap in one release'},
        'phase_layers': ('Data', 'API contract'),
        'phase_why': r'Expand step, yet',
        'downtime': 'Needs downtime',
        'back_no': 'No rollback',
    },
}

KINDS = ['placeholder', 'comment', 'badge', 'phase', 'badge-compat', 'yn-class', 'warn', 'ship-or-table', 'uc-rows', 'asks', 'scope',
         'rail', 'tally', 'pills', 'default', 'pick', 'panel-state', 'chip-long', 'same-evidence', 'scn-id',
         'marks', 'solo', 'img', 'pair-size', 'no-marks', 'chain-len', 'chain-focal', 'chain-label', 'chain-ev',
         'layer-pill', 'lead', 'unfolded', 'hand-svg', 'dup-id', 'dead-link', 'lang']
RANK = {'yes': 3, 'ord': 2, 'upd': 1, 'no': 0}
VOID_TAGS = {'br', 'img', 'input', 'meta', 'link', 'hr', 'col', 'source', 'wbr', 'area', 'base', 'embed', 'track', 'param'}
RAW_TAGS = {'script', 'style'}
BLOCK_TAGS = {'tr', 'li', 'p', 'div'}
CODE_TAGS = {'code', 'kbd', 'pre', 'samp'}
P_CLOSERS = {'p', 'div', 'ul', 'ol', 'dl', 'table', 'section', 'article', 'aside', 'nav', 'header', 'footer', 'main',
             'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'details', 'summary', 'figure', 'pre', 'blockquote', 'form', 'hr', 'menu'}


class Node:
    __slots__ = ('tag', 'attrs', 'children', 'parent', 'line', 'h2')

    def __init__(self, tag, attrs, parent, line, h2):
        self.tag, self.attrs, self.children, self.parent, self.line, self.h2 = tag, attrs, [], parent, line, h2

    @property
    def cls(self):
        return set(self.attrs.get('class', '').split())


class Dom(HTMLParser):
    """A small DOM: elements with attrs and children (text is kept as str). Script and style contents are dropped."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.root = Node('#root', {}, None, 0, None)
        self.stack = [self.root]
        self.comments = []
        self.placeholders = []
        self.h2 = None

    def _open(self, tag, attrs, push):
        parent = self.stack[-1]
        node = Node(tag, {k: (v or '') for k, v in attrs}, parent, self.getpos()[0], None)
        if tag == 'h2' and parent.tag == 'main':
            self.h2 = node
        node.h2 = self.h2
        parent.children.append(node)
        for k, v in node.attrs.items():
            if '{{' in v or '}}' in v:
                self.placeholders.append((node, f'attribute {k}="{v[:40]}"'))
        if push:
            self.stack.append(node)

    def _close_open(self, tag, bounds):
        # Pop an open <tag> (and what is open inside it) unless a boundary element is reached first
        for i in range(len(self.stack) - 1, 0, -1):
            t = self.stack[i].tag
            if t == tag:
                del self.stack[i:]
                return
            if t in bounds:
                return

    def handle_starttag(self, tag, attrs):
        # Valid HTML may leave li, tr, td, th, p unclosed; close them the way a browser does
        if tag == 'li':
            self._close_open('li', {'ul', 'ol', 'menu'})
        elif tag in ('td', 'th'):
            self._close_open('td', {'tr', 'table'})
            self._close_open('th', {'tr', 'table'})
        elif tag == 'tr':
            self._close_open('tr', {'table', 'thead', 'tbody', 'tfoot'})
        if tag in P_CLOSERS:
            self._close_open('p', P_CLOSERS | {'td', 'th', 'tr', 'table', 'li', 'button', 'svg', 'body', 'html'})
        self._open(tag, attrs, tag not in VOID_TAGS)

    def handle_startendtag(self, tag, attrs):
        self._open(tag, attrs, False)

    def handle_endtag(self, tag):
        if any(n.tag == tag for n in self.stack[1:]):
            while self.stack[-1].tag != tag:
                self.stack.pop()
            self.stack.pop()

    def handle_data(self, data):
        cur = self.stack[-1]
        if cur.tag in RAW_TAGS:
            return
        cur.children.append(data)
        if '{{' in data or '}}' in data:
            m = re.search(r'\{\{|\}\}', data)
            self.placeholders.append((cur, data[max(0, m.start() - 20):m.end() + 30].strip()))

    def handle_comment(self, data):
        self.comments.append((self.getpos()[0], data))


def elems(n):
    return [c for c in n.children if isinstance(c, Node)]


def walk(n):
    for c in elems(n):
        yield c
        yield from walk(c)


def q(n, tag=None, *classes):
    want = set(classes)
    return [d for d in walk(n) if (tag is None or d.tag == tag) and want <= d.cls]


def q1(n, tag=None, *classes):
    r = q(n, tag, *classes)
    return r[0] if r else None


def text(n, skip=RAW_TAGS):
    out = []

    def rec(x):
        for c in x.children:
            if isinstance(c, str):
                out.append(c)
            elif c.tag not in skip:
                rec(c)
    rec(n)
    return re.sub(r'\s+', ' ', ''.join(out)).strip()


def ancestors(n):
    p = n.parent
    while p is not None:
        yield p
        p = p.parent


def sibling(n, step):
    sibs = elems(n.parent)
    i = sibs.index(n) + step
    return sibs[i] if 0 <= i < len(sibs) else None


def where(n):
    for a in [n, *ancestors(n)]:
        if a.attrs.get('id'):
            return a.attrs['id']
        if a.tag == 'section' and 'sum' in a.cls:
            return 'summary'
    return text(n.h2) if n.h2 is not None else 'header'


def body_rows(table):
    return [tr for tr in q(table, 'tr') if not any(a.tag == 'thead' for a in ancestors(tr)) and 'grp' not in tr.cls
            and not any(c.tag == 'th' and c.attrs.get('colspan') for c in elems(tr))
            and not all(c.tag == 'th' for c in elems(tr))]


def header_cells(table):
    thead = q1(table, 'thead')
    if thead:
        return [text(th) for th in q(thead, 'th')]
    first = q1(table, 'tr')
    return [text(c) for c in elems(first) if c.tag == 'th'] if first else []


def count_blocks(main, L, excluded):
    """For est, unv, na: the number of tr, li, p, div blocks whose own text (text not inside a nested block) matches."""
    own = {}

    def rec(x, block, skipped):
        for c in x.children:
            if isinstance(c, str):
                if block is not None and not skipped:
                    own.setdefault(id(block), [block, []])[1].append(c)
            elif c.tag in CODE_TAGS or c.tag == 'svg' or 'dv' in c.cls:
                continue
            elif c.tag not in RAW_TAGS:
                # A section lead counts the rows under it (「확인하지 못함 1곳」); it is not an item itself
                rec(c, c if c.tag in BLOCK_TAGS else block, skipped or c in excluded or 'legend' in c.cls or 'lead' in c.cls)
    rec(main, None, False)
    counts = {'est': 0, 'unv': 0, 'na': 0}
    for _, parts in own.values():
        t = re.sub(r'\s+', ' ', ''.join(parts))
        for k in counts:
            if re.search(L[k], t):
                counts[k] += 1
    return counts


def lint(src):
    dom = Dom()
    dom.feed(src)
    dom.close()
    root = dom.root
    found = []

    def hit(kind, node_or_where, detail, w=None):
        w = w or (node_or_where if isinstance(node_or_where, str) else where(node_or_where))
        line = '' if isinstance(node_or_where, str) else f' (line {node_or_where.line})'
        found.append((kind, f'{kind} | {w} | {detail}{line}'))

    html_el = q1(root, 'html')
    lang = (html_el.attrs.get('lang', '') if html_el else '')[:2]
    if lang not in LANG:
        hit('lang', 'html', f'lang="{lang}" is neither ko nor en; checking as ko')
        lang = 'ko'
    L = LANG[lang]
    main = q1(root, 'main') or root
    body = q1(root, 'body') or root

    # placeholder, comment
    for node, snippet in dom.placeholders:
        # line diffs and <pre> hold real code and payloads, where {{ is legitimate (JSX, templates)
        if not any(a.tag == 'pre' or 'dv' in a.cls for a in [node, *ancestors(node)]):
            hit('placeholder', node, snippet)
    for line, data in dom.comments:
        hit('comment', f'line {line}', re.sub(r'\s+', ' ', data).strip()[:60])

    # badge
    brks = q(root, None, 'brk')
    badge = None
    if len(brks) != 1:
        hit('badge', 'summary', f'{len(brks)} .brk found, need exactly one')
    if brks:
        kinds = brks[0].cls & set(RANK)
        if len(kinds) != 1:
            hit('badge', brks[0], f'.brk classes {sorted(brks[0].cls)} need exactly one of yes, ord, upd, no')
        else:
            badge = kinds.pop()
    unchecked = 0

    # phase: the expand / migrate / contract step, named when Data or API spec changed
    phases = q(main, None, 'phase')
    pills = [li for li in q(main, 'li') if li.parent is not None and 'layers' in li.parent.cls]
    if pills and not any(text(li) in L['phase_layers'] for li in pills):
        hit('phase', 'header', f'no layer pill is named {" or ".join(L["phase_layers"])}; keep the template\'s pill names')
    shape_on = [li for li in pills if text(li) in L['phase_layers'] and 'on' in li.cls]
    if shape_on and len(phases) != 1:
        hit('phase', 'summary', f'{text(shape_on[0])} changed, so the decision card needs exactly one span.phase; found {len(phases)}')
    if not shape_on and phases:
        hit('phase', phases[0], 'neither the Data nor the API spec layer changed; delete the .phase')
    for ph in phases:
        kinds = ph.cls & set(L['phase'])
        if len(kinds) != 1:
            hit('phase', ph, f'.phase classes {sorted(ph.cls)} need exactly one of {", ".join(L["phase"])}')
        elif text(ph) != L['phase'][next(iter(kinds))]:
            hit('phase', ph, f'.phase.{next(iter(kinds))} reads 「{text(ph)}」, write 「{L["phase"][next(iter(kinds))]}」')
        nxt = sibling(brks[0], 1) if brks else None
        if nxt is not None and 'downtime' in nxt.cls:
            nxt = sibling(nxt, 1)
        if brks and nxt is not ph:
            hit('phase', ph, '.phase must be a span right after the badge')
        elif ph.tag != 'span':
            hit('phase', ph, '.phase must be a span right after the badge')

    # downtime tag: right after the badge, fixed wording, only with ord or yes
    for dt in q(main, None, 'downtime'):
        if dt.tag != 'span' or not brks or sibling(brks[0], 1) is not dt:
            hit('phase', dt, '.downtime must be a span right after the badge')
        if text(dt) != L['downtime']:
            hit('phase', dt, f'.downtime reads 「{text(dt)}」, write 「{L["downtime"]}」')
        if badge not in ('ord', 'yes'):
            hit('phase', dt, f'.downtime goes with a badge of ord or yes, not {badge}')

    # badge-compat, yn-class
    compats = [t for t in q(main, 'table') if L['consumer'] in header_cells(t)]
    if compats:
        worst = None
        for tr in [r for t in compats for r in body_rows(t)]:
            cells = [c for c in elems(tr) if c.tag in ('td', 'th')]
            yns = q(cells[1], None, 'yn') if len(cells) > 1 else []
            if not yns:
                hit('badge-compat', tr, f'row 「{text(cells[0])[:30] if cells else ""}」 has no .yn value in its 2nd column')
            for yn in yns:
                v = text(yn)
                if re.search(L['yn_unv'], v, re.I):
                    unchecked += 1
                kind = next((k for k, rx in L['yn'] if re.search(rx, v, re.I)), None)
                if kind is None and not re.search(L['yn_skip'], v, re.I):
                    hit('badge-compat', yn, f'unknown value 「{v}」')
                    continue
                want = 'yes' if kind in ('yes', 'ord', 'upd') else 'no'
                if not {'yn', want} <= yn.cls or ({'yes', 'no'} - {want}) & yn.cls:
                    hit('yn-class', yn, f'「{v}」 needs class "yn {want}", has "{yn.attrs.get("class", "")}"')
                if kind and (worst is None or RANK[kind] > RANK[worst]):
                    worst = kind
        unv = L['yn_unv'].strip('^$')
        if badge == 'no' and unchecked:
            hit('badge-compat', 'summary', f'{unchecked} row(s) say {unv} under the badge no: make each 아니오 / no with evidence that nothing '
                'it could use changed, or the badge yes (references/compatibility.md, "Consumers you could not look at")')
        elif badge is not None and (worst or 'no') != badge and not (unchecked and badge == 'yes'):
            hit('badge-compat', 'summary', f'badge is {badge}, the worst compatibility value is {worst or "no"}')
    elif badge not in (None, 'no'):
        hit('badge-compat', 'summary', f'badge is {badge} but there is no compatibility table (header {L["consumer"]})')

    # warn, ship-or-table, uc-rows
    sums = [s for s in q(main, 'section') if 'sum' in s.cls]
    summ = sums[0] if sums else None
    if summ is None:
        hit('warn', 'summary', 'no section.sum')
    else:
        cards = [c for c in elems(summ) if 'card' in c.cls]
        first = cards[0] if cards else summ
        breaks = [w for w in q(first, None, 'warn') if 'back' not in w.cls
                  and text(q1(w, 'b') or w) != L['existing']]
        outs = [w for w in breaks if text(q1(w, 'b') or w) == L['outside']]
        if outs and not unchecked:
            hit('warn', outs[0], f'a {L["outside"]} .warn needs a compatibility row that says {L["yn_unv"].strip("^$")}')
        if badge not in (None, 'no') and len(breaks) != 1:
            hit('warn', 'summary', f'badge {badge} needs one breakage .warn in the decision card, found {len(breaks)}')
        if badge == 'no' and breaks:
            hit('warn', breaks[0], 'badge no must not have a breakage .warn')
        backs = q(summ, None, 'warn', 'back')
        if len(backs) != 1:
            hit('warn', 'summary', f'{len(backs)} .warn.back found, need exactly one')
        for b in backs:
            label = text(q1(b, 'b') or b)
            if label not in L['back']:
                hit('warn', b, f'rollback label 「{label}」 is not one of {" / ".join(L["back"])}')
            elif ('ok' in b.cls) != (label == L['back_ok']):
                hit('warn', b, f'class "ok" must be on .warn.back exactly when the label is {L["back_ok"]}')
        expand = any('expand' in ph.cls for ph in phases)
        odd = [w for w, bad in ((f'badge {badge}', badge in ('yes', 'ord')),
                                (L['back_no'], any(text(q1(b, 'b') or b) == L['back_no'] for b in backs))) if bad]
        if expand and odd and not re.search(L['phase_why'], text(main)):
            hit('phase', phases[0], f'an expand step with {" and ".join(odd)}: say why in a sentence starting 「{L["phase_why"]}」, '
                'or recheck the phase and the rows (references/compatibility.md, "Change phase")')
        ships = q(summ, 'p', 'ship')
        orders = [t for t in q(summ, 'table') if all(h in header_cells(t) for h in L['order_head'])]
        if len(ships) + len(orders) != 1:
            hit('ship-or-table', 'summary', f'{len(ships)} p.ship and {len(orders)} rollout order table; keep exactly one of the two')
    for t in q(main, 'table', 'ft', 'uc'):
        n = len(body_rows(t))
        if n > 6:
            hit('uc-rows', t, f'{n} rows, at most 6')

    # asks
    asks = next((s for s in q(main, 'section') if 'asks' in s.cls), None)
    if asks is None:
        hit('asks', 'header', 'no section.asks')
    else:
        acards = [c for c in elems(asks) if 'card' in c.cls]
        ids = [c.attrs.get('id', '') for c in acards]
        if ids != ['ask-decide', 'ask-read', 'ask-check']:
            hit('asks', asks, f'cards are {ids}, need ask-decide, ask-read, ask-check')
        for c in acards:
            shown = [li for li in q(c, 'li') if not any(a.tag == 'details' for a in ancestors(li))]
            if len(shown) > 3:
                hit('asks', c, f'{len(shown)} <li> outside <details>, at most 3')

    # scope
    scope = q1(main, 'p', 'scope')
    excluded = {scope} if scope is not None else set()
    counted = count_blocks(body, L, excluded)
    tally_txt = ', '.join(f'{k} {v}' for k, v in counted.items())
    if scope is None:
        hit('scope', 'summary', f'no p.scope after section.sum (counted: {tally_txt})')
    else:
        if summ is None or sibling(summ, 1) is not scope:
            hit('scope', scope, w='summary', detail='p.scope must come directly after section.sum')
        spans = {s.attrs['data-k']: text(s) for s in q(scope, 'span') if 'data-k' in s.attrs}
        rerun = spans.get('rerun')
        not_rerun = rerun is not None and re.search(L['not_rerun'], rerun)
        for k in ('rerun', 'fixed', 'est', 'unv', 'na'):
            v = spans.get(k)
            if k == 'rerun' and not_rerun:
                continue
            if k == 'fixed' and not_rerun and v is None:
                continue
            if v is None:
                hit('scope', scope, w='summary', detail=f'span data-k="{k}" is missing')
            elif not re.fullmatch(r'\d+', v):
                hit('scope', scope, w='summary', detail=f'data-k="{k}" holds 「{v}」, not a non-negative integer')
            elif k in counted and int(v) != counted[k]:
                hit('scope', scope, w='summary', detail=f'{k} says {v}, the document has {counted[k]}')

    # scenarios
    all_ids = {}
    for n in walk(root):
        i = n.attrs.get('id')
        if i:
            all_ids.setdefault(i, []).append(n)
    picks = q(main, 'a', 'pick')
    scns = [s for s in q(main, 'section') if 'scn' in s.cls]
    tally_re = re.compile(L['tally'])

    def strip_paren(t):
        return re.sub(r'\s*\(.*\)$', '', t)

    for s in scns:
        sid = s.attrs.get('id', '')
        if not re.fullmatch(r's\d+', sid):
            hit('rail', s, f'scenario id 「{sid}」 is not s<number>')
        steps = [a for a in q(s, 'a', 'step')]
        if [a.attrs.get('data-step') for a in steps] != [str(k) for k in range(1, 7)]:
            hit('rail', sid, f'steps have data-step {[a.attrs.get("data-step") for a in steps]}, need 1..6 in order')
        for k, a in enumerate(steps, 1):
            if a.attrs.get('href') != f'#{sid}-p{k}':
                hit('rail', a, f'step {k} href is {a.attrs.get("href")!r}, need #{sid}-p{k}')
        panels = q(s, None, 'panel')
        if [p.attrs.get('id') for p in panels] != [f'{sid}-p{k}' for k in range(1, 7)]:
            hit('rail', sid, f'panels are {[p.attrs.get("id") for p in panels]}, need {sid}-p1..p6 in order')
        for p in panels:
            m = re.fullmatch(rf'{re.escape(sid)}-p(\d)', p.attrs.get('id', ''))
            if m and p.attrs.get('data-step') != m.group(1):
                hit('rail', p, f'panel data-step is {p.attrs.get("data-step")!r}, need {m.group(1)}')
        if f'{sid}-p7' not in all_ids:
            hit('rail', sid, f'no element with id {sid}-p7 (the head block)')

        diff = {a.attrs.get('data-step') for a in steps if 'diff' in a.cls}
        tal = q1(s, None, 'tally')
        tal_txt = text(tal) if tal is not None else ''
        is_new = tal_txt == L['new']
        m = tally_re.match(tal_txt)
        if not is_new and not m:
            hit('tally', tal or s, f'「{tal_txt}」 is neither n/6 ({L["tally"]}) nor {L["new"]}')
        elif m and int(m.group(1)) != len(diff):
            hit('tally', tal, f'says {m.group(1)}/6, {len(diff)} steps are .diff')

        for a in steps:
            pills = q(a, None, 'pill')
            has_p = lambda c: any(c in p.cls for p in pills)
            k = a.attrs.get('data-step')
            if 'diff' in a.cls:
                if not has_p('b'):
                    hit('pills', f'{sid} step {k}', 'changed step has no .pill.b')
                if not is_new and not has_p('a'):
                    hit('pills', f'{sid} step {k}', 'changed step has no .pill.a')
                if is_new and has_p('a'):
                    hit('pills', f'{sid} step {k}', f'{L["new"]} scenario keeps a .pill.a; delete it')
            elif not has_p('m'):
                hit('pills', f'{sid} step {k}', 'unchanged step has no .pill.m')
            for em in q(a, 'em'):
                if any('pill' in x.cls for x in ancestors(em)) and len(text(em)) > L['chip_max']:
                    hit('chip-long', f'{sid} step {k}', f'「{text(em)}」 is {len(text(em))} chars, at most {L["chip_max"]}')

        if diff and s.attrs.get('data-default') not in diff:
            hit('default', sid, f'data-default={s.attrs.get("data-default")!r} is not a changed step (changed: {sorted(diff)})')

        mine = [p for p in picks if p.attrs.get('href') == f'#{sid}']
        if len(mine) != 1:
            hit('pick', sid, f'{len(mine)} a.pick with href #{sid}, need exactly one')
        for p in mine:
            mini = q1(p, None, 'mini')
            cells = [i for i in elems(mini) if i.tag == 'i'] if mini else []
            if len(cells) != 6:
                hit('pick', p, f'mini rail has {len(cells)} <i>, need 6')
            nd = sum('d' in i.cls for i in cells)
            if nd != len(diff):
                hit('pick', p, f'mini rail has {nd} i.d, the scenario has {len(diff)} changed steps')
            ptxt = [text(x) for x in q(p, 'span') if tally_re.match(text(x)) or text(x) == L['new']]
            if not ptxt or strip_paren(ptxt[0]) != strip_paren(tal_txt):
                hit('pick', p, f'card tally {ptxt[0] if ptxt else "(none)"!r} differs from the scenario\'s {tal_txt!r}')

        for p in panels:
            st = q1(q1(p, None, 'p-head') or p, None, 'st')
            k = p.attrs.get('data-step')
            if st is None:
                hit('panel-state', p, 'panel head has no .st')
            elif ('d' in st.cls) != (k in diff):
                hit('panel-state', p, f'.st {"has" if "d" in st.cls else "lacks"} class d but step {k} is {"changed" if k in diff else "unchanged"}')

        for side in q(s, None, 'side', 'same'):
            t = text(side)
            lab = next((x for x in L['same'] if t.startswith(x)), None)
            if lab is None:
                hit('same-evidence', side, f'starts 「{t[:20]}」, need {" or ".join(L["same"])}')
            elif not t[len(lab):].strip():
                hit('same-evidence', side, f'「{lab}」 has no evidence after it')

    for p in picks:
        h = p.attrs.get('href', '')
        if not any(h == f'#{s.attrs.get("id")}' for s in scns):
            hit('pick', p, f'a.pick {h!r} has no scenario')

    # scn-id: running text outside code, the line diffs and SVG
    scn_ids = {s.attrs.get('id') for s in scns}

    def scan(x):
        for c in x.children:
            if isinstance(c, str):
                # \b would treat Hangul as a word character and miss 「s1에서」
                for m in re.finditer(r'(?<![A-Za-z0-9_])s\d+(?![A-Za-z0-9_])', c):
                    if m.group() not in scn_ids:
                        continue
                    hit('scn-id', x, f'「{c[max(0, m.start() - 15):m.end() + 15].strip()}」 names a scenario by id')
            elif c.tag not in RAW_TAGS | CODE_TAGS | {'svg'} and 'dv-body' not in c.cls:
                scan(c)
    scan(main)

    # stages
    for st in q(main, None, 'stage'):
        solo = 'solo' in st.cls
        frames = q(st, 'figure', 'frame')
        if solo and (len(frames) != 1 or not q(st, 'p', 'missing')):
            hit('solo', st, f'.stage.solo has {len(frames)} frames and {len(q(st, "p", "missing"))} p.missing, need 1 and 1')
        if not solo and len(frames) != 2:
            hit('solo', st, f'two-sided stage has {len(frames)} frames, need 2')
        for f in frames:
            fn = [text(n) for mk in q(f, None, 'mark') for n in [q1(mk, None, 'n')] if n is not None]
            for n in sorted({x for x in fn if fn.count(x) > 1}):
                hit('marks', f, f'box {n} appears {fn.count(n)} times on one frame')
        nums = []
        for mk in q(st, None, 'mark'):
            n = q1(mk, None, 'n')
            if n is not None and re.fullmatch(r'\d+', text(n)):
                nums.append(int(text(n)))
            else:
                hit('marks', mk, 'a .mark without a numbered .n')
        if not solo and 'same' not in st.cls and not q(st, None, 'mark'):
            hit('no-marks', st, 'two-sided stage has no .mark')
        calls = []
        for ol in q(st, 'ol', 'callouts'):
            for li in elems(ol):
                if li.tag != 'li':
                    continue
                n = q1(li, None, 'n')
                if n is None or not re.fullmatch(r'\d+', text(n)):
                    hit('marks', li, 'callout <li> without a numbered .n')
                else:
                    calls.append(int(text(n)))
        for n in sorted({c for c in calls if calls.count(c) > 1}):
            hit('marks', st, f'callout {n} appears {calls.count(n)} times, need once')
        if calls and sorted(set(calls)) != list(range(1, len(set(calls)) + 1)):
            hit('marks', st, f'callout numbers {sorted(set(calls))} are not 1..{len(set(calls))}')
        for n in sorted(set(calls) - set(nums)):
            hit('marks', st, f'callout {n} has no box on any frame')
        for n in sorted(set(nums) - set(calls)):
            hit('marks', st, f'box {n} on a frame has no callout')
        sizes = []
        for f in frames:
            imgs = [i for i in q(f, 'img') if any('shot' in a.cls for a in ancestors(i))]
            for i in imgs:
                miss = [a for a in ('alt', 'width', 'height') if a not in i.attrs or (a != 'alt' and not i.attrs[a])]
                if miss:
                    hit('img', i, f'capture has no {", ".join(miss)}')
            if imgs:
                sizes.append((imgs[0].attrs.get('width'), imgs[0].attrs.get('height')))
        if not solo and len(sizes) == 2 and sizes[0] != sizes[1]:
            hit('pair-size', st, f'captures are {sizes[0][0]}×{sizes[0][1]} and {sizes[1][0]}×{sizes[1][1]}')

    # impact chain
    chains = q(main, 'ol', 'chain')
    if len(chains) > 3:
        hit('chain-len', chains[3], f'{len(chains)} branches, at most 3')
    focal = 0
    for k, ch in enumerate(chains, 1):
        lis = [li for li in elems(ch) if li.tag == 'li']
        if len(lis) > 7:
            hit('chain-len', ch, f'branch {k} has {len(lis)} nodes, at most 7')
        focal += sum('focal' in li.cls for li in lis)
        if len(chains) >= 2:
            prev = sibling(ch, -1)
            if prev is None or prev.tag != 'p' or 'src' not in prev.cls or not re.search(L['branch'], text(prev)):
                hit('chain-label', ch, f'branch {k} is not preceded by a p.src branch label ({L["branch"]})')
        for li in lis:
            if q(li, None, 'kd') and not q(li, None, 'ev') and not re.search(L['est'], text(q1(li, None, 'claim') or li)):
                hit('chain-ev', li, f'node 「{text(li)[:30]}」 has a change marker but no .ev row')
    if chains and focal not in (1, 2):
        hit('chain-focal', chains[0], f'{focal} .focal nodes over the whole path, need 1 or 2')

    # layers and sections
    h2s = [h for h in elems(main) if h.tag == 'h2']
    h2names = {text(h): h for h in h2s}
    unchanged = h2names.get(L['unchanged'])
    ulines = []
    if unchanged is not None:
        sibs = elems(main)
        for n in sibs[sibs.index(unchanged) + 1:]:
            if n.tag == 'h2':
                break
            ulines += [text(x) for x in [n, *walk(n)] if x.tag in ('p', 'li')]
    for li in q(main, 'li'):
        if li.parent is None or li.parent.tag != 'ul' or 'layers' not in li.parent.cls:
            continue
        name = text(li)
        state = li.cls & {'on', 'off'}
        if len(state) != 1:
            hit('layer-pill', li, f'pill 「{name}」 needs class on or off')
        elif 'off' in state and name in h2names:
            hit('layer-pill', li, f'pill 「{name}」 is off but has a section')
        elif 'off' in state and not any(re.match(rf'{re.escape(name)}\s*(:|$)', t) for t in ulines):
            hit('layer-pill', li, f'off layer 「{name}」 is not listed under {L["unchanged"]}')
        elif 'on' in state and name in h2names:
            lead = sibling(h2names[name], 1)
            if lead is not None and 'lead' in lead.cls and re.match(L['nochange'], text(lead)):
                hit('layer-pill', li, f'section 「{name}」 says it did not change; make it one line under {L["unchanged"]} and set the pill off')
        if name == L['screen'] and scns and len(state) == 1:
            # The 화면 cell is step 4 of every scenario
            moved = [s.attrs.get('id', '') for s in scns
                     if any(a.attrs.get('data-step') == '4' and 'diff' in a.cls for a in q(s, 'a', 'step'))]
            if 'off' in state and moved:
                hit('layer-pill', li, f'pill 「{name}」 is off but the {name} cell changed in {", ".join(moved)}')
            elif 'on' in state and not moved and name not in h2names:
                hit('layer-pill', li, f'pill 「{name}」 is on but no scenario changes its {name} cell and there is no section; an unchanged layer is off')
    for h in h2s:
        if text(h) in (L['unchanged'], L['unintended']):
            continue
        nxt = sibling(h, 1)
        if nxt is None or nxt.tag != 'p' or 'lead' not in nxt.cls:
            hit('lead', h, f'h2 「{text(h)}」 is not followed by p.lead')
    base = all_ids.get('base', [None])[0]
    top = elems(main)
    after_base = set()
    if base is not None and base in top:
        for n in top[top.index(base) + 1:]:
            if n.tag == 'h2':
                break
            after_base.add(n)
            after_base.update(walk(n))
    for t in q(main, 'table', 'ft'):
        p = t.parent
        if not (p is main or ('tw' in p.cls and p.parent is main)):
            continue
        if t in after_base or (t in compats and badge not in (None, 'no')):
            continue
        n = len(body_rows(t))
        if n > 4:
            hit('unfolded', t, f'open table with {n} rows; fold it in <details>')

    # diagrams: only what a script printed
    for svg in q(root, 'svg'):
        if not {'erd', 'topo'} & set(svg.cls) or 'erd-wrap' not in svg.parent.cls:
            hit('hand-svg', svg, 'an <svg> that no script printed; give the parts and links to topology.py (or erd.py), or write the figure as a table')
    for n in walk(root):
        if n.tag in ('img', 'object', 'embed', 'iframe', 'source'):
            src = n.attrs.get('src') or n.attrs.get('data') or n.attrs.get('srcset') or ''
            if src.startswith('data:image/svg') or src.split('?')[0].split('#')[0].strip().lower().endswith('.svg'):
                hit('hand-svg', n, 'an SVG file shown as an image; a figure is drawn by topology.py or erd.py, or written as a table')

    # ids and links
    for i, ns in all_ids.items():
        if len(ns) > 1:
            hit('dup-id', ns[1], f'id {i!r} used {len(ns)} times')
    for a in walk(root):
        h = a.attrs.get('href', '')
        if a.tag == 'a' and h.startswith('#') and len(h) > 1 and h[1:] not in all_ids:
            hit('dead-link', a, f'href {h!r} has no target')
    return found


def main(argv):
    if len(argv) != 1:
        raise SystemExit(__doc__)
    try:
        src = open(argv[0], encoding='utf-8').read()
    except OSError as e:
        print(f'cannot read {argv[0]}: {e}', file=sys.stderr)
        return 1
    found = lint(src)
    counts = {k: 0 for k in KINDS}
    for kind, line in found:
        counts[kind] += 1
        print(line)
    print(json.dumps(counts, ensure_ascii=False))
    return 0


if __name__ == '__main__':
    if {'-h', '--help'} & set(sys.argv[1:]):
        print(__doc__.strip())
        raise SystemExit(0)
    sys.exit(main(sys.argv[1:]))
