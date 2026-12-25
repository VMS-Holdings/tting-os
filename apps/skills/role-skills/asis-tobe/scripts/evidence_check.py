#!/usr/bin/env python3
"""Check mechanically that the evidence references in a finished document resolve in the real repositories. Catches paths that do not exist, line numbers past the end of a file, and commits that do not exist.

    python3 -I evidence_check.py <doc.html> [--repo PATH[@TOBE[..ASIS]]] [--repo ...]

    --repo ~/src/server@WORKTREE..8243b68 --repo ~/src/app@a1b2c3d..9f8e7d6

PATH is a git repo. TOBE is a commit-ish, or WORKTREE (the default) for the files on disk, which covers uncommitted work. ASIS is the base commit-ish; without it an AS-IS reference is reported as unchecked, not as an error. The separator is the last `@` in the argument (only when what follows contains no `/`) and the first `..` after it, so a path may contain `..` or `@` in the middle of a directory name, but a commit-ish may not contain `@` or `..`. Give --repo once per repo of a multi-repo change. With no --repo the script only lists the references it found and exits.

What it extracts, from `<code>` elements:
- file references: `path/to/file.ext`, optionally `:N` or `:N-M`. A bare `:N` code in the same parent element right after a file reference inherits that file. Skipped: a bare name without `/` or a line number that resolves nowhere (a tool or script name such as diff_boxes.py; it is not counted in `refs`, except with no --repo, where nothing is resolved and it is listed), URLs, text with a space, MIME types, routes that start with `/` and have no source extension (/api/..., /v1/...), and anything that is not a path with a `/` or a known source extension
- shas: 7 to 40 hex characters with at least one digit and one letter a-f (so 1500000 is not a sha). Skipped: codes inside line diffs (`.dv`) and codes in a block that mentions sha256 (a file digest is not a commit)
A reference is AS-IS when the text right before the `<code>` ends with AS-IS, when an enclosing element has class `a` (`.side.a`, `.frame.a`), or when it sits in a table column whose header starts with AS-IS. Everything else is TO-BE. A bare `:N` inherits the side of the file it follows.

What it finds:
- missing-file: the path exists at the expected side in none of the repos (TO-BE ref or the disk; AS-IS commit)
- line-range: the file exists but has fewer lines than N (or M), or the range is empty or reversed
- asis-only: a reference not marked AS-IS that resolves only at the AS-IS commit (the file was removed or renamed; the document should label it AS-IS)
- unknown-sha: a sha that is a commit in none of the repos (a hex value right after md5, sha1, sha256, checksum, 체크섬, or 해시 is taken for a checksum and skipped)
- unchecked: an AS-IS reference when no repo was given an ASIS commit (informational)
- bad-path: a path with a `..` segment or starting with `/` or `-` plus a source extension; it is never given to git or the disk

What it cannot do: tell whether the line supports the claim. A reference that resolves can still point at the wrong line. A person reads that.

Output: one line per finding, `kind | html line | reference | detail`. The last line is a JSON of counts per kind plus `refs`, the number of references extracted. With no --repo, every extracted reference is listed as `ref | html line | reference | AS-IS or TO-BE`.
Exit code: 0, or 2 when the document cannot be read, a --repo is not a git repo, or a given commit does not resolve. Findings do not change the exit code.
Git is run with a list argv, never through a shell. Paths come from an untrusted document.
Dependencies: standard library only, plus the git binary.
"""
import html
import json
import os
import re
import subprocess
import sys
from html.parser import HTMLParser

EXTS = {'rs', 'py', 'js', 'jsx', 'ts', 'tsx', 'mjs', 'cjs', 'html', 'css', 'scss', 'sql', 'toml', 'json', 'yml', 'yaml', 'md',
        'kt', 'kts', 'java', 'swift', 'go', 'rb', 'sh', 'c', 'cc', 'cpp', 'h', 'hpp', 'cs', 'dart', 'vue', 'svelte', 'php',
        'xml', 'gradle', 'proto', 'graphql', 'tf', 'lock', 'env', 'ini', 'cfg', 'txt', 'plist', 'storyboard', 'xib'}
