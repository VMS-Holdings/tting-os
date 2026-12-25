#!/usr/bin/env python3
"""보낼 문서에 넣으면 안 되는 이름이 남았는지 찾는다.

    python3 find_names.py --names <이름 목록 파일> [--allow <이름>]... <파일이나 폴더>...

--names  찾을 이름을 한 줄에 하나씩 적은 글 파일. # 로 시작하는 줄은 건너뛴다.
--allow  이 문서에 나와도 되는 이름이나 낱말. 적은 꼴 그대로 나온 자리에서는 그 안에 든 찾을 이름이 걸리지 않는다.
         여러 번 줄 수 있다.

읽는 곳
  파일 이름           검사할 파일마다
  글 파일             모든 줄
  HTML, SVG           글, 주석, 속성 값. <script>, <style>, style 속성에서는 따옴표 안의 글, 주석, url() 만 읽는다
  .pptx .docx .xlsx   zip 안의 모든 XML 의 글과 속성 값, 안에 든 파일 이름. 장, 발표자 노트, 그림 설명, 댓글, 숨긴 장,
                      슬라이드 마스터와 레이아웃, 문서 정보, 차트 자료, 링크 주소, 끼워 넣은 문서가 여기에 든다

읽지 않는 곳
  HTML 의 class. 영문 한 낱말짜리 속성 값은 그림 설명, 이름, 주소처럼 사람이 쓴 말이 드는 속성에서만 읽는다.
  그런 값은 lg, blank 같은 설정 값이 대부분이고, 이름과 꼴이 같아서 --allow 로 봐줄 수도 없다.
  그림, 영상, 소리 속의 말과 글자는 읽지 못해 개수와 자리만 알린다.
  PDF, RTF, 옛 형식 문서(.doc .ppt .xls .hwp)는 읽지 못했다고 알리고 2 로 끝난다.

찾는 법
  대소문자, 전각과 반각, 풀어 쓴 한글, 눈에 안 보이는 글자, 주소의 % 부호를 한 꼴로 맞춘 뒤 찾는다.
  서식이 바뀌어 조각난 글과 이웃한 문단은 이어서 찾는다. HTML 에서 문단이 갈린 이름은 찾지 못한다.
  한글이 든 이름은 다른 낱말 안에 들어 있어도 찾는다. 세 글자부터는 글자 사이가 띄어지거나 줄이 바뀌어도 찾는다.
  영문과 숫자만으로 된 이름은 낱말 단위로 찾는다. 낱말 사이는 붙어 있어도, - 나 _ 로 이어져 있어도 찾는다.
  한 글자 이름은 찾지 않고 건너뛰었다고 알린다.

끝나는 값: 0 걸린 곳 없음, 1 걸린 곳 있음, 2 읽지 못한 파일이 있거나 쓰는 법이 틀림.
"""
import argparse
import io
import posixpath
import re
import sys
import unicodedata
import zipfile
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote
from xml.etree import ElementTree

MEDIA = {".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".tif", ".tiff", ".heic", ".emf", ".wmf", ".ico",
         ".mp4", ".mov", ".m4v", ".avi", ".wmv", ".mp3", ".wav", ".m4a"}
FONTS = {".fntdata", ".ttf", ".otf", ".odttf", ".woff", ".woff2"}
MARKUP = {".html", ".htm", ".xhtml", ".svg"}
ENCODED = {".rtf", ".eml", ".mht", ".mhtml"}  # 한글이 부호로 바뀌어 저장되는 글 파일. 그대로 읽으면 이름이 안 보인다

# HTML
INLINE = set("a abbr b bdi bdo br cite code data del dfn em font i ins kbd label mark q s samp small span strong "
             "sub sup time tspan u var wbr".split())
CODE_TAGS = {"script": "스크립트", "style": "스타일"}
SKIPPED = {"class", "d", "points"}  # 꾸밈 이름과 도형 좌표. 짧은 영문 이름이 수없이 걸린다
WORDY = {"alt", "title", "href", "src", "srcset", "poster", "content", "placeholder", "label", "download", "value",
         "name", "id"}  # 영문 한 낱말짜리 값도 읽는 속성
