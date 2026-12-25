#!/usr/bin/env python3
"""Builds the finished document: renders doc.json (or takes the body you filled) and puts it inside the shell (styles and
scripts), as one self-contained HTML file.

    python3 -I build.py doc.json --out DOC.html [--title "..."] [--shell shell.html]
    python3 -I build.py BODY.html --out DOC.html [--lang ko|en] [--title "..."] [--key ISSUE-123] [--shell shell.html]

doc.json holds the document's facts in the shape of references/doc-json.md. render.py (next to this script) checks it and
writes the <main> ... </main> body; a file that does not fit is refused with every error named by its JSON path (exit 2).
--lang and --key default to the file's `lang` and `key`. The steps below then run on that body, with doc.json's folder as
the folder of the body.

doc.json is the normal input. BODY.html is the legacy and rebuild path: a hand-filled copy of references/template.html from
before doc.json, or a finished document (below). Only its <main> ... </main> is used. You never read or copy the styles and
scripts: they live in references/shell.html and this script adds them.

What it does, in this order:
1. Includes. A line `<!-- include: NAME -->` is replaced by the content of the file NAME, looked up next to the input
   (a file in that folder or below it; a path that leaves the folder is an error). In doc.json that line is a block of type include.
   Save the output of code_diff.py and erd.py to files and include them; do not paste script output into the body.
   A missing file is an error: either produce it or delete the include line.
2. Comments. Every other HTML comment in <main> is removed. The template's comments are instructions; leave them in the body
   while you work, they do not reach the document.
3. Images. <img src="..."> pointing at a local file (relative to the input, absolute, or file://) is replaced by its content
   as a data URI, so the one file can be shared as it is. http(s) and data: sources are left alone. A missing file is an error:
   no image of the document may still point at the disk.
4. Shell. The result goes into the shell with the language and the title. --lang defaults to doc.json's lang, or the lang of
   BODY.html if it is a whole document, else ko. --title defaults to the text of the first <h1>; --key puts an issue key before it.

BODY.html may also be a finished document from an earlier build: its <main> is taken and wrapped in the current shell.
That is how an old document gets the current styles and scripts without being written again.

Prints one JSON line: includes, comments (removed), images (inlined), placeholders (`{{` still in the body you wrote, before
includes; a finished body has 0), big (images over 1.5 MB: capture at a smaller viewport or scale), bytes, out.
Run the gates (structure_lint.py, text_lint.py, render_check.mjs) on DOC.html, fix doc.json (or BODY.html), and build again.
Standard library only.
"""
import base64
import html
import importlib.util
import json
import mimetypes
import os
import re
import sys
from urllib.parse import unquote, urlparse

INCLUDE = re.compile(r'<!--\s*include:\s*(.+?)\s*-->')
COMMENT = re.compile(r'<!--.*?-->', re.S)
# A whole <img ...> tag (a > inside a quoted attribute does not end it), then its src attribute: quoted either way, or bare.
# The leading whitespace keeps data-src and the like from being taken for src
IMG_TAG = re.compile(r'<img\b(?:[^>"\']|"[^"]*"|\'[^\']*\')*>', re.I)
SRC = re.compile(r'(\s)src\s*=\s*(?:"([^"]*)"|\'([^\']*)\'|([^\s"\'>]+))', re.I)
MAIN = re.compile(r'<main\b.*</main>', re.I | re.S)
H1 = re.compile(r'<h1\b[^>]*>(.*?)</h1>', re.I | re.S)
LANG = re.compile(r'<html\b[^>]*\blang=["\']?([a-zA-Z-]+)', re.I)
TITLE_PREFIX = {'ko': 'AS-IS와 TO-BE: ', 'en': 'AS-IS and TO-BE: '}
GONE = '\x00'


def die(msg):
    sys.stderr.write(f'build.py: {msg}\n')
    raise SystemExit(2)


def parse_args(argv):
    opts = {'out': None, 'lang': None, 'title': None, 'key': None, 'shell': None}
    rest, i = [], 1
    while i < len(argv):
        a = argv[i]
        if a.startswith('--') and a[2:] in opts:
            if i + 1 >= len(argv):
                die(f'{a} needs a value')
            opts[a[2:]] = argv[i + 1]
            i += 2
        elif a.startswith('--'):
            die(f'unknown option {a}')
        else:
            rest.append(a)
            i += 1
    if len(rest) != 1 or not opts['out']:
        die('usage: build.py doc.json|BODY.html --out DOC.html [--lang ko|en] [--title "..."] [--key ISSUE-123] [--shell shell.html]')
    return rest[0], opts


def read(path):
    try:
        with open(path, encoding='utf-8') as f:
            return f.read()
    except OSError as e:
        die(f'cannot read {path}: {e.strerror}')


def drop_comments(text):
    """Removes comments. A line that held nothing but a comment goes with it; other lines keep their shape (payloads keep blank lines)."""
    count = len(COMMENT.findall(text))
    out = []
    for line in COMMENT.sub(GONE, text).split('\n'):
        if GONE in line:
            line = line.replace(GONE, '')
            if not line.strip():
                continue
        out.append(line)
    return '\n'.join(out), count


