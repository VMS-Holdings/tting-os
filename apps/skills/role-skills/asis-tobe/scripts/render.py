#!/usr/bin/env python3
"""Renders doc.json, the document's facts, into the document body: <main> ... </main> shaped exactly as references/template.html.

    python3 -I render.py doc.json [--out body.html]

The shape of doc.json is references/doc-json.md. You normally do not run this yourself: build.py runs it when its input is a .json file
and then goes on with includes, comment removal, image inlining, and the shell.

What it does:
1. Checks doc.json against the shape. Every error names the JSON path and what was expected, all of them at once; then exit code 2.
   A string that still holds {{ is an unfilled placeholder from doc.skeleton.json and is an error too.
2. Writes every element, class, id, and fixed label in the language of `lang`, and computes what is not a field: the badge and its text,
   the warning label, the rollback class, the layer pills, the 변경 없는 레이어 section, the scenario picker and mini rails, n/6 바뀜 / 신설,
   the scope line's counts of 추정:, 확인하지 못함, 실물 없음 (counted with structure_lint.py's own count, so the lint agrees), the
   나머지 n건 counts, the (n행) of folded tables, and the link from the user-change card to the first scenario.
3. Text fields take three marks: `code`, **bold**, [text](url). A backslash keeps the next ` * [ ] \\ as it is. Everything else is escaped.
   A block of type include becomes `<!-- include: NAME -->`; <img src> stays the relative path. build.py fills in both.

Prints the body to stdout, or writes it to --out. Standard library only.
"""
import html
import importlib.util
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
LAYERS = ['data', 'api', 'behavior', 'screen', 'user']
RANK = {'yes': 3, 'ord': 2, 'upd': 1, 'no': 0}
SHA = re.compile(r'[0-9a-f]{7,40}')
KD = {'add': '+', 'del': '−', 'mod': '~'}

T = {
    'ko': {
        'prs': lambda n: f'PR {n}건',
        'layer': {'data': '데이터', 'api': 'API 스펙', 'behavior': '동작', 'screen': '화면', 'user': '사용자 영향', 'compat': '호환성'},
        'sum_aria': '요약',
        'badge': {'yes': 'breaking change', 'ord': '배포 순서를 어기면 깨짐', 'no': '호환'},
        'until': {'reload': '새로고침 전까지', 'restart': '재시작 전까지', 'update': '업데이트 전까지', 'expire': '만료 전까지',
                  'deploy_end': '배포가 끝날 때까지'},
        'broken': lambda u: f'{u} 깨짐',
        'downtime': '중단 필요',
        'phase': {'expand': '확장 단계', 'migrate': '옮기기 단계', 'contract': '축소 단계', 'swap': '한 번에 교체'},
        'warn_order': '배포 순서', 'warn_stored': '쌓인 데이터', 'warn_outside': '리포 밖 호출처', 'existing': '기존 데이터',
        'back': {'ok': '되돌리기 가능', 'no': '되돌리기 불가', 'unverified': '되돌리기 확인하지 못함'},
        'ship': '배포',
        'uc_h': '사용자에게 달라지는 것', 'uc_head': ('사용자 행동', '지금', '바뀐 뒤'),
        'uc_link': ' 단계별 근거는 아래 <a href="#s1">시나리오</a>에 있다.',
        'order_h': '머지와 배포 순서', 'order_head': ('순서', 'PR', '머리 커밋', '먼저 끝낼 것'),
        'scope_b': '확인 범위',
        'rerun': lambda r, f: f'다시 돌린 주장 <span data-k="rerun">{r}</span>건, 고친 것 <span data-k="fixed">{f}</span>건.',
        'not_rerun': '<span data-k="rerun">다시 돌리지 않음</span>.',
        'counts': lambda: ('추정 <span data-k="est">\x00est\x00</span>건, 확인하지 못함 <span data-k="unv">\x00unv\x00</span>건, '
                           '실물 없음 <span data-k="na">\x00na\x00</span>건.'),
        'asks_aria': '읽는 사람이 묻는 것',
        'decide_h': '정해야 할 것', 'read_h': '먼저 볼 곳', 'check_h': '직접 확인하는 법',
        'none': '없음. ',
        'decide_fold': lambda n: f'나머지 {n}건과 근거' if n else '근거',
        'decide_ev': {1: '위 한 줄의 근거: ', 2: '위 두 줄의 근거: ', 3: '위 세 줄의 근거: '},
        'size': lambda f, a, d, n: f'파일 {f}개, <b>+{a} −{d}</b>, 새 파일 {n}개',
        'read_fold': '전제와 테스트',
        'new_lines': lambda n, k: f'새 파일 {n}개의 {k:,}줄은 위 줄 수에 들어 있지 않다.',
        'tests': '테스트 함수: ',
        'check_fold': lambda n: f'실행 방법과 나머지 {n}건' if n else '실행 방법',
        'get': '받기: ', 'run': '빌드와 실행: ', 'seed': '시드: ',
        'scn_h': '시나리오별 전후', 'picks_aria': '시나리오 고르기', 'scn': lambda n: f'시나리오 {n}',
        'tally': lambda n: f'{n}/6 바뀜', 'new': '신설',
        'legend': ('점선과 빗금', '실선과 채움', '걸친 단계 하나는 두 쪽이 같다는 뜻이다'),
        'cells': ['준비', '요청', '응답', '화면', '로그', '결과'],
        'sk': ['전제 조건', '트리거', '처리', '접점', '감사 추적', '사후 조건'],
        'same': '같음', 'na': '해당 없음',
        'rail_foot': '칩을 누르면 그 단계가 아래에 펼쳐진다. 좌우 화살표 키로도 옮긴다.', 'all': '여섯 단계 모두 펼치기',
        'new_ml': 'AS-IS: 이 행동을 할 수 없다. ', 'change_req': '변경 요청', 'cutover': '전환 계획',
        'commits': lambda r: f'{r} 커밋: ', 'from': '에서',
        'tl_aria': '머지 순서. ',
        'gate_hard': '굵은 세로선은 지켜야 하는 순서다.', 'gate_soft': '가는 세로선은 어겨도 깨지지 않는 순서다.',
        'src': '근거: ',
        'see_stage': lambda sid: f'캡처는 아래 <a href="#{sid}">화면 전후</a>에서 본다. ',
        'fields_head': ('필드', '변경', '리소스'), 'chg': {'add': '추가', 'del': '빠짐', 'mod': '바뀜', 'eq': '같음'},
        'emit': ('남긴다', '남기지 않는다'), 'log_legend': ('남는다', '남지 않는다'),
        'stage_h': '화면 전후', 'cmp_aria': '화면 비교 방식', 'modes': ('나란히', '스와이프', '겹쳐 보기'), 'marks': '바뀐 곳 표시',
        'same_stage': '두 캡처가 같다.',
        'slide_aria': lambda a, b: f'{a} 와 {b} 사이 위치' if (a, b) == ('AS-IS', 'TO-BE') else f'{a}, {b} 사이 위치', 'changed_h': '바뀐 곳',
        'missing_side': lambda s: f'실물 없음({s}): ', 'missing': '실물 없음: ',
        'base_h': '기준 커밋과 캡처 출처', 'base_head': ('구분', '리포', '커밋', '비고'),
        'base_kind': {'asis': 'AS-IS', 'tobe': 'TO-BE', 'capture': '캡처'},
        'chain_h': '영향 경로', 'branch': lambda n: f'갈래 {n}: ',
        'unchanged_h': '변경 없는 레이어', 'no_change': '변경 없음.', 'unintended_h': '의도 밖 변경',
        'compat_head': ('호출처', '깨질 수 있나', '구 스펙 사용', 'breaking 조건', '안전해지는 시점'),
        'yn': {'yes': '예', 'ord': '순서를 어기면', 'no': '아니오', 'na': '해당 없음', 'unverified': '확인하지 못함'},
        'partial': '부분 배포 상태: ', 'compat_fold': '호출처별 표',
        'rows': lambda n: f'({n}행)',
        'heads': {'api_fields': ('필드', 'AS-IS', 'TO-BE', '시맨틱 변경'), 'data_fields': ('테이블과 필드', 'AS-IS', 'TO-BE', '근거'),
                  'inputs': ('입력과 상태', 'AS-IS', 'TO-BE', '근거'), 'links': ('번호', '무엇이 오가나', '인증', '근거'),
                  'user_ac': ('이슈 AC와 사용자 행동', 'AS-IS', 'TO-BE', '맡은 PR'), 'user_action': ('사용자 행동', 'AS-IS', 'TO-BE'),
                  'runs': ('회차', '커밋', '확인한 것', '결과'), 'call_sites': ('호출하는 곳', '파일', '읽는 필드')},
        'chip_max': 14,
    },
    'en': {
        'prs': lambda n: f'{n} PR' if n == 1 else f'{n} PRs',
        'layer': {'data': 'Data', 'api': 'API contract', 'behavior': 'Behavior', 'screen': 'Screen', 'user': 'User impact',
                  'compat': 'Compatibility'},
        'sum_aria': 'Summary',
        'badge': {'yes': 'breaking change', 'ord': 'Breaks if rollout order is wrong', 'no': 'Compatible'},
        'until': {'reload': 'Until reloaded', 'restart': 'Until restarted', 'update': 'Until updated', 'expire': 'Until expired',
                  'deploy_end': 'Until the deploy ends'},
        'broken': lambda u: f'Broken {u[0].lower()}{u[1:]}',
        'downtime': 'Needs downtime',
        'phase': {'expand': 'Expand step', 'migrate': 'Migrate step', 'contract': 'Contract step', 'swap': 'Swap in one release'},
        'warn_order': 'Rollout order', 'warn_stored': 'Stored data', 'warn_outside': 'Outside the repo', 'existing': 'Existing data',
        'back': {'ok': 'Rollback possible', 'no': 'No rollback', 'unverified': 'Rollback not verified'},
        'ship': 'Ship',
        'uc_h': 'What changes for users', 'uc_head': ('User action', 'Now', 'After'),
        'uc_link': ' Step-by-step evidence is in the <a href="#s1">scenarios</a> below.',
        'order_h': 'Merge and rollout order', 'order_head': ('Order', 'PR', 'Head commit', 'Finish first'),
        'scope_b': 'Checked',
        'rerun': lambda r, f: f'<span data-k="rerun">{r}</span> claims re-run, <span data-k="fixed">{f}</span> corrected.',
        'not_rerun': '<span data-k="rerun">Not re-run</span>.',
        'counts': lambda: ('<span data-k="est">\x00est\x00</span> assumed, <span data-k="unv">\x00unv\x00</span> not verified, '
                           '<span data-k="na">\x00na\x00</span> not available.'),
        'asks_aria': 'What readers ask',
        'decide_h': 'To decide', 'read_h': 'Where to read first', 'check_h': 'How to check',
        'none': 'None. ',
        'decide_fold': lambda n: f'{n} more, with evidence' if n else 'Evidence',
        'decide_ev': {1: 'Evidence for the item above: ', 2: 'Evidence for the two items above: ',
                      3: 'Evidence for the three items above: '},
        'size': lambda f, a, d, n: f'{f} files, <b>+{a} −{d}</b>, {n} new files',
        'read_fold': 'Premises and tests',
        'new_lines': lambda n, k: f'The {k:,} lines of the {n} new files are not included in the line counts above.',
        'tests': 'Test functions: ',
        'check_fold': lambda n: f'How to run, and {n} more' if n else 'How to run',
        'get': 'Get the code: ', 'run': 'Build and run: ', 'seed': 'Seed: ',
        'scn_h': 'Scenarios, before and after', 'picks_aria': 'Choose a scenario', 'scn': lambda n: f'Scenario {n}',
        'tally': lambda n: f'{n}/6 changed', 'new': 'New',
        'legend': ('dashed and hatched', 'solid and filled', 'A step that spans both lanes is the same on both sides'),
        'cells': ['Setup', 'Request', 'Response', 'Screen', 'Logs', 'Outcome'],
        'sk': ['Precondition', 'Trigger', 'Process', 'Touchpoint', 'Audit trail', 'Postcondition'],
        'same': 'Same', 'na': 'Not applicable',
        'rail_foot': 'Select a chip to expand that step below. The left and right arrow keys also move between steps.',
        'all': 'Expand all six steps',
        'new_ml': 'AS-IS: This action is not possible. ', 'change_req': 'Change request', 'cutover': 'Cutover',
        'commits': lambda r: f'{r} commits: ', 'from': 'to',
        'tl_aria': 'Merge order. ',
        'gate_hard': 'A thick vertical line is an order that must be kept.',
        'gate_soft': 'A thin vertical line is an order that breaks nothing when not kept.',
        'src': 'Evidence: ',
        'see_stage': lambda sid: f'The captures are under <a href="#{sid}">Screens, before and after</a> below. ',
        'fields_head': ('Field', 'Change', 'Resource'), 'chg': {'add': 'Added', 'del': 'Removed', 'mod': 'Changed', 'eq': 'Same'},
        'emit': ('Emitted', 'Not emitted'), 'log_legend': ('Written', 'Not written'),
        'stage_h': 'Screens, before and after', 'cmp_aria': 'Screen comparison mode', 'modes': ('2-up', 'Swipe', 'Onion skin'),
        'marks': 'Show changes', 'same_stage': 'The two captures are the same.', 'slide_aria': lambda a, b: f'Position between {a} and {b}', 'changed_h': 'What changed',
        'missing_side': lambda s: f'Not available ({s}): ', 'missing': 'Not available: ',
        'base_h': 'Base commits and capture sources', 'base_head': ('Item', 'Repo', 'Commit', 'Notes'),
        'base_kind': {'asis': 'AS-IS', 'tobe': 'TO-BE', 'capture': 'Captures'},
        'chain_h': 'Impact chain', 'branch': lambda n: f'Branch {n}: ',
        'unchanged_h': 'Unchanged layers', 'no_change': 'No change.', 'unintended_h': 'Unintended changes',
        'compat_head': ('Consumer', 'Can it break?', 'Uses old contract', 'Breaks when', 'Safe after'),
        'yn': {'yes': 'Yes', 'ord': 'If the rollout order is wrong', 'no': 'No', 'na': 'Not applicable', 'unverified': 'Not verified'},
        'partial': 'Partial rollout state: ', 'compat_fold': 'By consumer',
        'rows': lambda n: f'({n} row)' if n == 1 else f'({n} rows)',
        'heads': {'api_fields': ('Field', 'AS-IS', 'TO-BE', 'Semantic change'), 'data_fields': ('Table and field', 'AS-IS', 'TO-BE', 'Evidence'),
                  'inputs': ('Input or state', 'AS-IS', 'TO-BE', 'Evidence'), 'links': ('No.', 'What goes over it', 'Authentication', 'Evidence'),
                  'user_ac': ('Acceptance criterion', 'AS-IS', 'TO-BE', 'Covered by'), 'user_action': ('User action', 'AS-IS', 'TO-BE'),
                  'runs': ('Run', 'Commit', 'What was checked', 'Result'), 'call_sites': ('Caller', 'File', 'Fields read')},
        'chip_max': 18,
    },
}