MIME_PREFIXES = ('application/', 'text/', 'image/', 'audio/', 'video/', 'multipart/', 'font/')
BLOCK_TAGS = {'li', 'p', 'td', 'th', 'tr', 'div', 'section', 'h1', 'h2', 'h3', 'h4', 'summary', 'dd', 'dt', 'ul', 'ol', 'table'}
VOID_TAGS = {'br', 'img', 'input', 'meta', 'link', 'hr', 'col', 'source', 'wbr', 'area', 'base', 'embed', 'track'}
REF_RX = re.compile(r'^([A-Za-z0-9_.@+~/-]+?)(?::(\d+)(?:-(\d+))?)?$')
BARE_RX = re.compile(r'^:(\d+)(?:-(\d+))?$')
SHA_RX = re.compile(r'^[0-9a-f]{7,40}$')


class Refs(HTMLParser):
    """Collects every <code> reference with its HTML line, side (AS-IS or not), and the file a bare :N inherits."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.refs = []      # dicts: kind file|sha, text, line, asis, path, n, m
        self.stack = []     # open non-void elements: {'tag', 'cls', 'last': (path, asis) or None}
        self.tables = []    # {'hdr': [..], 'col': int, 'in_th': bool}
        self.since = ''     # text since the last code element or block start
        self.block = ''     # text since the block start
        self.code = None

    def top_asis_class(self):
        return any('a' in e['cls'] for e in self.stack)

    def in_dv(self):
        return any('dv' in e['cls'] for e in self.stack)

    def handle_starttag(self, tag, attrs):
        line = self.getpos()[0]
        cls = set((dict(attrs).get('class') or '').split())
        span = colspan(attrs)
        if tag in BLOCK_TAGS:
            self.since = self.block = ''
        if tag == 'table':
            self.tables.append({'hdr': [], 'col': 0, 'in_th': False})
        if tag == 'tr' and self.tables:
            self.tables[-1]['col'] = 0
        if tag in ('th', 'td') and self.tables:
            self.tables[-1]['in_th'] = tag == 'th'
            if tag == 'th':
                self.tables[-1]['hdr'].extend([''] * span)
                self.tables[-1]['span'] = span
        if tag in VOID_TAGS:
            return
        parent = self.stack[-1] if self.stack else None
        self.stack.append({'tag': tag, 'cls': cls, 'last': None, 'line': line, 'col': self.tables[-1]['col'] if self.tables else None,
                           'span': span,
                           'parent': parent})
        if tag == 'code':
            self.code = {'line': line, 'text': '', 'prior': self.since, 'block': self.block, 'parent': parent,
                         'asis': self.top_asis_class() or self.in_asis_column(), 'dv': self.in_dv()}

    def in_asis_column(self):
        if not self.tables:
            return False
        t = self.tables[-1]
        cell = next((e for e in reversed(self.stack) if e['tag'] == 'td'), None)
        if cell is None or cell['col'] is None or cell['col'] >= len(t['hdr']):
            return False
        return t['hdr'][cell['col']].strip().upper().startswith('AS-IS')

    def handle_endtag(self, tag):
        if tag == 'code' and self.code is not None:
            self.finish_code()
        if tag in ('th', 'td') and self.tables:
            cell = next((e for e in reversed(self.stack) if e['tag'] == tag), None)
            self.tables[-1]['col'] += cell['span'] if cell else 1
            self.tables[-1]['in_th'] = False
        if tag == 'table' and self.tables:
            self.tables.pop()
        while self.stack:
            if self.stack.pop()['tag'] == tag:
                break

    def handle_data(self, data):
        if self.code is not None:
            self.code['text'] += data
            return
        if self.tables and self.tables[-1]['in_th'] and self.tables[-1]['hdr']:
            for i in range(1, self.tables[-1]['span'] + 1):
                self.tables[-1]['hdr'][-i] += data
        self.since += data
        self.block += data

    def finish_code(self):
        c, self.code = self.code, None
        text = html.unescape(c['text']).strip()
        self.since = ''
        if c['dv'] or not text:
            return
        asis = c['asis'] or bool(re.search(r'AS-IS[\s:,.—-]*$', c['prior'], re.I))
        parent = c['parent']
        m = BARE_RX.match(text)
        if m and parent is not None and parent['last']:
            path, p_asis = parent['last']
            self.refs.append({'kind': 'file', 'text': text, 'line': c['line'], 'asis': p_asis, 'path': path,
                              'n': int(m.group(1)), 'm': int(m.group(2)) if m.group(2) else None})
            return
        # A checksum is hex too: skip a value the text just before names as one (md5 fbaa536a, 체크섬 …)
        checksum = re.search(r'(md5|sha1|sha256|checksum|체크섬|해시)\W{0,3}$', c['prior'][-24:], re.I)
        if SHA_RX.match(text) and re.search(r'\d', text) and re.search('[a-f]', text) and 'sha256' not in c['block'].lower() and not checksum:
            self.refs.append({'kind': 'sha', 'text': text, 'line': c['line'], 'asis': asis})
            return
        ref = parse_file_ref(text)
        if ref:
            path, n, mm = ref
            self.refs.append({'kind': 'file', 'text': text, 'line': c['line'], 'asis': asis, 'path': path, 'n': n, 'm': mm})
            if parent is not None:
                parent['last'] = (path, asis)


def colspan(attrs):
    v = dict(attrs).get('colspan') or '1'
    return int(v) if v.isdigit() and 0 < int(v) <= 100 else 1


def parse_file_ref(text):
    """Return (path, n, m) when the code text is a file reference, otherwise None."""
    if ' ' in text or '://' in text or text.startswith(MIME_PREFIXES):
        return None
    m = REF_RX.match(text)
    if not m:
        return None
    path, n, mm = m.group(1), m.group(2), m.group(3)
    base = path.rstrip('/').rsplit('/', 1)[-1]
    ext = base.rsplit('.', 1)[-1].lower() if '.' in base.strip('.') else ''
    has_ext = ext in EXTS
    if '/' not in path and not has_ext:
        return None
    if path.startswith('/') and not has_ext:
        return None    # a route such as /api/lists or /v1/todos
    if path.endswith('/'):
        return None
    return path, int(n) if n else None, int(mm) if mm else None


def bad_path(path):
    return path.startswith(('/', '-')) or '..' in path.split('/') or '\x00' in path


class Repo:
    def __init__(self, path, tobe, asis):
        self.path, self.tobe, self.asis = path, tobe, asis
        self.cache = {}

    def git(self, *args):
        return subprocess.run(['git', '-C', self.path, *args], capture_output=True)

    def lines(self, side, path):
        """Line count of the file at the side ('tobe' or 'asis'), or None if it is not a file there."""
        key = (side, path)
        if key in self.cache:
            return self.cache[key]
        ref = self.tobe if side == 'tobe' else self.asis
        result = None
        if ref is None:
            result = None
        elif ref == 'WORKTREE':
            full = os.path.join(self.path, path)
            if os.path.isfile(full):
                with open(full, 'rb') as f:
                    result = count_lines(f.read())
        else:
            r = self.git('show', f'{ref}:{path}')
            if r.returncode == 0:
                result = count_lines(r.stdout)
        self.cache[key] = result
        return result

    def has_tree(self, side, path):
        """A directory reference such as src/web exists at the side."""
        ref = self.tobe if side == 'tobe' else self.asis
        if ref is None:
            return False
        if ref == 'WORKTREE':
            return os.path.isdir(os.path.join(self.path, path))
        r = self.git('cat-file', '-t', f'{ref}:{path}')
        return r.returncode == 0 and r.stdout.strip() == b'tree'

    def has_commit(self, sha):
        return self.git('cat-file', '-e', f'{sha}^{{commit}}').returncode == 0


def count_lines(data):
    return data.count(b'\n') + (1 if data and not data.endswith(b'\n') else 0)


def parse_repo(arg):
    path, tobe, asis = arg, 'WORKTREE', None
    if '@' in arg:
        head, tail = arg.rsplit('@', 1)
        if '/' not in tail:
            path = head
            tobe, _, asis = tail.partition('..')
            tobe, asis = tobe or 'WORKTREE', asis or None
    path = os.path.expanduser(path)
    for ref in (tobe, asis):
        if ref and ref.startswith('-'):
            raise SystemExit(f'a commit-ish may not start with "-": {ref}')
    r = subprocess.run(['git', '-C', path, 'rev-parse', '--git-dir'], capture_output=True)
    if r.returncode != 0:
        raise SystemExit(f'not a git repo: {path}')
    repo = Repo(path, tobe, asis)
    for ref in (tobe, asis):
        if ref and ref != 'WORKTREE' and repo.git('rev-parse', '--verify', '--quiet', f'{ref}^{{commit}}').returncode != 0:
            raise SystemExit(f'commit-ish does not resolve in {path}: {ref}')
    return repo


def check(ref, repos):
    """Return (kind, detail) findings for one file reference."""
    path, n, m = ref['path'], ref['n'], ref['m']
    if bad_path(path):
        return [('bad-path', 'rejected: a path may not contain "..", start with "/" or "-"')]
    side = 'asis' if ref['asis'] else 'tobe'
    if side == 'asis' and not any(r.asis for r in repos):
        return [('unchecked', 'AS-IS reference and no ASIS commit was given')]
    found = [(r, r.lines(side, path)) for r in repos]
    found = [(r, c) for r, c in found if c is not None]
    if not found:
        if any(r.has_tree(side, path) for r in repos):
            return [] if n is None else [('line-range', 'a directory has no lines')]
        if side == 'asis' and any(r.asis is None for r in repos):
            return [('unchecked', 'not found in the repos that have an ASIS commit; the others have none')]
        if side == 'tobe' and any(r.lines('asis', path) is not None for r in repos):
            return [('asis-only', 'exists only at the AS-IS commit; label it AS-IS or point to the new path')]
        where = 'AS-IS commit' if side == 'asis' else 'TO-BE side'
        return [('missing-file', f'not in any repo at the {where}')]
    if n is None:
        return []
    top = m if m is not None else n
    if m is not None and m < n or n < 1:
        return [('line-range', f'empty or reversed range {n}-{m}' if m is not None else 'line numbers start at 1')]
    if any(c >= top for _, c in found):
        return []
    return [('line-range', f'the file has {max(c for _, c in found)} lines, the reference goes to {top}')]


def main(argv):
    doc, specs = None, []
    it = iter(argv)
    for a in it:
        if a == '--repo':
            try:
                specs.append(next(it))
            except StopIteration:
                raise SystemExit(__doc__)
        elif doc is None:
            doc = a
        else:
            raise SystemExit(__doc__)
    if doc is None:
        raise SystemExit(__doc__)
    try:
        with open(doc, encoding='utf-8') as f:
            source = f.read()
    except (OSError, UnicodeDecodeError) as e:
        print(f'cannot read {doc}: {e}', file=sys.stderr)
        return 2
    try:
        repos = [parse_repo(s) for s in specs]
    except SystemExit as e:
        print(e, file=sys.stderr)
        return 2
    parser = Refs()
    parser.feed(source)
    parser.close()
    out, counts = [], {'refs': len(parser.refs)}

    def hit(kind, ref, detail):
        counts[kind] = counts.get(kind, 0) + 1
        out.append(f'{kind} | line {ref["line"]} | {ref["text"]} | {detail}')

    for r in parser.refs:
        shown = dict(r, text=r['text'] if r['kind'] == 'sha' or not r['text'].startswith(':') else f'{r["text"]} ({r["path"]})')
        if not repos:
            out.append(f'ref | line {r["line"]} | {shown["text"]} | {"AS-IS" if r["asis"] else "TO-BE"}')
            continue
        if r['kind'] == 'sha':
            if not any(repo.has_commit(r['text']) for repo in repos):
                hit('unknown-sha', shown, 'not a commit in any repo')
            continue
        findings = check(r, repos)
        if r['n'] is None and '/' not in r['path'] and [k for k, _ in findings] == ['missing-file']:
            counts['refs'] -= 1    # a bare tool or script name such as diff_boxes.py, not a file reference
            continue
        for kind, detail in findings:
            hit(kind, shown, detail)
    print('\n'.join(out))
    print(json.dumps(counts, ensure_ascii=False))
    return 0


if __name__ == '__main__':
    if {'-h', '--help'} & set(sys.argv[1:]):
        print(__doc__.strip())
        raise SystemExit(0)
    sys.exit(main(sys.argv[1:]))