CODE = re.compile(r'"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)*\'|`(?:[^`\\]|\\.)*`|/\*.*?\*/|//[^\n]*|url\([^)]*\)', re.S)

# zip 안의 XML
JOINED = {"p", "si", "is", "text"}  # 글이 조각으로 나뉘어 저장되는 문단
BREAKS = {"br", "cr", "tab"}
SPOKEN = {"descr": "그림 설명", "title": "그림 설명", "Target": "링크 주소", "name": "개체 이름",
          "tooltip": "풍선말", "author": "작성자"}  # 영문 한 낱말짜리 값도 읽는 속성
PLACES = (("ppt/slideLayouts/", "슬라이드 레이아웃"), ("ppt/slideMasters/", "슬라이드 마스터"),
          ("ppt/comments/", "댓글"), ("docProps/", "문서 정보"))

ZERO_WIDTH = dict.fromkeys(map(ord, "\u200b\u200c\u200d\u2060\ufeff"))  # 눈에 안 보이는 글자
ESCAPED = re.compile(r"\\u([0-9a-fA-F]{4})")
GAP = r"[\s_+\-]*"  # 띄어쓰기, 줄바꿈, 파일 이름과 주소에서 낱말을 잇는 부호


def decode(data):
    """글이면 문자열을, 글이 아니면 None 을 돌려준다."""
    if data[:2] in (b"\xff\xfe", b"\xfe\xff"):
        encodings = ("utf-16",)
    elif data.startswith(b"%PDF") or b"\0" in data:
        return None
    else:
        encodings = ("utf-8-sig", "cp949")
    for encoding in encodings:
        try:
            return data.decode(encoding)
        except UnicodeDecodeError:
            pass
    return None


def norm(text):
    """같은 이름이 다르게 적힌 것을 한 꼴로 맞춘다. 줄바꿈은 줄 번호를 세려고 남긴다."""
    def unescape(match):  # JSON 에 \uXXXX 로 적힌 한글
        code = int(match.group(1), 16)
        return match.group(0) if code < 0x80 or 0xD800 <= code <= 0xDFFF else chr(code)

    if "%" in text:  # 주소에 %ED%95%9C 꼴로 적힌 한글
        text = unquote(text)
    text = unicodedata.normalize("NFKC", ESCAPED.sub(unescape, text)).translate(ZERO_WIDTH)
    return re.sub(r"[^\S\n]+", " ", text)


def pattern(name):
    """찾을 이름의 정규식."""
    words = name.split()
    if name.isascii():  # 영문 이름은 낱말 단위로 찾는다. 그러지 않으면 RIO 가 scenario 에서 걸린다
        return rf"(?<![0-9A-Za-z]){GAP.join(map(re.escape, words))}(?![0-9A-Za-z])"
    letters = "".join(words)  # 두 글자 이름까지 벌려 찾으면 「한장」이 「한 장」에서 걸린다
    return GAP.join(map(re.escape, letters if len(letters) > 2 else words))


def exact(name):
    """--allow 로 준 이름의 정규식. 적은 꼴 그대로만 봐준다. 벌어진 꼴까지 봐주면 「우리 집」을 봐줄 때 「우리집」도 지나간다."""
    return r"\s+".join(map(re.escape, name.split()))


def single(value):
    """영문 한 낱말짜리 값인가. lg, blank, ko-KR 같은 설정 값이 이런 꼴이다."""
    return value.isascii() and len(value.split()) < 2


def spoken(code):
    """코드에서 따옴표 안의 글, 주석, url() 만 남긴다. 줄 번호가 맞게 줄바꿈 수는 그대로 둔다."""
    kept, last = [], 0
    for match in CODE.finditer(code):
        kept += ["\n" * code.count("\n", last, match.start()) or " ", match.group()]
        last = match.end()
    return "".join(kept)