# ---------------------------------------------------------------- checking

class Checker:
    """Reads values out of doc.json and records every mismatch with its path. A bad value comes back as a harmless default,
    so rendering goes on and all errors are reported together."""

    def __init__(self):
        self.errors = []

    def err(self, path, msg):
        self.errors.append(f'{path or "(top)"}: {msg}')

    def obj(self, v, path, req, opt=()):
        if not isinstance(v, dict):
            self.err(path, f'expected an object, got {kind_of(v)}')
            return {}
        for k in v:
            if k not in req and k not in opt:
                self.err(join(path, k), 'unknown field')
        for k in req:
            if k not in v:
                self.err(join(path, k), 'missing')
        return v

    def lst(self, o, k, path, lo=0, hi=None):
        v = o.get(k, [])
        p = join(path, k)
        if not isinstance(v, list):
            self.err(p, f'expected a list, got {kind_of(v)}')
            return []
        if len(v) < lo:
            self.err(p, f'expected at least {lo} item(s), got {len(v)}')
        if hi is not None and len(v) > hi:
            self.err(p, f'expected at most {hi} item(s), got {len(v)}')
        return v

    def text(self, o, k, path, null=False, default=''):
        if k not in o:
            return None if null else default
        return self.text_v(o[k], join(path, k), null)

    def text_v(self, v, path, null=False):
        if v is None and null:
            return None
        if not isinstance(v, str):
            self.err(path, f'expected text{" or null" if null else ""}, got {kind_of(v)}')
            return None if null else ''
        if not v.strip():
            self.err(path, 'expected text, got an empty string' + (' (use null)' if null else ''))
        elif '\n' in v:
            self.err(path, 'expected one line of text, got a line break')
        return v

    def enum(self, o, k, path, choices, null=False):
        v = o.get(k)
        if v is None and null:
            return None
        if v not in choices:
            self.err(join(path, k), f'expected one of {", ".join(choices)}{" or null" if null else ""}, got {json.dumps(v, ensure_ascii=False)}')
            return None
        return v

    def int_(self, o, k, path, null=False, lo=None, hi=None):
        v = o.get(k)
        if v is None and null:
            return None
        if not isinstance(v, int) or isinstance(v, bool):
            self.err(join(path, k), f'expected an integer{" or null" if null else ""}, got {kind_of(v)}')
            return lo or 0
        if (lo is not None and v < lo) or (hi is not None and v > hi):
            self.err(join(path, k), f'expected an integer from {lo} to {hi}, got {v}')
        return v

    def num(self, o, k, path, lo=0, hi=100):
        v = o.get(k)
        if not isinstance(v, (int, float)) or isinstance(v, bool):
            self.err(join(path, k), f'expected a number, got {kind_of(v)}')
            return 0
        if v < lo or v > hi:
            self.err(join(path, k), f'expected a number from {lo} to {hi}, got {v}')
        return v

    def bool_(self, o, k, path, default=False):
        if k not in o:
            return default
        v = o[k]
        if not isinstance(v, bool):
            self.err(join(path, k), f'expected true or false, got {kind_of(v)}')
            return default
        return v


def join(path, k):
    return f'{path}[{k}]' if isinstance(k, int) else (f'{path}.{k}' if path else k)


def kind_of(v):
    if v is None:
        return 'null'
    return {bool: 'a boolean', int: 'a number', float: 'a number', str: 'text', list: 'a list', dict: 'an object'}.get(type(v), type(v).__name__)


def placeholders(v, path, ck):
    if isinstance(v, str):
        if '{{' in v:
            ck.err(path, f'unfilled placeholder 「{v[:60]}」')
    elif isinstance(v, list):
        for i, x in enumerate(v):
            placeholders(x, join(path, i), ck)
    elif isinstance(v, dict):
        for k, x in v.items():
            placeholders(x, join(path, k), ck)


# ---------------------------------------------------------------- text marks

LINK = re.compile(r'\[((?:\\.|[^\]\\])+)\]\(([^)\s]+)\)')


def esc(s, quote=False):
    return html.escape(s, quote=quote)


def md(s):
    """`code`, **bold**, [text](url); a backslash keeps the next mark character as it is; everything else is escaped."""
    if s is None:
        return ''
    out, i, n = [], 0, len(s)
    while i < n:
        c = s[i]
        if c == '\\' and i + 1 < n and s[i + 1] in '\\`*[]':
            out.append(esc(s[i + 1]))
            i += 2
        elif c == '`' and s.find('`', i + 1) > i:
            j = s.find('`', i + 1)
            out.append(f'<code>{esc(s[i + 1:j])}</code>')
            i = j + 1
        elif s.startswith('**', i) and s.find('**', i + 2) > i + 2:
            j = s.find('**', i + 2)
            out.append(f'<b>{md(s[i + 2:j])}</b>')
            i = j + 2
        elif c == '[' and LINK.match(s, i):
            m = LINK.match(s, i)
            out.append(f'<a href="{esc(m.group(2), True)}">{md(m.group(1))}</a>')
            i = m.end()
        else:
            out.append(esc(c))
            i += 1
    return ''.join(out)


def code_or_md(s):
    """A value with no marks at all is one identifier: shown as code. Otherwise the marks decide."""
    if s is None:
        return ''
    return f'<code>{esc(s)}</code>' if not re.search(r'[`*\[\\]', s) else md(s)


def commit(s):
    return f'<code>{esc(s)}</code>' if SHA.fullmatch(s or '') else md(s)


def fmt(v):
    if isinstance(v, float) and v.is_integer():
        v = int(v)
    return str(v)