def main(argv):
    body_path, opts = parse_args(argv)
    out_path = opts['out']
    if os.path.abspath(out_path) == os.path.abspath(body_path) or (os.path.exists(out_path) and os.path.samefile(out_path, body_path)):
        die('--out is the body file itself; write the document somewhere else')
    here = os.path.dirname(os.path.abspath(__file__))
    shell_path = opts['shell'] or os.path.join(here, os.pardir, 'references', 'shell.html')
    shell = read(shell_path)
    for slot in ('%%LANG%%', '%%TITLE%%', '%%MAIN%%'):
        if shell.count(slot) != 1:
            die(f'{shell_path}: expected exactly one {slot}')
    base = os.path.dirname(os.path.abspath(body_path))
    if body_path.lower().endswith('.json'):
        spec = importlib.util.spec_from_file_location('render', os.path.join(here, 'render.py'))
        render = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(render)
        source, doc = render.render_file(body_path)
        opts['lang'] = opts['lang'] or doc['lang']
        opts['key'] = opts['key'] or doc.get('key')
    else:
        source = read(body_path)
    m = MAIN.search(source)
    if not m:
        die(f'{body_path}: no <main> ... </main>')
    body = m.group(0)

    lang = opts['lang'] or (LANG.search(source).group(1).lower() if LANG.search(source) else 'ko')
    if lang not in TITLE_PREFIX:
        die(f'--lang must be one of {", ".join(TITLE_PREFIX)}, not {lang}')

    # Placeholders are counted in what the author wrote, before script output comes in (code in a diff may hold {{ itself)
    placeholders = COMMENT.sub('', body).count('{{')

    missing, includes = [], 0

    base_real = os.path.realpath(base)

    def pull(mm):
        nonlocal includes
        name = mm.group(1)
        path = os.path.realpath(os.path.join(base, name))
        if os.path.isabs(name) or os.path.commonpath([path, base_real]) != base_real:
            die(f'include must name a file in the folder of the body: {name}')
        if not os.path.isfile(path):
            missing.append(name)
            return mm.group(0)
        includes += 1
        return read(path).rstrip('\n')

    body = INCLUDE.sub(pull, body)
    if missing:
        die('include not found next to the body: ' + ', '.join(missing) + ' (produce the file, or delete the include line)')
    body, comments = drop_comments(body)

    images, big, lost = 0, [], []

    def inline(mm):
        nonlocal images
        tag = mm.group(0)
        at = SRC.search(tag)
        if not at:
            return tag
        src = next(g for g in at.groups()[1:] if g is not None).strip()
        if not src or src.startswith(('data:', 'http://', 'https://', '//')) or '{{' in src:
            return tag
        path = unquote(urlparse(src).path) if src.startswith('file:') else unquote(src.split('#')[0].split('?')[0])
        if not os.path.isabs(path):
            path = os.path.join(base, path)
        if not os.path.isfile(path):
            lost.append(src)
            return tag
        kind = mimetypes.guess_type(path)[0] or 'application/octet-stream'
        with open(path, 'rb') as f:
            data = f.read()
        if len(data) > 1_500_000:
            big.append({'src': src, 'bytes': len(data)})
        images += 1
        uri = f'data:{kind};base64,{base64.b64encode(data).decode("ascii")}'
        return f'{tag[:at.start()]}{at.group(1)}src="{uri}"{tag[at.end():]}'

    body = IMG_TAG.sub(inline, body)
    if lost:
        die('image file not found: ' + ', '.join(lost))

    title = opts['title']
    if title is None:
        h1 = H1.search(body)
        title = html.unescape(re.sub(r'<[^>]+>', '', h1.group(1))).strip() if h1 else ''
    title = ' '.join(title.split())
    full_title = (f"{opts['key']} " if opts['key'] else '') + TITLE_PREFIX[lang] + title

    # The slots are filled in one pass, so a "%%MAIN%%" inside a payload stays what it is
    fill = {'%%LANG%%': lang, '%%TITLE%%': html.escape(full_title, quote=False), '%%MAIN%%': body}
    doc = re.sub('|'.join(map(re.escape, fill)), lambda mm: fill[mm.group(0)], shell)
    try:
        with open(out_path, 'w', encoding='utf-8') as f:
            f.write(doc)
    except OSError as e:
        die(f'cannot write {out_path}: {e.strerror}')
    print(json.dumps({'includes': includes, 'comments': comments, 'images': images, 'placeholders': placeholders, 'big': big,
                      'bytes': len(doc.encode('utf-8')), 'out': os.path.abspath(out_path)}, ensure_ascii=False))


if __name__ == '__main__':
    if {'-h', '--help'} & set(sys.argv[1:]):
        print(__doc__.strip())
        raise SystemExit(0)
    main(sys.argv)
