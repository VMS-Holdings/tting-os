#!/usr/bin/env python3
"""독립 리뷰의 대상을 고정하고, 돌아온 결과가 지금 코드를 본 것인지 검사한다.

    python3 review_gate.py pin [--repo 폴더] [--base 기준] [--head 커밋]
    python3 review_gate.py check 결과.json [--repo 폴더] [--head 커밋]
    python3 review_gate.py payload 결과.json [--no-inline]

pin      리뷰어에게 넘길 대상 값을 JSON 으로 낸다. 바뀐 것이 없으면 1 로 끝난다.
check    결과에 적힌 대상이 지금 대상과 같은지, 결과의 모양이 맞는지 본다. 어긋나면 1 로 끝난다.
payload  결과를 GitHub 리뷰 API 에 넣을 JSON 으로 바꾼다. 올리지는 않는다.

--head 는 PR 처럼 이미 올라간 커밋을 리뷰받을 때 준다. 빼면 지금 작업 트리(커밋한 것,
커밋하지 않은 것, 새 파일)가 대상이다. 상태 폴더는 CODE_REVIEW_STATE(기본 ~/.code-review)
아래에 저장소 경로마다 하나씩 생기고, 리뷰 결과는 그 안의 results/ 에 받는다.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

PRIORITY = ("P1", "P2", "P3")
ATTRIBUTION = ("introduced-or-worsened", "related-pre-existing", "unrelated-pre-existing")
FIX_SCOPE = ("local-fix", "broad-fix")
BIG = 8 * 1024 * 1024


def git(repo, *args):
    done = subprocess.run(["git", "-C", str(repo), *args], capture_output=True)
    if done.returncode != 0:
        sys.exit(f"git {' '.join(args)}: {done.stderr.decode(errors='replace').strip()}")
    return done.stdout


def ask(repo, *args):
    done = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True)
    return done.stdout.strip() if done.returncode == 0 else ""


def commit_of(repo, name):
    return ask(repo, "rev-parse", "--verify", "-q", f"{name}^{{commit}}") or None


def default_base(repo, head):
    """기본 브랜치와 갈라진 지점. 기본 브랜치에서는 푸시한 뒤부터(원격이 없으면 커밋한 뒤부터), 원격도 main, master 브랜치도 없으면 언제나 head 자신이 된다."""
    origin = ask(repo, "symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD")
    for name in (origin, "origin/main", "origin/master", "main", "master"):
        if name and commit_of(repo, name):
            base = ask(repo, "merge-base", name, head)
            if base:
                return base
    return head


def names(raw):
    return {name for name in raw.decode(errors="replace").split("\0") if name}


def target(repo, base=None, head=None):
    root = Path(git(repo, "rev-parse", "--show-toplevel").decode().strip())
    local = commit_of(root, "HEAD")
    if not local:
        sys.exit("커밋이 하나도 없는 저장소다")
    dirty = bool(git(root, "status", "--porcelain", "--untracked-files=no").strip())
    commit = commit_of(root, head) if head else local
    if commit is None:
        commit, checkout = head, "mismatch-absent"
    elif not head or (commit == local and not dirty):
        checkout = "match"
    else:
        checkout = "mismatch-local"
    if base and not commit_of(root, base):
        sys.exit(f"기준 커밋을 찾지 못했다: {base}")
    base = commit_of(root, base) if base else default_base(root, local if checkout == "mismatch-absent" else commit)

    digest = hashlib.sha256(f"{checkout}\0{base}\0{commit}\0".encode())
    files = None
    if checkout == "match":
        # 로컬 파일이 곧 대상이다. 리뷰가 도는 동안 파일이 바뀌면 지문이 달라진다.
        digest.update(git(root, "diff", "--binary", base))
        files = names(git(root, "diff", "--name-only", "-z", base))
        # 새 파일은 작업 트리를 리뷰받을 때만 대상이다. --head 로 고정한 커밋에는 들어 있지 않다.
        others = [] if head else sorted(names(git(root, "ls-files", "--others", "--exclude-standard", "-z")))
        for name in others:
            path = root / name
            if not path.is_file():
                continue
            stat = path.stat()
            body = path.read_bytes() if stat.st_size <= BIG else f"{stat.st_size}:{stat.st_mtime_ns}".encode()
            digest.update(name.encode() + b"\0" + body)
            files.add(name)
    elif checkout == "mismatch-local":
        digest.update(git(root, "diff", "--binary", base, commit))
        files = names(git(root, "diff", "--name-only", "-z", base, commit))

    key = f"{root.name}-{hashlib.sha1(str(root).encode()).hexdigest()[:8]}"
    state = Path(os.environ.get("CODE_REVIEW_STATE") or Path.home() / ".code-review") / key
    return {
        "repo": str(root),
        "branch": ask(root, "rev-parse", "--abbrev-ref", "HEAD"),
        "base": base,
        "head": commit,
        "fingerprint": digest.hexdigest()[:16],
        "checkout": checkout,
        "files": None if files is None else len(files),
        "state": str(state),
    }


def load(path):
    try:
        text = Path(path).read_text(encoding="utf-8")
    except OSError as error:
        sys.exit(f"FAIL 결과 파일을 읽지 못했다({error.strerror}). 리뷰가 끝나지 않았거나 실패했다")
    try:
        data = json.loads(text)
    except ValueError:
        sys.exit("FAIL 결과가 JSON 이 아니다. 리뷰어가 다른 글을 섞어 냈거나 중간에 끊겼다")
    if not isinstance(data, dict):
        sys.exit("FAIL 결과가 JSON 객체가 아니다")
    return data


def shape(data):
    """결과의 모양이 어긋난 곳을 문장으로 돌려준다."""
    bad = []
    reviewed = data.get("reviewed")
    if not isinstance(reviewed, dict) or not all(isinstance(reviewed.get(k), str) and reviewed[k] for k in ("head", "fingerprint")):
        bad.append("reviewed 에 head 와 fingerprint 가 없다. 무엇을 본 리뷰인지 알 수 없다")
    for key in ("checked", "findings", "unverified"):
        if not isinstance(data.get(key), list):
            bad.append(f"{key} 가 목록이 아니다")
    if not isinstance(data.get("decision"), str) or not data["decision"].strip():
        bad.append("decision 이 비었다")
    findings = data.get("findings") if isinstance(data.get("findings"), list) else []
    for number, item in enumerate(findings, 1):
        if not isinstance(item, dict):
            bad.append(f"지적 {number}: 객체가 아니다")
            continue
        for key, allowed in (("priority", PRIORITY), ("attribution", ATTRIBUTION), ("fix_scope", FIX_SCOPE)):
            if item.get(key) not in allowed:
                bad.append(f"지적 {number}: {key} 값 {item.get(key)!r} 은 쓸 수 없다. {', '.join(allowed)} 가운데 하나다")
        for key in ("title", "path", "condition", "impact"):
            if not isinstance(item.get(key), str) or not item[key].strip():
                bad.append(f"지적 {number}: {key} 가 비었다")
        if item.get("side") not in ("RIGHT", "LEFT", None):
            bad.append(f"지적 {number}: side 는 RIGHT, LEFT, null 가운데 하나다")
    if isinstance(data.get("checked"), list) and not findings and not [c for c in data["checked"] if str(c).strip()]:
        bad.append("지적이 없는데 확인한 경로(checked)도 없다. 「지적 없음」을 결론으로 치지 않는다")
    return bad


def check(args):
    data = load(args.result)
    bad = shape(data)
    reviewed = data.get("reviewed") if isinstance(data.get("reviewed"), dict) else {}
    seen = str(reviewed.get("head") or "")
    if seen:
        root = Path(git(args.repo, "rev-parse", "--show-toplevel").decode().strip())
        base = reviewed.get("base") if isinstance(reviewed.get("base"), str) and commit_of(root, reviewed["base"]) else None
        now = target(args.repo, base, args.head)
        if len(seen) < 7 or not now["head"].startswith(seen):
            bad.append(f"리뷰가 본 커밋({seen[:12]})과 지금 커밋({now['head'][:12]})이 다르다. 이 결과는 근거로 쓰지 않는다")
        elif reviewed.get("fingerprint") != now["fingerprint"]:
            bad.append("커밋은 같지만 리뷰를 맡긴 뒤 대상이 바뀌었다(지문이 다르다). 다시 고정하고 다시 맡긴다")
    if bad:
        for line in bad:
            print(f"FAIL {line}")
        return 1
    count = {p: sum(f["priority"] == p for f in data["findings"]) for p in PRIORITY}
    print(f"OK 검토 커밋 {seen[:12]} · " + " ".join(f"{p} {n}건" for p, n in count.items())
          + f" · 확인한 경로 {len(data['checked'])}개 · 검증하지 못한 가정 {len(data['unverified'])}개")
    return 0


def safe(text):
    """백틱 밖의 물결표를 막는다. GitHub 은 한 문단의 ~ 두 개 사이를 취소선으로 그린다."""
    parts = re.split(r"(`[^`]*`)", str(text))
    return "".join(part if part.startswith("`") else re.sub(r"(?<!\\)~", r"\\~", part) for part in parts)


def where(item):
    line = item.get("line")
    return f"`{item['path']}:{line}`" if isinstance(line, int) else f"`{item['path']}`"


def detail(item):
    lines = [f"**{item['priority']}** {safe(item['title'])} ({item['attribution']}, {item['fix_scope']})",
             "", f"{safe(item['condition'])} → {safe(item['impact'])}"]
    if item.get("fix"):
        lines += ["", f"고칠 방향: {safe(item['fix'])}"]
    if item.get("same_class"):
        lines += ["", "같은 종류: " + ", ".join(f"`{place}`" for place in item["same_class"])]
    return "\n".join(lines)


def payload(args):
    data = load(args.result)
    bad = shape(data)
    if bad:
        sys.exit("\n".join(f"FAIL {line}" for line in bad))
    findings = sorted(data["findings"], key=lambda f: PRIORITY.index(f["priority"]))
    inline = [f for f in findings if not args.no_inline and f.get("side") in ("RIGHT", "LEFT") and isinstance(f.get("line"), int)]
    body = ["**독립 리뷰**", "", f"검토 커밋: `{data['reviewed']['head']}`", "", safe(data["decision"]), ""]
    body += [f"- **{f['priority']}** {where(f)} {safe(f['title'])}" for f in findings] or ["지적 없음"]
    for item in findings:
        if not any(item is other for other in inline):
            body += ["", "---", "", where(item), "", detail(item)]
    checked = [str(c) for c in data["checked"] if str(c).strip()]
    if checked:
        # <summary> 아래에 빈 줄이 있어야 목록으로 그려진다.
        body += ["", "<details>", f"<summary>확인한 경로 {len(checked)}개</summary>", ""]
        body += [f"- {safe(c)}" for c in checked] + ["", "</details>"]
    if data["unverified"]:
        body += ["", "검증하지 못한 가정", ""] + [f"- {safe(u)}" for u in data["unverified"]]
    comments = [{"path": f["path"], "line": f["line"], "side": f["side"], "body": detail(f)} for f in inline]
    json.dump({"event": "COMMENT", "body": "\n".join(body), "comments": comments}, sys.stdout, ensure_ascii=False, indent=2)
    print()
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("pin", "check", "payload"):
        one = sub.add_parser(name)
        if name != "pin":
            one.add_argument("result", help="리뷰어가 쓴 결과 JSON")
        if name != "payload":
            one.add_argument("--repo", default=".", help="저장소 안의 아무 폴더 (기본: 지금 폴더)")
            one.add_argument("--head", help="리뷰받을 커밋. 빼면 지금 작업 트리")
        if name == "pin":
            one.add_argument("--base", help="견줄 기준. 빼면 기본 브랜치와 갈라진 지점")
        if name == "payload":
            one.add_argument("--no-inline", action="store_true", help="인라인 코멘트 없이 모두 본문에 싣는다")
    args = parser.parse_args()
    if args.command == "check":
        return check(args)
    if args.command == "payload":
        return payload(args)
    pinned = target(args.repo, args.base, args.head)
    if pinned["files"] == 0:
        print("바뀐 것이 없다. 리뷰를 맡기지 않는다", file=sys.stderr)
        return 1
    (Path(pinned["state"]) / "results").mkdir(parents=True, exist_ok=True)
    print(json.dumps(pinned, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
