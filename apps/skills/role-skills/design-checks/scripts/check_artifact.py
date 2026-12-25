#!/usr/bin/env python3
"""가이드를 따라 만든 HTML 이 혼자 열리는지, 가이드에 없는 이름을 지어 쓰지 않았는지 본다.

    python3 check_artifact.py report.html
    python3 check_artifact.py report.html --prefix ab- --css assets/ab.css --allow fonts.example.com

--prefix  가이드가 공개한 class 와 변수 이름의 접두어. 주면 그 접두어로 시작하는데 CSS 에 없는 class 를 찾는다.
--css     가이드에 딸린 CSS 파일. 주면 그 CSS 가 결과물에 그대로 실렸는지, 페이지 CSS 가 공개 이름을 덮어쓰지 않았는지 본다.
--allow   불러와도 되는 바깥 호스트. 여러 번 쓸 수 있다.

「고칠 것」이 하나라도 있으면 1 로 끝난다. 「볼 것」은 읽고 판단한다.
스크립트가 실행 중에 부르는 주소와 실제로 그려진 모양은 보지 못한다.
"""
import argparse
import re
import sys
from pathlib import Path

FIX, LOOK = "고칠 것", "볼 것"
LOADERS = r"<(?:script|img|source|iframe|video|audio|embed)\b[^>]*>|<link\b[^>]*\brel\s*=\s*[\"']?[^\"'>]*(?:stylesheet|pre|icon|manifest)[^>]*>"


def squash(css):
    """주석과 빈칸을 지워, 줄바꿈이나 들여쓰기만 다른 CSS 를 같게 본다."""
    return re.sub(r"\s+", "", re.sub(r"/\*.*?\*/", "", css, flags=re.S))


def selector_classes(css):
    """선택자 자리에 나온 class 이름."""
    preludes = re.findall(r"([^{}]+)\{", re.sub(r"/\*.*?\*/", "", css, flags=re.S))
    return set(re.findall(r"\.(-?[_a-zA-Z][\w-]*)", " ".join(preludes)))