# ---------------------------------------------------------------- rendering

class Renderer:
    def __init__(self, doc, base):
        self.ck = Checker()
        self.doc = doc
        self.base = base
        self.L = T['ko']
        self.includes = []
        self.stage_no = 0

    # -- small pieces

    def file_ok(self, name, path, what):
        if not isinstance(name, str) or not name:
            return
        full = os.path.realpath(os.path.join(self.base, name))
        if os.path.isabs(name) or os.path.commonpath([full, os.path.realpath(self.base)]) != os.path.realpath(self.base):
            self.ck.err(path, f'expected a {what} path inside the folder of doc.json, got {name}')
        elif not os.path.isfile(full):
            self.ck.err(path, f'{what} not found next to doc.json: {name}')

    # -- blocks

    def blocks(self, v, path, ctx=None):
        if not isinstance(v, list):
            self.ck.err(path, f'expected a list of blocks, got {kind_of(v)}')
            return []
        out = []
        for i, b in enumerate(v):
            out += self.block(b, join(path, i), ctx)
        return out

    def block(self, b, path, ctx):
        ck, L = self.ck, self.L
        if not isinstance(b, dict) or 'type' not in b:
            ck.err(path, 'expected a block object with a type')
            return []
        t = b['type']
        shapes = {'same': ['text'], 'include': ['file'], 'split': ['b'], 'fields': ['rows'], 'logs': ['rows'],
                  'cost': ['label', 'a', 'b'], 'table': ['head', 'rows'], 'details': ['summary', 'blocks'], 'p': ['text'],
                  'note': ['text'], 'src': ['text'], 'list': ['items'], 'h3': ['text'], 'stage': None, 'missing': ['text']}
        if t not in shapes:
            ck.err(join(path, 'type'), f'expected one of {", ".join(shapes)}, got {json.dumps(t, ensure_ascii=False)}')
            return []
        if t == 'stage':
            return self.stage(b, path, None, stage_block=True)
        opt = {'split': ['a', 'rich'], 'table': ['cmp', 'fold', 'head_last'], 'h3': ['id']}.get(t, [])
        ck.obj(b, path, ['type'] + shapes[t], opt)
        if t == 'same':
            lab = L['na'] if ctx == 'na' else L['same']
            return [f'<div class="side same"><b>{lab}.</b> {md(ck.text(b, "text", path))}</div>']
        if t == 'include':
            name = b.get('file')
            if not isinstance(name, str) or not name.strip():
                ck.err(join(path, 'file'), 'expected a file name')
                return []
            self.file_ok(name, join(path, 'file'), 'include file')
            if '-->' in name:
                ck.err(join(path, 'file'), 'a file name cannot hold -->')
            self.includes.append(name)
            return [f'<!-- include: {name} -->']
        if t == 'split':
            def side(k, cls, lt):
                v = b.get(k)
                p = join(path, k)
                if isinstance(v, list):
                    if not v:
                        ck.err(p, 'expected text or a non-empty list of texts')
                    body = '<ul>' + ''.join(f'<li>{md(ck.text_v(x, join(p, i)))}</li>' for i, x in enumerate(v)) + '</ul>'
                else:
                    body = f'<p>{md(ck.text_v(v, p))}</p>'
                return f'  <div class="side {cls}"><i class="lt {lt}">{"AS-IS" if lt == "a" else "TO-BE"}</i>{body}</div>'
            rich = ck.bool_(b, 'rich', path)
            if b.get('a') is None:
                return ['<div class="split solo">', side('b', 'b', 'b'), '</div>']
            return [f'<div class="split{" rich" if rich else ""}">', side('a', 'a hatch', 'a'), side('b', 'b', 'b'), '</div>']
        if t == 'fields':
            rows = []
            for i, r in enumerate(ck.lst(b, 'rows', path, lo=1)):
                p = join(join(path, 'rows'), i)
                ck.obj(r, p, ['field', 'change', 'res'], ['type'])
                if not isinstance(r, dict):
                    continue
                ch = ck.enum(r, 'change', p, ['add', 'del', 'mod', 'eq'])
                fv = r.get('field')
                if isinstance(fv, dict):
                    ck.obj(fv, join(p, 'field'), ['old', 'new'])
                    fld = (f'<code class="old">{esc(ck.text(fv, "old", join(p, "field")))}</code> → '
                           f'<code class="new">{esc(ck.text(fv, "new", join(p, "field")))}</code>')
                else:
                    fld = code_or_md(ck.text(r, 'field', p))
                typ = ck.text(r, 'type', p, null=True)
                if typ:
                    fld += f' <code>{esc(typ)}</code>'
                if ch == 'eq':
                    chg = f'<span class="chg eq">{L["chg"]["eq"]}</span>'
                elif ch:
                    chg = f'<span class="chg"><i class="kd {ch}" aria-hidden="true">{KD[ch]}</i>{L["chg"][ch]}</span>'
                else:
                    chg = ''
                cls = f' class="{ch}"' if ch in ('add', 'del') else ''
                rows.append(f'    <tr{cls}><td>{fld}</td><td>{chg}</td><td>{md(ck.text(r, "res", p))}</td></tr>')
            h = ''.join(f'<th>{x}</th>' for x in L['fields_head'])
            return ['<table class="ft">', f'  <thead><tr>{h}</tr></thead>', '  <tbody>', *rows, '  </tbody>', '</table>']
        if t == 'logs':
            out = ['<div class="logs">']
            for i, r in enumerate(ck.lst(b, 'rows', path, lo=1)):
                p = join(join(path, 'rows'), i)
                ck.obj(r, p, ['branch', 'event', 'change'], ['a', 'b'])
                if not isinstance(r, dict):
                    continue
                ch = ck.enum(r, 'change', p, ['add', 'del', 'mod', 'eq'])
                kd = f'<i class="kd {ch}" aria-hidden="true">{KD[ch]}</i>' if ch in KD else ''
                out.append('  <div class="logrow">')
                out.append(f'    <div class="ev"><div class="ch">{kd}{md(ck.text(r, "branch", p))}</div>{code_or_md(ck.text(r, "event", p))}</div>')
                for k, cls, lt in (('a', 'la hatch', 'a'), ('b', 'lb', 'b')):
                    s = r.get(k)
                    if s is None:
                        continue
                    sp = join(p, k)
                    ck.obj(s, sp, ['emit', 'text'])
                    if not isinstance(s, dict):
                        continue
                    em = ck.bool_(s, 'emit', sp)
                    dot = 'dot' if em else 'dot off'
                    out.append(f'    <div class="{cls}"><i class="lt {lt}">{"AS-IS" if lt == "a" else "TO-BE"}</i><div class="emit">'
                               f'<i class="{dot}" aria-hidden="true"></i>{L["emit"][0 if em else 1]}</div>{md(ck.text(s, "text", sp))}</div>')
                out.append('  </div>')
            out.append('</div>')
            out.append(f'<p class="legend"><span><i class="dot" aria-hidden="true"></i>{L["log_legend"][0]}</span>'
                       f'<span><i class="dot off" aria-hidden="true"></i>{L["log_legend"][1]}</span></p>')
            return out
        if t == 'cost':
            out = [f'<div class="cost" role="img" aria-label="{esc(ck.text(b, "label", path), True)}">']
            for k, cls in (('a', 'a hatch'), ('b', 'b')):
                s = ck.obj(b.get(k), join(path, k), ['value', 'ratio'])
                r = fmt(ck.num(s, 'ratio', join(path, k)))
                out.append(f'  <div class="cbar"><i class="lt {k}">{"AS-IS" if k == "a" else "TO-BE"}</i><div class="track">'
                           f'<div class="fill {cls}" style="width:{r}%">{md(ck.text(s, "value", join(path, k)))}</div></div></div>')
            out.append('</div>')
            return out
        if t == 'table':
            return self.table(b, path)
        if t == 'details':
            inner = self.blocks(b.get('blocks'), join(path, 'blocks'))
            return [f'<details><summary>{md(ck.text(b, "summary", path))}</summary>', *['  ' + x for x in inner], '</details>']
        if t in ('p', 'note', 'src'):
            cls = '' if t == 'p' else f' class="{t}"'
            return [f'<p{cls}>{md(ck.text(b, "text", path))}</p>']
        if t == 'missing':
            return [f'<p class="missing">{L["missing"]}{md(ck.text(b, "text", path))}</p>']
        if t == 'list':
            items = ck.lst(b, 'items', path, lo=1)
            return ['<ul>', *[f'  <li>{md(ck.text_v(x, join(join(path, "items"), i)))}</li>' for i, x in enumerate(items)], '</ul>']
        if t == 'h3':
            i = ck.text(b, 'id', path, null=True)
            if i is not None and not re.fullmatch(r'[A-Za-z][\w-]*', i):
                ck.err(join(path, 'id'), f'expected an id of letters, digits, - and _, got {i}')
            return [f'<h3{f" id={chr(34)}{esc(i, True)}{chr(34)}" if i else ""}>{md(ck.text(b, "text", path))}</h3>']
        return []

    def table(self, b, path):
        ck, L = self.ck, self.L
        head = b.get('head')
        if isinstance(head, str):
            if head not in L['heads']:
                ck.err(join(path, 'head'), f'expected one of {", ".join(L["heads"])} or a list of texts, got {head}')
                cells = []
            else:
                cells = [esc(x) for x in L['heads'][head]]
                if head == 'user_action':
                    cells.append(md(ck.text_v(b.get('head_last'), join(path, 'head_last'))))
                elif 'head_last' in b:
                    ck.err(join(path, 'head_last'), 'only with head user_action')
        elif isinstance(head, list) and head:
            cells = [md(ck.text_v(x, join(join(path, 'head'), i))) for i, x in enumerate(head)]
        else:
            ck.err(join(path, 'head'), f'expected a header key or a list of texts, got {kind_of(head)}')
            cells = []
        rows = []
        for i, r in enumerate(ck.lst(b, 'rows', path, lo=1)):
            p = join(join(path, 'rows'), i)
            if not isinstance(r, list):
                ck.err(p, f'expected a list of texts, got {kind_of(r)}')
                continue
            tds, width = [], 0
            for j, c in enumerate(r):
                if isinstance(c, dict):
                    ck.obj(c, join(p, j), ['old', 'new'])
                    tds.append(f'<td colspan="2"><code class="old">{esc(ck.text(c, "old", join(p, j)))}</code> → '
                               f'<code class="new">{esc(ck.text(c, "new", join(p, j)))}</code></td>')
                    width += 2
                else:
                    tds.append(f'<td>{md(ck.text_v(c, join(p, j)))}</td>')
                    width += 1
            if cells and width != len(cells):
                ck.err(p, f'expected {len(cells)} cells to match the header (a rename counts as two), got {width}')
            rows.append(f'    <tr>{"".join(tds)}</tr>')
        cls = 'ft cmp' if ck.bool_(b, 'cmp', path) else 'ft'
        out = [f'<table class="{cls}">', f'  <thead><tr>{"".join(f"<th>{c}</th>" for c in cells)}</tr></thead>', '  <tbody>', *rows,
               '  </tbody>', '</table>']
        fold = ck.text(b, 'fold', path, null=True)
        if fold:
            return [f'<details><summary>{md(fold)} {L["rows"](len(rows))}</summary>', *out, '</details>']
        return out

    # -- stage

    def stage(self, st, path, sid, stage_block=False, k=1):
        ck, L = self.ck, self.L
        ck.obj(st, path, (['type'] if stage_block else []) + ['title', 'capnote'],
               ['wide', 'a', 'b', 'callouts', 'missing', 'offs', 'note', 'labels', 'same'])
        if not isinstance(st, dict):
            return []
        # Both sides can be the new version at two moments (references/screens.md): labels then replace AS-IS and TO-BE in this stage
        lab = {'a': 'AS-IS', 'b': 'TO-BE'}
        labels = st.get('labels')
        if labels is not None:
            if not isinstance(labels, list) or len(labels) != 2:
                got = f'a list of {len(labels)}' if isinstance(labels, list) else kind_of(labels)
                ck.err(join(path, 'labels'), f'expected [a, b], two texts, or null; got {got}')
            else:
                lab = {k: ck.text_v(v, join(join(path, 'labels'), i)) or lab[k] for i, (k, v) in enumerate(zip('ab', labels))}
        if sid is None:
            self.stage_no += 1
            stid = f'stage-{self.stage_no}'
        else:
            stid = f'{sid}-stage' if k == 1 else f'{sid}-stage-{k}'
        a, b = st.get('a'), st.get('b')
        solo = a is None or b is None
        same = ck.bool_(st, 'same', path)
        if a is None and b is None:
            ck.err(path, 'a and b are both null; a stage needs at least one capture')
        if same and solo:
            ck.err(join(path, 'same'), 'only on a stage with both captures')
        missing = ck.text(st, 'missing', path, null=True)
        if solo and not missing:
            ck.err(join(path, 'missing'), 'a stage with one side null needs the reason in missing')
        if not solo and missing:
            ck.err(join(path, 'missing'), 'only for a stage with one side null')
        wide = ck.bool_(st, 'wide', path)
        cls = 'stage' + (' wide' if wide else '') + (' solo' if solo else '') + (' same' if same else '')
        out = [f'<div class="{cls}" id="{stid}" data-mode="2up">', '  <div class="stage-bar">',
               f'    <h4>{L["stage_h"]} <small>{md(ck.text(st, "title", path))}</small></h4>']
        if not solo:
            m = L['modes']
            out += ['    <div class="tools nojs-hide">',
                    f'      <span class="seg" role="group" aria-label="{L["cmp_aria"]}"><button type="button" data-mode="2up" aria-pressed="true">{m[0]}</button>'
                    f'<button type="button" data-mode="swipe" aria-pressed="false">{m[1]}</button>'
                    f'<button type="button" data-mode="onion" aria-pressed="false">{m[2]}</button></span>']
            if not same:
                out.append(f'      <button class="btn" type="button" data-marks aria-pressed="true">{L["marks"]}</button>')
            out.append('    </div>')
        out.append('  </div>')
        if solo:
            out.append(f'  <p class="missing">{L["missing_side"](esc(lab["a"] if a is None else lab["b"]))}{md(missing)}</p>')
        out += ['  <div class="stage-grid">', '    <div class="viewer">', '      <div class="shots" data-mode="2up">']
        nums = {'a': set(), 'b': set()}
        sizes = []
        for side in ('a', 'b'):
            f = st.get(side)
            if f is None:
                continue
            p = join(path, side)
            ck.obj(f, p, ['src', 'w', 'h', 'alt'], ['marks'])
            if not isinstance(f, dict):
                continue
            src = ck.text(f, 'src', p)
            self.file_ok(src, join(p, 'src'), 'capture')
            w, h = ck.int_(f, 'w', p, lo=1), ck.int_(f, 'h', p, lo=1)
            sizes.append((w, h))
            lt = lab[side]
            marks = []
            mlist = ck.lst(f, 'marks', p)
            if same and mlist:
                ck.err(join(p, 'marks'), 'a stage with same: true has no boxes')
            for i, mk in enumerate(mlist):
                mp = join(join(p, 'marks'), i)
                ck.obj(mk, mp, ['x', 'y', 'w', 'h', 'n'], ['out', 'left'])
                if not isinstance(mk, dict):
                    continue
                n = ck.int_(mk, 'n', mp, lo=1, hi=99)
                if n in nums[side]:
                    ck.err(join(mp, 'n'), f'number {n} is used twice on this side')
                nums[side].add(n)
                o = ck.enum(mk, 'out', mp, ['down', 'up'], null=True)
                ncls = f'n {side}' + {None: '', 'down': ' out', 'up': ' out up'}[o] + (' l' if ck.bool_(mk, 'left', mp) else '')
                box = ';'.join(f'{css}:{fmt(ck.num(mk, key, mp))}%' for css, key in (('left', 'x'), ('top', 'y'), ('width', 'w'), ('height', 'h')))
                marks.append(f'          <span class="mark" style="{box}"><span class="{ncls}" aria-hidden="true">{n}</span></span>')
            img = (f'<img src="{esc(src, True)}" width="{w}" height="{h}" alt="{esc(lt + ". " + ck.text(f, "alt", p), True)}">')
            body = '\n'.join([img] + marks)
            out.append(f'        <figure class="frame {side}"><figcaption><i class="lt {side}">{esc(lt)}</i></figcaption>')
            out.append(f'          <div class="bezel"><div class="shot">{body}</div></div></figure>')
        if len(sizes) == 2 and sizes[0] != sizes[1]:
            ck.err(path, f'the two captures differ in size: {sizes[0][0]}×{sizes[0][1]} and {sizes[1][0]}×{sizes[1][1]}; crop them to one size')
        boxed = nums['a'] | nums['b']
        if not same and not solo and not boxed:
            ck.err(path, 'a two-sided stage needs at least one box (a one-side change is boxed on that side only); '
                         'for two identical captures set same: true')
        if not solo:
            out.append('        <span class="cut" aria-hidden="true"></span>')
        out.append('      </div>')
        if not solo:
            out.append(f'      <label class="slide"><span>{esc(lab["a"])}</span><input type="range" min="0" max="100" value="50" '
                       f'aria-label="{esc(L["slide_aria"](lab["a"], lab["b"]), True)}"><span>{esc(lab["b"])}</span></label>')
        offs = ck.text(st, 'offs', path, null=True)
        if offs:
            out.append(f'      <p class="capnote offs">{md(offs)}</p>')
        out += [f'      <p class="capnote">{md(ck.text(st, "capnote", path))}</p>', '    </div>', '    <div class="notes">']
        note = ck.text(st, 'note', path, null=True)
        if same:
            if st.get('callouts'):
                ck.err(join(path, 'callouts'), 'a stage with same: true has no callouts')
            out.append(f'      <p class="note">{L["same_stage"]}{" " + md(note) if note else ""}</p>')
            out += ['    </div>', '  </div>', '</div>']
            return out
        out += [f'      <h5>{L["changed_h"]}</h5>', '      <ol class="callouts">']
        called = []
        for i, c in enumerate(ck.lst(st, 'callouts', path, lo=1)):
            cp = join(join(path, 'callouts'), i)
            ck.obj(c, cp, ['n', 'side'], ['a', 'b'])
            if not isinstance(c, dict):
                continue
            n = ck.int_(c, 'n', cp, lo=1, hi=99)
            called.append(n)
            sd = ck.enum(c, 'side', cp, ['both', 'a', 'b'])
            need = {'both': ('a', 'b'), 'a': ('a',), 'b': ('b',)}.get(sd, ())
            for k2 in ('a', 'b'):
                if k2 in need and c.get(k2) is None:
                    ck.err(join(cp, k2), 'missing')
                elif k2 not in need and c.get(k2) is not None:
                    ck.err(join(cp, k2), f'expected null or left out with side {sd}')
                if k2 in need and st.get(k2) is None:
                    ck.err(join(cp, 'side'), f'callout {n} names side {k2}, but this stage has no {k2} capture')
                elif k2 in need and n not in nums[k2]:
                    ck.err(join(cp, 'side'), f'callout {n} names side {k2}, but the {k2} capture has no box {n}')
            spans = [f'          <span><i class="lt {k2}">{esc(lab[k2])}</i>{md(ck.text(c, k2, cp))}</span>' for k2 in need]
            nside = 'a' if sd == 'a' else 'b'
            out += [f'        <li><span class="n {nside}" aria-hidden="true">{n}</span><div class="sides{"" if sd == "both" else " one"}">',
                    *spans, '        </div></li>']
        if sorted(called) != list(range(1, len(called) + 1)):
            ck.err(join(path, 'callouts'), f'callout numbers {called} are not 1..{len(called)} in order')
        for n in sorted(boxed - set(called)):
            ck.err(path, f'box {n} has no callout')
        out.append('      </ol>')
        if note:
            out.append(f'      <p class="note">{md(note)}</p>')
        out += ['    </div>', '  </div>', '</div>']
        return out

    # -- the page

    def render(self):
        d, ck = self.doc, self.ck
        placeholders(d, '', ck)
        top_req = ['lang', 'title', 'lead', 'repos', 'prs', 'date', 'summary', 'user_changes', 'scope', 'asks',
                   'scenarios', 'base', 'chain', 'sections']
        ck.obj(d, '', top_req, ['key', 'unchanged', 'compat', 'unintended'])
        if not isinstance(d, dict):
            return None
        lang = ck.enum(d, 'lang', '', ['ko', 'en']) or 'ko'
        L = self.L = T[lang]

        # layers: unchanged list decides the pills
        unchanged = {}
        for i, u in enumerate(ck.lst(d, 'unchanged', '')):
            p = join('unchanged', i)
            ck.obj(u, p, ['layer', 'text'])
            if not isinstance(u, dict):
                continue
            ly = ck.enum(u, 'layer', p, LAYERS + ['compat'])
            if ly in unchanged:
                ck.err(join(p, 'layer'), f'{ly} is listed twice')
            if ly:
                unchanged[ly] = ck.text(u, 'text', p)
        changed = [ly for ly in LAYERS if ly not in unchanged]

        # compat decides the badge
        compat = d.get('compat')
        rows_html, worst, worst_row, outside = [], 'no', None, False
        if compat is not None:
            ck.obj(compat, 'compat', ['lead', 'rows'], ['partial'])
            if 'compat' in unchanged:
                ck.err('unchanged', 'lists compat while compat is set; one or the other')
            crow = ck.lst(compat, 'rows', 'compat', lo=1) if isinstance(compat, dict) else []
            for i, r in enumerate(crow):
                p = join('compat.rows', i)
                ck.obj(r, p, ['consumer', 'breaks', 'old', 'when', 'safe'], ['until', 'counts_as'])
                if not isinstance(r, dict):
                    continue
                br = ck.enum(r, 'breaks', p, ['yes', 'ord', 'upd', 'no', 'na', 'unverified'])
                until = r.get('until')
                if br == 'upd':
                    until = ck.enum(r, 'until', p, list(L['until']))
                elif until is not None and br is not None:
                    ck.err(join(p, 'until'), 'only on a row whose breaks is upd; use null')
                cas = r.get('counts_as')
                if cas is not None:
                    if br is None:
                        pass
                    elif br != 'unverified':
                        ck.err(join(p, 'counts_as'), 'only on a row whose breaks is unverified')
                    elif cas != 'yes':
                        ck.err(join(p, 'counts_as'), f'expected "yes" or null, got {json.dumps(cas, ensure_ascii=False)}')
                eff = 'yes' if (br == 'unverified' and cas == 'yes') else br
                if eff in RANK and RANK[eff] > RANK[worst]:
                    worst, worst_row = eff, r
                    outside = br == 'unverified'
                elif eff == 'yes' and worst == 'yes' and br != 'unverified':
                    outside = False
                if br == 'upd':
                    yn, cls = L['until'].get(until or 'reload'), 'yes'
                elif br:
                    yn, cls = L['yn'][br], 'yes' if br in ('yes', 'ord') else 'no'
                else:
                    yn, cls = '', 'no'
                rows_html.append(f'      <tr><td>{md(ck.text(r, "consumer", p))}</td><td><span class="yn {cls}">{yn}</span></td>'
                                 f'<td>{md(ck.text(r, "old", p))}</td><td>{md(ck.text(r, "when", p))}</td><td>{md(ck.text(r, "safe", p))}</td></tr>')
        badge = worst
        if badge == 'no' and any(isinstance(r, dict) and r.get('breaks') == 'unverified' for r in (compat or {}).get('rows', []) if isinstance(compat, dict)):
            ck.err('compat.rows', 'a row says unverified while every other row leaves the badge no: make it no with evidence that nothing it '
                   'could use changed, or give it "counts_as": "yes" (compatibility.md, "Consumers you could not look at")')
        if compat is None:
            if 'compat' not in unchanged:
                ck.err('compat', 'is null, so unchanged needs a compat line (or give the compatibility rows)')
        upd_until = L['until'].get((worst_row or {}).get('until') or 'reload') if badge == 'upd' else None

        # summary
        sm = ck.obj(d.get('summary'), 'summary', ['verdict', 'rollback'], ['phase', 'downtime', 'warn', 'warn_label', 'data_warn', 'ship', 'order'])
        phase = ck.enum(sm, 'phase', 'summary', list(L['phase']), null=True)
        shape_changed = any(ly in changed for ly in ('data', 'api'))
        if shape_changed and phase is None and sm.get('phase') is None:
            ck.err('summary.phase', 'required: the data or api layer changed (expand, migrate, contract, or swap)')
        if not shape_changed and phase is not None:
            ck.err('summary.phase', 'expected null: neither the data nor the api layer changed')
        downtime = ck.bool_(sm, 'downtime', 'summary')
        if downtime and badge not in ('ord', 'yes'):
            ck.err('summary.downtime', f'only with a badge of ord or yes; the compatibility rows make the badge {badge}')
        warn = ck.text(sm, 'warn', 'summary', null=True)
        if badge != 'no' and not warn:
            ck.err('summary.warn', f'required: the compatibility rows make the badge {badge}')
        if badge == 'no' and warn:
            ck.err('summary.warn', 'expected null: the compatibility rows make the badge no (호환)')
        data_warn = ck.text(sm, 'data_warn', 'summary', null=True)
        rb = ck.obj(sm.get('rollback'), 'summary.rollback', ['kind', 'text'])
        rbk = ck.enum(rb, 'kind', 'summary.rollback', ['ok', 'no', 'unverified']) or 'ok'
        ship = ck.text(sm, 'ship', 'summary', null=True)
        order = sm.get('order')
        if (ship is None) == (order is None):
            ck.err('summary', 'exactly one of ship and order is set')

        badge_txt = L['broken'](upd_until) if badge == 'upd' else L['badge'][badge]
        card1 = [f'      <span class="brk {badge}">{esc(badge_txt)}</span>']
        if downtime:
            card1.append(f'      <span class="downtime">{L["downtime"]}</span>')
        if phase:
            card1.append(f'      <span class="phase {phase}">{L["phase"][phase]}</span>')
        card1.append(f'      <p class="verdict">{md(ck.text(sm, "verdict", "summary"))}</p>')
        wlab = ck.enum(sm, 'warn_label', 'summary', ['order', 'stored'], null=True)
        if wlab is not None and badge != 'yes':
            ck.err('summary.warn_label', f'only with the badge yes; the compatibility rows make the badge {badge}, whose label is derived')
        if warn and badge != 'no':
            wl = upd_until if badge == 'upd' else (L['warn_outside'] if outside else L['warn_order'])
            if wlab is not None and badge == 'yes':
                wl = L['warn_stored'] if wlab == 'stored' else L['warn_order']
            card1.append(f'      <div class="warn"><b>{wl}</b><span>{md(warn)}</span></div>')
        if data_warn:
            card1.append(f'      <div class="warn"><b>{L["existing"]}</b><span>{md(data_warn)}</span></div>')
        card1.append(f'      <div class="warn back{" ok" if rbk == "ok" else ""}"><b>{L["back"][rbk]}</b><span>{md(ck.text(rb, "text", "summary.rollback"))}</span></div>')
        if ship:
            card1.append(f'      <p class="ship"><b>{L["ship"]}</b>{md(ship)}</p>')

        uc_in = d.get('user_changes')
        uc_none = isinstance(uc_in, dict) and 'none' in uc_in
        uc = ck.obj(uc_in, 'user_changes', ['none'] if uc_none else ['rows', 'note'])
        uc_rows = []
        if not uc_none and isinstance(uc.get('rows'), list) and not uc['rows']:
            ck.err('user_changes.rows', 'is empty; with nothing a user does differently write {"none": "<evidence>"} instead')
        for i, r in enumerate([] if uc_none else ck.lst(uc, 'rows', 'user_changes', hi=6)):
            p = join('user_changes.rows', i)
            if not isinstance(r, list) or len(r) != 3:
                ck.err(p, 'expected [action, now, after]')
                continue
            uc_rows.append('          <tr>' + ''.join(f'<td>{md(ck.text_v(x, join(p, j)))}</td>' for j, x in enumerate(r)) + '</tr>')
        uc_head = ''.join(f'<th>{x}</th>' for x in L['uc_head'])
        if uc_none:
            uc_card = [f'      <p class="src">{L["none"]}{md(ck.text(uc, "none", "user_changes"))}{L["uc_link"]}</p>']
        else:
            uc_card = ['      <table class="ft uc">', f'        <thead><tr>{uc_head}</tr></thead>', '        <tbody>', *uc_rows, '        </tbody>',
                       '      </table>', f'      <p class="src">{md(ck.text(uc, "note", "user_changes"))}{L["uc_link"]}</p>']

        order_html = []
        if order is not None:
            ck.obj(order, 'summary.order', ['rows'], ['note'])
            orows = []
            for i, r in enumerate(ck.lst(order, 'rows', 'summary.order', lo=2) if isinstance(order, dict) else []):
                p = join('summary.order.rows', i)
                ck.obj(r, p, ['step', 'pr', 'commit', 'after'])
                if not isinstance(r, dict):
                    continue
                orows.append(f'          <tr><td>{ck.int_(r, "step", p, lo=1)}</td><td>{md(ck.text(r, "pr", p))}</td>'
                             f'<td>{commit(ck.text(r, "commit", p))}</td><td>{md(ck.text(r, "after", p))}</td></tr>')
            note = ck.text(order, 'note', 'summary.order', null=True) if isinstance(order, dict) else None
            oh = ''.join(f'<th>{x}</th>' for x in L['order_head'])
            order_html = ['    <div class="card order">', f'      <h4>{L["order_h"]}</h4>', '      <table class="ft">',
                          f'        <thead><tr>{oh}</tr></thead>', '        <tbody>', *orows, '        </tbody>', '      </table>']
            if note:
                order_html.append(f'      <p class="note">{md(note)}</p>')
            order_html.append('    </div>')

        # scope
        sc = ck.obj(d.get('scope'), 'scope', ['rerun', 'fixed'])
        rerun = ck.int_(sc, 'rerun', 'scope', null=True, lo=0)
        fixed = ck.int_(sc, 'fixed', 'scope', null=True, lo=0)
        if (rerun is None) != (fixed is None):
            ck.err('scope', 'rerun and fixed are both integers or both null')
        first = L['not_rerun'] if rerun is None else L['rerun'](rerun, fixed)
        scope = f'  <p class="scope"><b>{L["scope_b"]}</b>{first} {L["counts"]()}</p>'

        asks = self.asks(d.get('asks'))
        scen = self.scenarios(d.get('scenarios'))
        base = self.base_table(d.get('base'))
        chain = self.chain(d.get('chain'))

        # screen pill against the scenarios' screen cells
        screen_moved = getattr(self, 'screen_moved', False)

        # sections
        sec_html, seen = [], set()
        for i, s in enumerate(ck.lst(d, 'sections', '')):
            p = join('sections', i)
            ck.obj(s, p, ['layer', 'lead', 'blocks'])
            if not isinstance(s, dict):
                continue
            ly = ck.enum(s, 'layer', p, LAYERS)
            if ly in seen:
                ck.err(join(p, 'layer'), f'{ly} has two sections')
            if ly in unchanged:
                ck.err(join(p, 'layer'), f'{ly} is listed in unchanged; an unchanged layer has no section')
            seen.add(ly)
            sec_html += ['', f'  <h2 id="{ly}">{L["layer"].get(ly, "")}</h2>', f'  <p class="lead">{md(ck.text(s, "lead", p))}</p>']
            sec_html += ['  ' + x for x in self.blocks(s.get('blocks'), join(p, 'blocks'))]
        if screen_moved and 'screen' in unchanged:
            ck.err('unchanged', 'lists screen, but a scenario\'s 화면 cell (cell 4) changed')
        if 'screen' in changed and not screen_moved and 'screen' not in seen:
            ck.err('unchanged', 'screen is not listed, but no scenario changes its 화면 cell and there is no screen section')

        if compat is not None and isinstance(compat, dict):
            ch = ''.join(f'<th>{x}</th>' for x in L['compat_head'])
            sec_html += ['', f'  <h2 id="compat">{L["layer"]["compat"]}</h2>', f'  <p class="lead">{md(ck.text(compat, "lead", "compat"))}</p>',
                         *([f'  <details><summary>{L["compat_fold"]} {L["rows"](len(rows_html))}</summary>'] if badge == 'no' and len(rows_html) > 4 else []),
                         '  <table class="ft">', f'    <thead><tr>{ch}</tr></thead>', '    <tbody>', *rows_html, '    </tbody>', '  </table>',
                         *(['  </details>'] if badge == 'no' and len(rows_html) > 4 else [])]
            partial = ck.text(compat, 'partial', 'compat', null=True)
            if partial:
                sec_html.append(f'  <p class="note">{L["partial"]}{md(partial)}</p>')
        if unchanged:
            sec_html += ['', f'  <h2>{L["unchanged_h"]}</h2>']
            for ly in LAYERS + ['compat']:
                if ly in unchanged:
                    t = unchanged[ly] or ''
                    body = md(t) if ly == 'screen' and re.match(r'(현재 데이터로는 변경 없음|No change with the current data)', t) else f'{L["no_change"]} {md(t)}'
                    sec_html.append(f'  <p class="note">{L["layer"][ly]}: {body}</p>')
        un = ck.lst(d, 'unintended', '')
        if un:
            sec_html += ['', f'  <h2>{L["unintended_h"]}</h2>']
            sec_html += [f'  <p>{md(ck.text_v(x, join("unintended", i)))}</p>' for i, x in enumerate(un)]

        # header
        key = ck.text(d, 'key', '', null=True)
        lead = md(ck.text(d, 'lead', ''))
        repos = ck.lst(d, 'repos', '', lo=1)
        date = ck.text(d, 'date', '')
        if date and not re.fullmatch(r'\d{4}-\d{2}-\d{2}', date):
            ck.err('date', f'expected YYYY-MM-DD, got {date}')
        pills = ''.join(f'<li class="{"off" if ly in unchanged else "on"}">{L["layer"][ly]}</li>' for ly in LAYERS)
        # each repo's TO-BE commit, taken from the base table, so a reader can compare it with the PR's head at a glance
        heads = {}
        b = d.get('base')
        for r in (b.get('rows') if isinstance(b, dict) and isinstance(b.get('rows'), list) else []):
            if isinstance(r, list) and len(r) == 4 and r[0] == 'tobe' and isinstance(r[1], str) and isinstance(r[2], str):
                heads.setdefault(r[1], r[2])

        def repo_tag(r, i):
            name = ck.text_v(r, join('repos', i)) or ''
            h = heads.get(name)
            head = f' <a class="head" href="#base">TO-BE {commit(h)}</a>' if h else ''
            return f'    <span class="tag">{esc(name)}</span>{head}'
        out = ['<main>', f'  <h1>{md(ck.text(d, "title", ""))}</h1>',
               f'  <p class="lead">{esc(key) + " " if key else ""}{lead}</p>', '  <div class="meta">',
               *[repo_tag(r, i) for i, r in enumerate(repos)],
               f'    <span>{L["prs"](ck.int_(d, "prs", "", lo=0))}</span>', f'    <span>{esc(date or "")}</span>', '  </div>',
               '  <ul class="layers">', f'    {pills}', '  </ul>', '',
               f'  <section class="sum" aria-label="{L["sum_aria"]}">', '    <div class="card">', *card1, '    </div>',
               '    <div class="card">', f'      <h4>{L["uc_h"]}</h4>', *uc_card, '    </div>', *order_html,
               '  </section>', '', scope, '', *asks, '', *scen, '', *base, '', *chain, *sec_html, '</main>']
        return '\n'.join(out) + '\n'

    def asks(self, a):
        ck, L = self.ck, self.L
        a = ck.obj(a, 'asks', ['decide', 'read', 'check'])
        out = [f'  <section class="asks" aria-label="{L["asks_aria"]}">']

        def none_card(c, p):
            ck.obj(c, p, ['none'])
            return [f'      <ul><li>{L["none"]}{md(ck.text(c, "none", p))}</li></ul>']

        # decide
        c, p = a.get('decide'), 'asks.decide'
        body = []
        if isinstance(c, dict) and 'none' in c:
            body = none_card(c, p)
        else:
            ck.obj(c, p, ['items'])
            items = ck.lst(c, 'items', p, lo=1) if isinstance(c, dict) else []
            vals = []
            for i, it in enumerate(items):
                ip = join(join(p, 'items'), i)
                ck.obj(it, ip, ['text'], ['ev'])
                if isinstance(it, dict):
                    vals.append((md(ck.text(it, 'text', ip)), ck.text(it, 'ev', ip, null=True)))
            shown, rest = vals[:3], vals[3:]
            body = ['      <ul>', *[f'        <li>{t}</li>' for t, _ in shown], '      </ul>']
            fold = [f'        <li>{t}{" " + md(e) if e else ""}</li>' for t, e in rest]
            evs = [md(e) for _, e in shown if e]
            if evs:
                fold.append(f'        <li>{L["decide_ev"][len(shown)]}{", ".join(evs)}</li>')
            if fold:
                body += [f'      <details><summary>{L["decide_fold"](len(rest))}</summary><ul>', *fold, '      </ul></details>']
        out += ['    <div class="card" id="ask-decide">', f'      <h4>{L["decide_h"]}</h4>', *body, '    </div>']

        # read
        c, p = a.get('read'), 'asks.read'
        if isinstance(c, dict) and 'none' in c:
            body = none_card(c, p)
        else:
            ck.obj(c, p, ['size', 'files', 'tests'], ['premises'])
            sz = ck.obj(c.get('size') if isinstance(c, dict) else None, join(p, 'size'), ['files', 'add', 'del', 'new'], ['new_lines'])
            sp = join(p, 'size')
            nf, na_, nd, nn = (ck.int_(sz, k, sp, lo=0) for k in ('files', 'add', 'del', 'new'))
            nl = ck.int_(sz, 'new_lines', sp, null=True, lo=0)
            files = ck.lst(c, 'files', p, lo=1, hi=3) if isinstance(c, dict) else []
            lis = []
            for i, f in enumerate(files):
                fp = join(join(p, 'files'), i)
                ck.obj(f, fp, ['path', 'why'])
                if isinstance(f, dict):
                    lis.append(f'        <li>{code_or_md(ck.text(f, "path", fp))}: {md(ck.text(f, "why", fp))}</li>')
            prem = ck.lst(c, 'premises', p) if isinstance(c, dict) else []
            fold = [f'        <li>{md(ck.text_v(x, join(join(p, "premises"), i)))}</li>' for i, x in enumerate(prem)]
            if nl is not None:
                fold.append(f'        <li>{L["new_lines"](nn, nl)}</li>')
            tests = ck.text(c, 'tests', p) if isinstance(c, dict) else ''
            fold.append(f'        <li>{L["tests"]}{md(tests)}</li>')
            body = [f'      <p class="size">{L["size"](nf, na_, nd, nn)}</p>', '      <ul>', *lis, '      </ul>',
                    f'      <details><summary>{L["read_fold"]}</summary><ul>', *fold, '      </ul></details>']
        out += ['    <div class="card" id="ask-read">', f'      <h4>{L["read_h"]}</h4>', *body, '    </div>']

        # check
        c, p = a.get('check'), 'asks.check'
        if isinstance(c, dict) and 'none' in c:
            body = none_card(c, p)
        else:
            ck.obj(c, p, ['items', 'get', 'run', 'seed'])
            items = ck.lst(c, 'items', p, lo=1) if isinstance(c, dict) else []
            vals = [md(ck.text_v(x, join(join(p, 'items'), i))) for i, x in enumerate(items)]
            shown, rest = vals[:3], vals[3:]
            cc = c if isinstance(c, dict) else {}
            fold = [f'        <li>{L[k]}{md(ck.text(cc, k, p))}</li>' for k in ('get', 'run', 'seed')]
            fold += [f'        <li>{x}</li>' for x in rest]
            body = ['      <ul>', *[f'        <li>{x}</li>' for x in shown], '      </ul>',
                    f'      <details><summary>{L["check_fold"](len(rest))}</summary><ul>', *fold, '      </ul></details>']
        out += ['    <div class="card" id="ask-check">', f'      <h4>{L["check_h"]}</h4>', *body, '    </div>']
        out.append('  </section>')
        return out

    def scenarios(self, s):
        ck, L = self.ck, self.L
        s = ck.obj(s, 'scenarios', ['lead', 'items'])
        items = ck.lst(s, 'items', 'scenarios', lo=1)
        picks, secs = [], []
        self.screen_moved = False
        for n, it in enumerate(items, 1):
            p = join('scenarios.items', n - 1)
            sid = f's{n}'
            ck.obj(it, p, ['title', 'default', 'cells'], ['new', 'prs', 'commits', 'cutover', 'timeline', 'stages'])
            if not isinstance(it, dict):
                continue
            new = ck.text(it, 'new', p, null=True)
            title = md(ck.text(it, 'title', p))
            cells = ck.lst(it, 'cells', p, lo=6, hi=6)
            kinds = []
            for k, c in enumerate(cells[:6]):
                cp = join(join(p, 'cells'), k)
                ck.obj(c, cp, ['kind', 'blocks'], ['name', 'a', 'b', 'small', 'gist', 'src'])
                kinds.append(ck.enum(c, 'kind', cp, ['same', 'add', 'del', 'mod', 'na']) if isinstance(c, dict) else None)
            while len(kinds) < 6:
                kinds.append(None)
                cells = list(cells) + [{}]
            diff = [k in KD for k in kinds]
            if diff[3]:
                self.screen_moved = True
            ndiff = sum(diff)
            tally = L['new'] if new else L['tally'](ndiff)
            default = ck.int_(it, 'default', p, lo=1, hi=6)
            if ndiff and 1 <= default <= 6 and not diff[default - 1]:
                ck.err(join(p, 'default'), f'cell {default} did not change; point at a changed cell ({", ".join(str(i + 1) for i, x in enumerate(diff) if x)})')
            mini = ''.join('<i class="d"></i>' if x else '<i></i>' for x in diff)
            picks += [f'    <a class="pick" href="#{sid}"><small><span>{L["scn"](n)}</span><span>{tally}</span></small><strong>{title}</strong>',
                      f'      <span class="mini" aria-hidden="true">{mini}</span></a>']

            stages = ck.lst(it, 'stages', p)
            head = self.scn_head(it, p, sid, new)
            rail, panels = [], []
            for k, c in enumerate(cells[:6]):
                cp = join(join(p, 'cells'), k)
                kind = kinds[k]
                c = c if isinstance(c, dict) else {}
                nm = md(ck.text(c, 'name', cp, null=True)) or L['cells'][k]
                sk = L['sk'][k]
                st = k + 1
                if kind in KD:
                    for need in (('b', 'gist') if new else ('a', 'b', 'gist')):
                        if c.get(need) is None:
                            ck.err(join(cp, need), f'required on a changed cell (kind {kind})')
                    b = md(ck.text(c, 'b', cp))
                    pa = ''
                    if not new:
                        a = ck.text(c, 'a', cp)
                        pa = f'<span class="pill a hatch"><em>{md(a)}</em></span>'
                        self.chip(a, join(cp, 'a'))
                    self.chip(c.get('b'), join(cp, 'b'))
                    rail.append(f'        <a class="step diff" href="#{sid}-p{st}" data-step="{st}"><span class="sh"><b>{st}</b><span class="nm">{nm}<span class="sk">{sk}</span></span>'
                                f'<i class="kd {kind}" aria-hidden="true">{KD[kind]}</i></span>{pa}<span class="pill b"><em>{b}</em></span></a>')
                    gist = md(ck.text(c, 'gist', cp))
                else:
                    chip = L['na'] if kind == 'na' else L['same']
                    rail.append(f'        <a class="step" href="#{sid}-p{st}" data-step="{st}"><span class="sh"><b>{st}</b><span class="nm">{nm}<span class="sk">{sk}</span></span></span>'
                                f'<span class="pill m"><em>{chip}</em></span></a>')
                    gist = md(ck.text(c, 'gist', cp, null=True)) or chip
                small = ck.text(c, 'small', cp, null=True)
                sm = f' <small>{md(small)}</small>' if small else ''
                stcls = 'st d' if kind in KD else 'st'
                blk = self.blocks(c.get('blocks', []), join(cp, 'blocks'), ctx=kind)
                if kind in ('same', 'na'):
                    bl = c.get('blocks')
                    ok = isinstance(bl, list) and 1 <= len(bl) <= 2 and all(isinstance(x, dict) for x in bl) \
                        and bl[0].get('type') == 'same' and (len(bl) == 1 or bl[1].get('type') == 'missing')
                    if not ok:
                        ck.err(join(cp, 'blocks'), f'a {kind} cell has one block of type same, optionally followed by one of type missing')
                src = ck.text(c, 'src', cp, null=True)
                srcl = []
                if src or (k == 3 and stages and kind in KD):
                    pre = L['see_stage'](f'{sid}-stage') if (k == 3 and stages) else ''
                    srcl = [f'        <p class="src">{pre}{L["src"] + md(src) if src else ""}</p>']
                panels += ['', f'      <article class="panel" id="{sid}-p{st}" data-step="{st}">',
                           f'        <h4 class="p-head"><b>{st}</b>{nm} <span class="sk">{sk}</span>{sm}<span class="{stcls}">{gist}</span></h4>',
                           *['        ' + x for x in blk], *srcl, '      </article>']
            stage_html = []
            for k, stg in enumerate(stages, 1):
                stage_html += [''] + ['    ' + x for x in self.stage(stg, join(join(p, 'stages'), k - 1), sid, k=k)]
            secs += ['', f'  <section class="scn" id="{sid}" data-default="{default}">', '    <div class="scn-head">',
                     f'      <span class="scn-no">{L["scn"](n)}</span>', f'      <h3>{title}</h3>', f'      <span class="tally">{tally}</span>',
                     '    </div>', *head, '', '    <div class="railwrap">',
                     '      <div class="lanes" aria-hidden="true"><span class="a">AS-IS</span><span class="b">TO-BE</span></div>',
                     '      <div class="rail">', *rail, '      </div>', '    </div>', '    <div class="rail-foot nojs-hide">',
                     f'      <span>{L["rail_foot"]}</span>', f'      <button class="btn" type="button" data-all aria-pressed="false">{L["all"]}</button>',
                     '    </div>', '', '    <div class="panels">', *panels[1:], '    </div>', *stage_html, '  </section>']
        lg = L['legend']
        return [f'  <h2>{L["scn_h"]}</h2>', f'  <p class="lead">{md(ck.text(s, "lead", "scenarios"))}</p>',
                f'  <nav class="picks" aria-label="{L["picks_aria"]}">', *picks, '  </nav>', '  <p class="legend">',
                f'    <span><i class="lt a">AS-IS</i>{lg[0]}</span>', f'    <span><i class="lt b">TO-BE</i>{lg[1]}</span>',
                f'    <span>{lg[2]}</span>', '  </p>', *secs[1:]] if secs else \
               [f'  <h2>{L["scn_h"]}</h2>', f'  <p class="lead">{md(ck.text(s, "lead", "scenarios"))}</p>']

    def chip(self, v, path):
        if isinstance(v, str):
            shown = re.sub(r'<[^>]+>', '', md(v))
            if len(html.unescape(shown)) > self.L['chip_max']:
                self.ck.err(path, f'chip 「{v}」 is {len(html.unescape(shown))} characters; keep it to {self.L["chip_max"]} (about ten)')

    def scn_head(self, it, p, sid, new):
        ck, L = self.ck, self.L
        rows = []
        if new:
            rows.append(f'      <div class="ml"><b>{L["new"]}</b><p class="new">{L["new_ml"]}{md(new)}</p></div>')
        prs = ck.lst(it, 'prs', p)
        cm = it.get('commits')
        if prs or cm is not None:
            inner = []
            if prs:
                lis = []
                for i, r in enumerate(prs, 1):
                    rp = join(join(p, 'prs'), i - 1)
                    ck.obj(r, rp, ['repo', 'n', 'title', 'time'])
                    if isinstance(r, dict):
                        lis.append(f'          <li><b>{i}</b><span><small>{esc(ck.text(r, "repo", rp))} #{ck.int_(r, "n", rp, lo=1)}</small>'
                                   f'{md(ck.text(r, "title", rp))}</span><time>{md(ck.text(r, "time", rp))}</time></li>')
                inner += ['        <ol class="prs">', *lis, '        </ol>']
            if cm is not None:
                cp = join(p, 'commits')
                ck.obj(cm, cp, ['repo', 'base', 'head'])
                if isinstance(cm, dict):
                    inner.append(f'        <p class="commits">{esc(L["commits"](ck.text(cm, "repo", cp)))}<i class="lt a">AS-IS</i> {commit(ck.text(cm, "base", cp))}'
                                 f'<i class="arr" role="img" aria-label="{L["from"]}"></i><i class="lt b">TO-BE</i> {commit(ck.text(cm, "head", cp))}</p>')
            rows += [f'      <div class="ml"><b>{L["change_req"]}</b><div>', *inner, '      </div></div>']
        cut = it.get('cutover')
        tl = it.get('timeline')
        if cut is not None:
            cp = join(p, 'cutover')
            ck.obj(cut, cp, ['text'], ['warned'])
            cut = cut if isinstance(cut, dict) else {}
            warned = ck.bool_(cut, 'warned', cp)
            inner = [f'        <p>{md(ck.text(cut, "text", cp))}</p>']
            if tl is not None:
                inner += self.timeline(tl, join(p, 'timeline'))
            rows += [f'      <div class="ml cutover{" warned" if warned else ""}"><b>{L["cutover"]}</b><div>', *inner, '      </div></div>']
        elif tl is not None:
            ck.err(join(p, 'timeline'), 'a timeline goes inside the cutover row; set cutover too')
        if not rows:
            return [f'    <span id="{sid}-p7"></span>']
        return [f'    <div class="scn-meta" id="{sid}-p7">', *rows, '    </div>']

    def timeline(self, tl, p):
        ck, L = self.ck, self.L
        ck.obj(tl, p, ['cols', 'repos', 'gates'], ['label'])
        if not isinstance(tl, dict):
            return []
        cols = ck.lst(tl, 'cols', p, lo=2)
        repos = ck.lst(tl, 'repos', p, lo=2)
        gates = ck.lst(tl, 'gates', p, lo=1)
        gcls = {}
        lis = []
        for i, g in enumerate(gates):
            gp = join(join(p, 'gates'), i)
            ck.obj(g, gp, ['col', 'hard'], ['text'])
            if not isinstance(g, dict):
                continue
            col = ck.int_(g, 'col', gp, lo=2, hi=max(2, len(cols)))
            hard = ck.bool_(g, 'hard', gp)
            gcls[col] = 'g1' if hard else 'g2'
            txt = ck.text(g, 'text', gp, null=True)
            lab = L['gate_hard'] if hard else L['gate_soft']
            lis.append(f'          <li><i{"" if hard else " class=" + chr(34) + "s" + chr(34)} aria-hidden="true"></i><span>{lab}{" " + md(txt) if txt else ""}</span></li>')

        def g(col, base):
            return f'{base} {gcls[col]}' if col in gcls else base
        out = [f'        <div class="tl" style="--cols:{len(cols)}" role="img" aria-label="{esc(L["tl_aria"] + (ck.text(tl, "label", p) or ""), True)}">',
               '          <div class="hd"></div>']
        out.append('          ' + ''.join(f'<div class="{g(i, "hd")}"><b>{i}</b>{md(ck.text_v(t, join(join(p, "cols"), i - 1)))}</div>' for i, t in enumerate(cols, 1)))
        for i, r in enumerate(repos):
            rp = join(join(p, 'repos'), i)
            ck.obj(r, rp, ['name', 'cells'], ['role'])
            if not isinstance(r, dict):
                continue
            role = ck.text(r, 'role', rp, null=True)
            name = esc(ck.text(r, 'name', rp))
            out.append(f'          <div class="rp"><span>{name}<small>{md(role)}</small></span></div>' if role else f'          <div class="rp">{name}</div>')
            cells = ck.lst(r, 'cells', rp, lo=len(cols), hi=len(cols))
            cs = []
            for j, c in enumerate(cells, 1):
                if c is not None and (not isinstance(c, int) or isinstance(c, bool)):
                    ck.err(join(join(rp, 'cells'), j - 1), f'expected a PR number or null, got {kind_of(c)}')
                    c = None
                cs.append(f'<div class="{g(j, "c")}">{f"<span class={chr(34)}pr{chr(34)}>#{c}</span>" if c is not None else ""}</div>')
            out.append('          ' + ''.join(cs))
        out.append('        </div>')
        out += ['        <ul class="gates">', *lis, '        </ul>']
        return out

    def base_table(self, b):
        ck, L = self.ck, self.L
        ck.obj(b, 'base', ['rows'], ['runs', 'note'])
        if not isinstance(b, dict):
            return []
        rows = []
        for i, r in enumerate(ck.lst(b, 'rows', 'base', lo=2)):
            p = join('base.rows', i)
            if not isinstance(r, list) or len(r) != 4:
                ck.err(p, 'expected [kind, repo, commit, note]')
                continue
            kind = ck.text_v(r[0], join(p, 0))
            kl = esc(L['base_kind'][kind]) if kind in L['base_kind'] else md(kind)
            rows.append(f'      <tr><td>{kl}</td><td>{md(ck.text_v(r[1], join(p, 1)))}</td><td>{commit(ck.text_v(r[2], join(p, 2)))}</td>'
                        f'<td>{md(ck.text_v(r[3], join(p, 3)))}</td></tr>')
        h = ''.join(f'<th>{x}</th>' for x in L['base_head'])
        out = [f'  <h3 id="base">{L["base_h"]}</h3>', '  <table class="ft">', f'    <thead><tr>{h}</tr></thead>', '    <tbody>', *rows,
               '    </tbody>', '  </table>']
        runs = ck.lst(b, 'runs', 'base')
        if len(runs) == 1:
            ck.err('base.runs', 'expected none or two or more runs, got 1')
        if runs:
            rr = []
            for i, r in enumerate(runs):
                p = join('base.runs', i)
                if not isinstance(r, list) or len(r) != 4:
                    ck.err(p, 'expected [n, commit, what, result]')
                    continue
                n = r[0] if isinstance(r[0], int) and not isinstance(r[0], bool) else None
                if isinstance(r[0], str) and r[0].strip().isdigit():
                    n = int(r[0])
                if n is None:
                    ck.err(join(p, 0), f'expected the run number (1, or "1"), got {kind_of(r[0])}')
                rr.append(f'      <tr><td>{n}</td><td>{commit(ck.text_v(r[1], join(p, 1)))}</td><td>{md(ck.text_v(r[2], join(p, 2)))}</td>'
                          f'<td>{md(ck.text_v(r[3], join(p, 3)))}</td></tr>')
            h = ''.join(f'<th>{x}</th>' for x in L['heads']['runs'])
            out += ['  <table class="ft">', f'    <thead><tr>{h}</tr></thead>', '    <tbody>', *rr, '    </tbody>', '  </table>']
        note = ck.text(b, 'note', 'base', null=True)
        if note:
            out.append(f'  <p class="note">{md(note)}</p>')
        return out

    def chain(self, c):
        ck, L = self.ck, self.L
        ck.obj(c, 'chain', ['lead', 'branches'])
        if not isinstance(c, dict):
            return []
        out = [f'  <h2>{L["chain_h"]}</h2>', f'  <p class="lead">{md(ck.text(c, "lead", "chain"))}</p>']
        brs = ck.lst(c, 'branches', 'chain', lo=1, hi=3)
        focal = 0
        for i, br in enumerate(brs):
            p = join('chain.branches', i)
            ck.obj(br, p, ['nodes'], ['label'])
            if not isinstance(br, dict):
                continue
            label = ck.text(br, 'label', p, null=True)
            if len(brs) > 1 and not label:
                ck.err(join(p, 'label'), 'required with two or more branches')
            if len(brs) == 1 and label:
                ck.err(join(p, 'label'), 'expected null with one branch')
            if label:
                out.append(f'  <p class="src">{L["branch"](i + 1)}{md(label)}</p>')
            lis = []
            for j, nd in enumerate(ck.lst(br, 'nodes', p, lo=1, hi=7)):
                np_ = join(join(p, 'nodes'), j)
                ck.obj(nd, np_, ['layer', 'claim'], ['where', 'ev', 'mark', 'focal', 'cross'])
                if not isinstance(nd, dict):
                    continue
                mark = ck.enum(nd, 'mark', np_, list(KD), null=True)
                fc, cr = ck.bool_(nd, 'focal', np_), ck.bool_(nd, 'cross', np_)
                focal += fc
                cls = ' '.join(x for x, on in (('focal', fc), ('cross', cr)) if on)
                where = ck.text(nd, 'where', np_, null=True)
                evs = nd.get('ev') or []
                if not isinstance(evs, list):
                    ck.err(join(np_, 'ev'), f'expected a list of file:line, got {kind_of(evs)}')
                    evs = []
                claim = ck.text(nd, 'claim', np_)
                if fc and not evs:
                    # A focal result (what the user can now do) has no file:line; like the template, it carries no marker
                    mark = None
                if mark and not evs and not re.search(r'추정:|\b(Assumed|Estimated?):', claim or ''):
                    ck.err(join(np_, 'ev'), 'a node with a change mark needs evidence (or 추정: / Assumed: in its claim); a focal result node is exempt')
                kd = f'<i class="kd {mark}" aria-hidden="true">{KD[mark]}</i>' if mark else ''
                wh = f'<span class="where">{md(where)}</span>' if where else ''
                ev = ''.join(f'<span class="ev">{code_or_md(ck.text_v(e, join(join(np_, "ev"), k)))}</span>' for k, e in enumerate(evs))
                lis.append(f'    <li{f" class={chr(34)}{cls}{chr(34)}" if cls else ""}><b>{md(ck.text(nd, "layer", np_))}</b><span><span class="claim">{kd}{md(claim)}{wh}</span>{ev}</span></li>')
            out += ['  <ol class="chain">', *lis, '  </ol>']
        if focal not in (1, 2):
            ck.err('chain.branches', f'{focal} nodes have focal: true over the whole path; mark one or two')
        return out