class Page(HTMLParser):
    """HTML 을 (종류, 줄, 글) 로 나눈다. 굵은 글씨나 줄바꿈 태그에 잘린 이름이 이어지게 글은 덩어리로 모은다."""

    def __init__(self):
        super().__init__()
        self.units, self.buffer, self.line, self.pictures, self.kind = [], [], 0, 0, "글"

    def flush(self):
        if self.buffer:
            self.units.append((self.kind, self.line, "".join(self.buffer)))
        self.buffer = []

    def handle_starttag(self, tag, attrs):
        if tag not in INLINE:
            self.flush()
            self.kind = CODE_TAGS.get(tag, "글")
        elif tag == "br" and self.buffer:
            self.buffer.append(" ")
        self.pictures += tag in ("img", "image", "video", "audio")
        line = self.getpos()[0]
        for key, value in attrs:
            base = key.rsplit(":", 1)[-1]
            if not value or base in SKIPPED or value.startswith("data:"):
                continue
            if base == "style":
                self.pictures += value.count("url(")
                value = spoken(value)
            elif single(value) and base not in WORDY and not key.startswith(("data-", "aria-")):
                continue
            self.units.append((f"속성 {key}", line, value))

    def handle_endtag(self, tag):
        if tag not in INLINE:
            self.flush()
            self.kind = "글"

    def handle_data(self, data):
        if self.kind != "글":
            self.pictures += data.count("url(")
            data = spoken(data)
        if not self.buffer:
            self.line = self.getpos()[0]
        self.buffer.append(data)

    def handle_comment(self, data):
        self.units.append(("주석", self.getpos()[0], data))


def local(tag):
    return tag.rsplit("}", 1)[-1]


def pieces(node, top=True):
    """문단 안의 글 조각을 차례로 낸다. 태그 사이에 보기 좋으라고 넣은 빈칸은 버린다."""
    apart = local(node.tag) in BREAKS or (not top and local(node.tag) in JOINED)  # 줄바꿈, 문단 안 글상자의 문단
    if apart:
        yield " "
    if node.text and (not len(node) or node.text.strip()):
        yield node.text
    for child in node:
        yield from pieces(child, False)
    if apart:
        yield " "
    if not top and node.tail and node.tail.strip():
        yield node.tail


def xml_units(root):
    """XML 을 (종류, 글) 로 나눈다. 한 문단의 글은 서식이 바뀔 때마다 조각으로 나뉘어 저장되므로 이어 붙여야 이름이 보인다."""
    def walk(node):
        if local(node.tag) in JOINED:
            yield "글", "".join(pieces(node))
            return
        if node.text and node.text.strip():
            yield "글", node.text
        paragraphs = []
        for child in node:
            if local(child.tag) in JOINED:
                paragraphs.append("".join(pieces(child)))
            else:
                yield from walk(child)
            if child.tail and child.tail.strip():
                yield "글", child.tail
        if paragraphs:  # 엔터로 나뉜 이름도 보이게 이웃한 문단을 잇는다
            yield "글", "\n".join(paragraphs)

    yield from walk(root)
    others = []
    for node in root.iter():
        for key, value in node.attrib.items():
            if local(key) in SPOKEN:
                yield SPOKEN[local(key)], value
            elif not single(value):
                others.append(value)
    if others:  # 같은 값은 한 번만 본다. 글꼴 이름 같은 값이 글 조각마다 되풀이된다
        yield "속성 값", " | ".join(dict.fromkeys(others))


def rels_of(archive, part):
    """그 파일이 가리키는 (id, 종류, 대상 파일). 밖으로 나가는 링크는 뺀다."""
    folder, base = posixpath.split(part)
    try:
        root = ElementTree.fromstring(archive.read(f"{folder}/_rels/{base}.rels"))
    except (KeyError, ElementTree.ParseError):
        return []
    found = []
    for rel in root:
        target = rel.get("Target", "")
        if rel.get("TargetMode") != "External":
            target = target.lstrip("/") if target.startswith("/") else posixpath.normpath(posixpath.join(folder, target))
            found.append((rel.get("Id"), rel.get("Type", "").rsplit("/", 1)[-1], target))
    return found


def slide_labels(archive):
    """장과 발표자 노트의 파일 이름을 화면에 보이는 순서의 장 번호로 바꾼다. 파일 이름의 번호는 만든 순서라 다르다."""
    labels = {}
    try:
        deck = ElementTree.fromstring(archive.read("ppt/presentation.xml"))
    except (KeyError, ElementTree.ParseError):
        return labels
    targets = {rid: target for rid, _, target in rels_of(archive, "ppt/presentation.xml")}
    order = [targets.get(next((value for key, value in node.attrib.items() if key.endswith("}id")), None))
             for node in deck.iter() if local(node.tag) == "sldId"]  # r:id 는 이름공간이 붙은 id 속성이다
    for number, part in enumerate(order, 1):
        if part:
            labels[part] = f"{number}번 장"
            labels.update({target: f"{number}번 장 발표자 노트"
                           for _, kind, target in rels_of(archive, part) if kind == "notesSlide"})
    return labels