def check(path, prefix, foundation_path, allowed):
    html = path.read_text(encoding="utf-8", errors="ignore")
    blocks = re.findall(r"<style\b[^>]*>(.*?)</style>", html, re.S | re.I)
    scripts = " ".join(re.findall(r"<script\b[^>]*>(.*?)</script>", html, re.S | re.I))
    markup = re.sub(r"<(style|script)\b[^>]*>.*?</\1>|<!--.*?-->", " ", html, flags=re.S | re.I)
    inline = " ; ".join(re.findall(r"""\sstyle\s*=\s*["']([^"']*)""", markup))
    css = "\n".join(blocks)
    findings = []

    # 1. 가리키는 파일과 바깥 주소
    tags = re.findall(LOADERS, re.sub(r"<!--.*?-->", " ", html, flags=re.S), re.I)
    refs = [ref for tag in tags for ref in re.findall(r"""\s(?:href|src|poster)\s*=\s*["']([^"']+)""", tag)]
    refs += re.findall(r"""url\(\s*["']?([^"')\s]+)""", css + inline) + re.findall(r"""@import\s+["']([^"']+)""", css)
    linked = ""
    for ref in dict.fromkeys(refs):
        if ref.startswith(("data:", "#", "blob:", "about:", "javascript:")):
            continue
        remote = re.match(r"(?:https?:)?//([^/:?#]+)", ref)
        if remote:
            host = remote.group(1).lower()
            if not any(host == name or host.endswith("." + name) for name in allowed):
                findings.append((FIX, "outside-resource", f"허용 목록에 없는 바깥 자원을 부른다: {ref[:80]}"))
        elif re.match(r"file:|/|[A-Za-z]:[\\/]", ref):
            findings.append((FIX, "dead-path", f"만든 컴퓨터에만 있는 경로다. 받는 사람에게는 열리지 않는다: {ref[:80]}"))
        elif (path.parent / ref.split("?")[0].split("#")[0]).is_file():
            findings.append((LOOK, "bundle-file", f"함께 건네야 열리는 파일이다: {ref}"))
            if ref.split("?")[0].endswith(".css"):
                linked += (path.parent / ref.split("?")[0]).read_text(encoding="utf-8", errors="ignore")
        else:
            findings.append((FIX, "dead-path", f"가리키는 파일이 없다: {ref[:80]}"))

    # 2. CSS 가 본문에 실렸는지. 딸린 CSS 를 가려낼 수 있으면 페이지가 직접 쓴 CSS 만 따로 본다
    given = foundation_path.read_text(encoding="utf-8") if foundation_path else ""
    page_css, separable = css, False
    if given:
        if squash(given) in squash(css):
            page_css, separable = squash(css).replace(squash(given), ""), True
        elif squash(given) in squash(linked):
            separable = True
        else:
            findings.append((FIX, "css-altered", f"{foundation_path.name} 이 결과물에 그대로 실리지 않았다. 줄이거나 고치지 않은 전체를 <style> 안에 싣는다."))
    elif len(re.findall(r"[\w-]+\s*:[^;{}]+[;}]", squash(css + linked))) < 5 or any(not squash(block) for block in blocks):
        findings.append((FIX, "css-missing", "CSS 본문이 없거나 빈 <style> 이 있다. 주석이나 자리표시 글이 CSS 를 대신하고 있지 않은지 본다."))

    # 3. 정의되지 않은 변수
    everything = css + linked + given + " ; " + inline
    defined = set(re.findall(r"(--[\w-]+)\s*:", everything)) | set(re.findall(r"""setProperty\(\s*["'](--[\w-]+)""", scripts))
    authored = (page_css if separable else css + linked) + " ; " + inline
    for name, fallback in dict.fromkeys(re.findall(r"var\(\s*(--[\w-]+)\s*(,?)", authored)):
        if name not in defined:
            level = LOOK if fallback else FIX
            findings.append((level, "unknown-var", f"정의된 적 없는 변수다: {name}" + (" (대신 쓸 값이 있어 조용히 넘어간다)" if fallback else "")))

    # 4. 가이드에 없는 class, 공개 이름 덮어쓰기
    if prefix:
        known = selector_classes(css + linked + given)
        used = {name for value in re.findall(r"""\sclass\s*=\s*["']([^"']*)""", markup) for name in value.split()}
        if not any(name.startswith(prefix) for name in known):
            findings.append((FIX, "unknown-class", f"{prefix} 로 시작하는 class 가 CSS 에 하나도 없다. CSS 가 실리지 않았거나 접두어가 다르다."))
            used = set()
        for name in sorted(name for name in used if name.startswith(prefix) and name not in known):
            findings.append((FIX, "unknown-class", f"CSS 에 없는 class 다(지어낸 이름이거나 오타): {name}"))
        if separable:
            custom = prefix + "custom-"
            for name in sorted(name for name in selector_classes(page_css) if name.startswith(prefix) and not name.startswith(custom)):
                findings.append((FIX, "override", f"페이지 CSS 가 공개 class 를 다시 꾸민다: .{name}. 페이지 고유 모양은 {custom}* 이름에 둔다."))
            for name in sorted(set(re.findall(rf"(--{re.escape(prefix)}[\w-]+)\s*:", page_css))):
                findings.append((LOOK, "override", f"페이지 CSS 가 공개 변수를 다시 정한다: {name}"))
    return findings


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("paths", nargs="+", type=Path, metavar="HTML")
    parser.add_argument("--prefix", default="", help="공개 class 와 변수 이름의 접두어 (예: ab-)")
    parser.add_argument("--css", type=Path, help="가이드에 딸린 CSS 파일")
    parser.add_argument("--allow", action="append", default=[], metavar="HOST", help="불러와도 되는 바깥 호스트")
    args = parser.parse_args()
    missing = [str(path) for path in [*args.paths, *([args.css] if args.css else [])] if not path.is_file()]
    if missing:
        parser.error(f"파일이 없다: {', '.join(missing)}")

    failed = False
    for path in args.paths:
        findings = check(path, args.prefix, args.css, args.allow)
        fixes = sum(level == FIX for level, _, _ in findings)
        failed = failed or bool(fixes)
        print(path)
        for level, rule, message in findings:
            print(f"  {level:<5} {rule:<17} {message}")
        print(f"  고칠 것 {fixes}건, 볼 것 {len(findings) - fixes}건")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