def load_lint():
    spec = importlib.util.spec_from_file_location('structure_lint', os.path.join(HERE, 'structure_lint.py'))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


INCLUDE = re.compile(r'<!--\s*include:\s*(.+?)\s*-->')


def fill_counts(body, lang, base):
    """Counts 추정:, 확인하지 못함, 실물 없음 the way structure_lint.py does, over the body with its includes pulled in."""
    lint = load_lint()

    def pull(m):
        path = os.path.join(base, m.group(1))
        try:
            with open(path, encoding='utf-8') as f:
                return f.read()
        except OSError:
            return ''
    full = INCLUDE.sub(pull, body)
    dom = lint.Dom()
    dom.feed(f'<html lang="{lang}"><body>{full}</body></html>')
    dom.close()
    scope = lint.q1(dom.root, 'p', 'scope')
    counts = lint.count_blocks(dom.root, lint.LANG[lang], {scope} if scope is not None else set())
    for k in ('est', 'unv', 'na'):
        body = body.replace(f'\x00{k}\x00', str(counts[k]), 1)
    return body


def render_file(path):
    """Returns (body, doc). Prints every error and exits 2 when doc.json does not fit the shape."""
    try:
        with open(path, encoding='utf-8') as f:
            doc = json.load(f)
    except OSError as e:
        sys.stderr.write(f'render.py: cannot read {path}: {e.strerror}\n')
        raise SystemExit(2)
    except json.JSONDecodeError as e:
        sys.stderr.write(f'render.py: {path} is not valid JSON: {e}\n')
        raise SystemExit(2)
    base = os.path.dirname(os.path.abspath(path))
    r = Renderer(doc, base)
    try:
        body = r.render()
    except Exception as e:  # a shape the checks did not foresee; the errors found so far say where
        r.ck.err('(render)', f'stopped at {type(e).__name__}: {e}')
        body = None
    if r.ck.errors or body is None:
        sys.stderr.write(f'render.py: {path} does not fit references/doc-json.md ({len(r.ck.errors)} error(s))\n')
        for e in r.ck.errors:
            sys.stderr.write(f'  {e}\n')
        raise SystemExit(2)
    return fill_counts(body, doc['lang'], base), doc


def main(argv):
    args, out = [], None
    i = 0
    while i < len(argv):
        if argv[i] == '--out' and i + 1 < len(argv):
            out = argv[i + 1]
            i += 2
        else:
            args.append(argv[i])
            i += 1
    if len(args) != 1:
        sys.stderr.write('usage: render.py doc.json [--out body.html]\n')
        return 2
    body, _ = render_file(args[0])
    if out:
        with open(out, 'w', encoding='utf-8') as f:
            f.write(body)
    else:
        sys.stdout.write(body)
    return 0


if __name__ == '__main__':
    if {'-h', '--help'} & set(sys.argv[1:]):
        print(__doc__.strip())
        raise SystemExit(0)
    sys.exit(main(sys.argv[1:]))