def place(name, labels):
    """zip 안의 파일 이름을 사람이 찾아갈 자리로 바꾼다. 장 밖의 것은 경로 그대로 둔다."""
    folder, base = posixpath.split(name)
    if posixpath.basename(folder) == "_rels":  # 링크 주소는 그 링크가 놓인 장의 것으로 알린다
        name = posixpath.join(posixpath.dirname(folder), base[:-len(".rels")])
    if name in labels:
        return labels[name]
    for prefix, label in PLACES:
        if name.startswith(prefix):
            return f"{label} {posixpath.basename(name)}"
    return name


class Check:
    def __init__(self, allow, forbid):
        self.allow = [re.compile(exact(name), re.IGNORECASE) for name in allow]
        self.forbid = [(name, re.compile(pattern(name), re.IGNORECASE)) for name in forbid]
        self.any = re.compile("|".join(f"(?:{pattern(name)})" for name in forbid), re.IGNORECASE)
        self.hits, self.pictures, self.unread = [], [], []

    def look(self, shown, text, kind, line=None):
        text = norm(text)
        if not self.any.search(text):
            return
        covered = [match.span() for allowed in self.allow for match in allowed.finditer(text)]
        found = sorted((match.span(), name) for name, wanted in self.forbid for match in wanted.finditer(text))
        for (start, end), name in found:
            if any(a <= start and end <= b for a, b in covered):
                continue  # 나와도 되는 이름의 한 부분이다
            spot = kind if line is None else f"{line + text.count(chr(10), 0, start)}번째 줄 {kind}".strip()
            around = f"{text[max(0, start - 20):start]}[{text[start:end]}]{text[end:end + 20]}"  # 걸린 글자를 [ ] 로 싼다
            self.hits.append((shown, spot, name, " ".join(around.split())))

    def blob(self, data, shown, suffix):
        if zipfile.is_zipfile(io.BytesIO(data)):
            return self.archive(data, shown)
        text = None if suffix in ENCODED else decode(data)
        if text is None:
            self.unread.append(f"{shown}: 글을 꺼낼 수 없는 형식이다. 고칠 수 있는 원본(.pptx, HTML)이나 글 파일로 넣는다")
        elif suffix in MARKUP:
            page = Page()
            page.feed(text)
            page.close()
            page.flush()
            for kind, line, value in page.units:
                self.look(shown, value, kind, line)
            if page.pictures:
                self.pictures.append(f"{shown}: 그림, 영상, 소리 {page.pictures}개")
            if suffix == ".svg":
                self.pictures.append(f"{shown}: 그림 파일이다. 윤곽선으로 바뀐 글자는 읽지 못한다")
        else:
            self.look(shown, text, "", 1)

    def archive(self, data, shown):
        try:
            archive = zipfile.ZipFile(io.BytesIO(data))
        except zipfile.BadZipFile:
            return self.unread.append(f"{shown}: 깨진 파일이라 열지 못했다")
        with archive:
            labels = slide_labels(archive)
            read, pictures, owners, skipped = 0, 0, [], []
            for info in archive.infolist():
                name, suffix = info.filename, posixpath.splitext(info.filename)[1].lower()
                if info.is_dir() or suffix in FONTS or "printerSettings" in name:
                    continue
                self.look(shown, name, "안에 든 파일 이름")
                pictures += suffix in MEDIA or suffix == ".svg"
                if suffix in MEDIA:
                    continue
                part = archive.read(info)
                where = place(name, labels)
                if zipfile.is_zipfile(io.BytesIO(part)):  # 차트 자료처럼 끼워 넣은 문서
                    self.archive(part, f"{shown} > {name}")
                    read += 1
                    continue
                try:
                    root = ElementTree.fromstring(part)
                except ElementTree.ParseError:
                    text = decode(part)
                    if text is None:
                        skipped.append(name)
                    else:
                        self.look(shown, text, where, 1)
                        read += 1
                    continue
                read += 1
                if name in labels and root.get("show") in ("0", "false"):
                    where += "(숨김)"
                for kind, text in xml_units(root):
                    self.look(shown, text, f"{where} {kind}")
                if any(kind in ("image", "video", "media", "audio") for _, kind, _ in rels_of(archive, name)):
                    owners.append(where)
            if not read:
                self.unread.append(f"{shown}: 안에서 글을 찾지 못했다. 다른 형식으로 저장해 다시 넣는다")
            if skipped:
                self.unread.append(f"{shown} 안의 {', '.join(skipped)}: 끼워 넣은 파일을 읽지 못했다. 열어서 눈으로 본다")
            if pictures:
                where = f" ({', '.join(dict.fromkeys(owners))})" if owners else ""
                self.pictures.append(f"{shown}: 그림, 영상, 소리 {pictures}개{where}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--names", required=True, help="찾을 이름 목록 파일")
    parser.add_argument("--allow", action="append", default=[], help="이 문서에 나와도 되는 이름이나 낱말")
    parser.add_argument("paths", nargs="+", help="검사할 파일이나 폴더")
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")

    listed = decode(Path(args.names).read_bytes()) if Path(args.names).is_file() else None
    if listed is None:
        print(f"이름 목록을 읽지 못했다: {args.names}. 검사하지 않았다.")
        return 2
    clean = lambda name: " ".join(norm(name).split())  # noqa: E731
    allow = [clean(name) for name in args.allow if clean(name)]
    names = list(dict.fromkeys(clean(line) for line in listed.splitlines() if clean(line) and not clean(line).startswith("#")))
    short = [name for name in names if len(name) < 2]
    forbid = [name for name in names if len(name) >= 2 and name.casefold() not in {a.casefold() for a in allow}]
    if not forbid:
        print("이름 목록에 찾을 이름이 없다. 검사하지 않았다.")
        return 2

    files = []
    for raw in args.paths:
        path = Path(raw)
        if path.is_dir():
            files += sorted(found for found in path.rglob("*") if found.is_file() and not any(
                piece.startswith((".", "~$")) for piece in found.relative_to(path).parts))
        elif path.is_file():
            files.append(path)
        else:
            print(f"없는 파일이다: {raw}. 검사하지 않았다.")
            return 2
    files = [path for path in files if path.resolve() != Path(args.names).resolve()]
    if not files:
        print("검사할 파일이 없다. 검사하지 않았다.")
        return 2

    check = Check(allow, forbid)
    for path in files:
        check.look(str(path), path.name, "파일 이름")
        if path.suffix.lower() in MEDIA:
            check.pictures.append(f"{path}: 그림, 영상, 소리 파일")
            continue
        try:
            check.blob(path.read_bytes(), str(path), path.suffix.lower())
        except Exception as error:  # noqa: BLE001  읽다 멈춘 파일을 검사한 것으로 치지 않는다
            check.unread.append(f"{path}: 읽다가 멈췄다 ({error!r})")

    for shown, spot, name, around in check.hits:
        print(f"걸림  {shown}  {spot}  「{name}」  …{around}…")
    found = list(dict.fromkeys(hit[2] for hit in check.hits))
    if check.hits:
        print(f"\n걸린 곳 {len(check.hits)}곳, 걸린 이름 {len(found)}개: {', '.join(found)}.")
    elif check.unread:
        print("읽은 파일에서는 걸린 곳이 없다. 읽지 못한 것이 있어 검사가 끝나지 않았다.")
    else:
        print("걸린 곳 없음.")
    print(f"파일 {len(files)}개를 이름 {len(forbid)}개로 검사했다.")
    for line in check.unread:
        print(f"읽지 못함  {line}")
    for line in check.pictures:
        print(f"눈으로 볼 것  {line}")
    if short:
        print(f"건너뛴 이름  {', '.join(short)}: 한 글자라 어디서나 걸린다. 눈으로 찾는다.")
    return 1 if check.hits else 2 if check.unread else 0


if __name__ == "__main__":
    sys.exit(main())
