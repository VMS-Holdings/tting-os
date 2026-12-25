#!/usr/bin/env python3
"""결정 기록 저장소를 만들고, 코드 저장소에 잇고, 세션을 시작할 때 요약하고, 정리할 때인지 점검한다.

    python3 scripts/logrepo.py new <이름> [--root 폴더] [--title 제목] [--about "한 줄"] [--work "브랜치, 티켓"]
    python3 scripts/logrepo.py link <저장소> [--into 코드 저장소 폴더]
    python3 scripts/logrepo.py brief <저장소>
    python3 scripts/logrepo.py check <저장소> [--links]
    python3 scripts/logrepo.py list <저장소> [상태 ...]

new    <root>/<이름> 에 원격 없는 git 저장소를 만든다. README.md, board.md, notes/, refs/ 를 두고 첫 커밋을 하고,
       커밋에 세션을 남기는 훅을 걸고, <root>/README.md 의 저장소 목록에 한 줄 더한다. root 의 기본은 ~/decision-logs 다.
link   코드 저장소(워크트리)의 .context/<이름> 에 심볼릭 링크를 건다. .context/ 가 무시되지 않으면
       git 공용 폴더의 info/exclude 에 더한다. 커밋되지 않고 그 저장소의 모든 워크트리가 같이 쓴다.
brief  그동안 바뀐 것(커밋), board.md 의 다음 할 일, 다시 볼 날이 지난 결정, 커밋 안 된 변경을 몇 줄로 낸다.
       기준점은 이 세션의 마지막 커밋이고, 없으면 board.md 를 마지막으로 고친 커밋이다.
       세션 시작 문서가 기준을 10% 넘게 넘었으면 한 줄로 알린다.
check  아무것도 고치지 않고 보여 주기만 한다. 세션 시작 문서의 크기, 큰 문서, 깨진 참조, 머리말,
       오래 안 고친 living 문서, 커밋 안 된 변경, 다시 볼 날이 지난 결정을 보고 판정을 낸다.
       --links 는 깨진 참조만 보고, 하나라도 있으면 종료 코드 1 로 끝난다.
list   문서마다 status, updated, 경로, 머리말의 summary 를 한 줄씩 낸다. 상태를 주면 그 상태의 문서만 낸다.

기준은 board 10KB, README 30KB, 그 밖의 문서 30KB 이고 status 는 아래 STATUSES 다.
저장소마다 다르게 쓰려면 그 저장소 README.md 의 머리말에 적는다. 적힌 값이 기본값보다 우선한다.
    board_kb: 15
    readme_kb: 30
    doc_kb: 50
    statuses: living current draft published original record stub parked

깨진 참조로 세는 것: `.context/<이름>/…` 경로, 마크다운 링크 `](경로)`, 백틱 안에서 저장소의 맨 위 폴더로 시작하는 .md · .html 경로.
세지 않는 것: `deleted-*.md`(지운 문서의 색인) 안, ~~취소선~~ 안, `_archive/` 안, `…` `{` `*` `<` 가 든 자리 표기.

잘못 불렀거나 할 수 없으면 까닭을 적고 종료 코드 2 로 끝난다.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
from datetime import date, timedelta
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = "~/decision-logs"
BOARD_KB, README_KB, DOC_KB = 10, 30, 30   # 기준 크기. 세션 시작 문서(README, board)의 합은 둘을 더한 값으로 본다
STALE_DAYS = 14
STATUSES = "living current draft published original record stub"
SESSION_VARS = ("CLAUDE_CODE_SESSION_ID", "CODEX_SESSION_ID", "CODEX_THREAD_ID")   # commit-msg 훅과 같게 둔다
DUE = re.compile(r"다시 볼 날:?\s*(\d{4}-\d{2}-\d{2})")
FRONT = re.compile(r"\A---\n(.*?)\n---\n", re.S)
INDEX_ROW = "| 폴더 | 무슨 일 |"
INDEX_HEAD = """# 결정 기록 저장소 목록

이 폴더는 AI 세션이 일마다 만든 결정 기록 저장소(로컬 git 저장소)의 모음이다. 일의 결정과 근거를 쌓아 다음 세션이 이어 쓴다.
이 컴퓨터에만 있고 어디에도 올라가지 않는다. 지워도 다른 곳에는 영향이 없지만 그 일에 쌓인 기록은 사라진다.
세션은 시작할 때 이 목록에서 지금 하는 일이 어느 저장소의 일인지 찾는다. 저장소를 만들거나 끝낼 때 한 줄씩 고친다.

| 폴더 | 무슨 일 | 이어진 작업(브랜치, 티켓) | 상태 |
|---|---|---|---|
"""


def fail(message):
    print(f"logrepo: {message}", file=sys.stderr)
    sys.exit(2)


def git(where, *args, must=False):
    result = subprocess.run(["git", "-C", str(where), *args], capture_output=True, text=True)
    if must and result.returncode:
        fail(f"git {' '.join(args)}: {result.stderr.strip() or result.stdout.strip()}")
    return result


def open_repo(path):
    repo = Path(path).expanduser().resolve()
    if not (repo / ".git").exists() or not (repo / "README.md").is_file():
        fail(f"결정 기록 저장소가 아니다(.git 과 README.md 가 있어야 한다): {repo}")
    return repo


def kb(size):
    return f"{size / 1024:.1f}KB"


def front(text):
    """머리말의 키와 값. 머리말이 없으면 None."""
    head = FRONT.match(text)
    return dict(re.findall(r"(?m)^(\w+):[ \t]*(.*?)[ \t]*$", head.group(1))) if head else None


def read_docs(repo):
    docs = []
    for path in sorted(repo.rglob("*.md")):
        rel = path.relative_to(repo)
        if ".git" not in rel.parts and "_archive" not in rel.parts:
            docs.append((rel, path.read_text(encoding="utf-8", errors="replace")))
    return docs


def settings(repo):
    """README 머리말에 적힌 기준. 없거나 숫자가 아니면 기본값."""
    keys = front((repo / "README.md").read_text(encoding="utf-8", errors="replace")) or {}

    def size(key, default):
        try:
            return float(keys[key]) * 1024
        except (KeyError, ValueError):
            return default * 1024

    return {"board": size("board_kb", BOARD_KB), "readme": size("readme_kb", README_KB),
            "doc": size("doc_kb", DOC_KB), "statuses": set((keys.get("statuses") or STATUSES).split())}


def start_levels(repo, limit):
    """세션 시작 문서의 (이름, 크기, 기준) 과 기준을 넘은 정도."""
    sizes = {name: (repo / f"{name}.md").stat().st_size if (repo / f"{name}.md").is_file() else 0
             for name in ("README", "board")}
    rows = [("README", sizes["README"], limit["readme"]), ("board", sizes["board"], limit["board"]),
            ("README 와 board 의 합", sum(sizes.values()), limit["readme"] + limit["board"])]
    over = [row for row in rows if row[1] > row[2] * 1.1]
    near = [row for row in rows if row[2] < row[1] <= row[2] * 1.1]
    return rows, over, near


def cmd_new(args):
    if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", args.name):
        fail(f"이름은 영어 소문자, 숫자, - 로 짓는다: {args.name!r}")
    if shutil.which("git") is None:
        fail("git 이 없다. 먼저 설치한다")
    root = Path(args.root).expanduser()
    repo = root / args.name
    if repo.exists():
        fail(f"이미 있다: {repo}. 이어 쓰려면 brief 를 돌린다")
    index = root / "README.md"
    if index.exists() and INDEX_ROW not in index.read_text(encoding="utf-8", errors="replace"):
        fail(f"{index} 가 저장소 목록이 아니다. 결정 기록 저장소만 모으는 폴더를 --root 로 준다")
    templates = {target: HERE.parent / "references" / f"{target}.template.md" for target in ("README", "board")}
    for template in templates.values():
        if not template.is_file():
            fail(f"틀 파일이 없다: {template}")
    for key in ("user.name", "user.email"):
        if not subprocess.run(["git", "config", "--get", key], capture_output=True, text=True).stdout.strip():
            fail(f"git 설정 {key} 값이 비어 있어 커밋할 수 없다. git config --global {key} 로 먼저 정한다")
    fill = {"title": args.title or args.name, "date": date.today().isoformat(),
            "about": args.about or "(이 일이 무엇인지 한두 줄로 쓴다)",
            "work": args.work or "(브랜치나 티켓이 생기면 적는다)"}
    (repo / "notes").mkdir(parents=True)
    (repo / "refs").mkdir()
    for target, template in templates.items():
        text = template.read_text(encoding="utf-8")
        for key, value in fill.items():
            text = text.replace("{{" + key + "}}", value)
        (repo / f"{target}.md").write_text(text, encoding="utf-8")
    git(repo, "init", "-q", must=True)
    hooked = not git(repo, "config", "--get", "core.hooksPath").stdout.strip()
    if hooked:
        hook = repo / ".git" / "hooks" / "commit-msg"
        hook.parent.mkdir(exist_ok=True)
        shutil.copyfile(HERE / "commit-msg", hook)
        hook.chmod(0o755)
    git(repo, "add", "README.md", "board.md", must=True)
    git(repo, "commit", "-q", "-m", "결정 기록 저장소를 만듦", must=True)
    listed = index.read_text(encoding="utf-8") if index.exists() else INDEX_HEAD
    row = f"| `{args.name}` | {args.about or ''} | {args.work or ''} | 진행 중 |\n"
    index.write_text(listed + ("" if listed.endswith("\n") else "\n") + row, encoding="utf-8")
    print(f"만들었다: {repo}")
    print(f"저장소 목록에 한 줄 더했다: {index}")
    if not hooked:
        print("core.hooksPath 가 따로 정해져 있어 세션을 남기는 훅은 걸지 않았다. README 운영 규칙의 Session-Id 줄을 지운다.")
    print("다음: README.md 의 설명과 「이어진 작업」, board.md 의 「지금 상태」와 「다음 할 일」을 사용자에게 들은 것으로 채우고 커밋한다.")


def cmd_link(args):
    repo = open_repo(args.repo)
    top = git(Path(args.into).expanduser().resolve(), "rev-parse", "--show-toplevel")
    if top.returncode:
        fail(f"--into 는 git 저장소(워크트리) 안이어야 한다: {args.into}")
    top = Path(top.stdout.strip())
    if top == repo:
        fail("결정 기록 저장소 자신에게는 걸지 않는다. --into 로 코드 저장소를 준다")
    context = top / ".context"
    if context.is_symlink():
        fail(f"{context} 자체가 심볼릭 링크다. .gitignore 의 `.context/` 는 진짜 폴더만 무시하니, 폴더로 바꾼 뒤 다시 한다")
    context.mkdir(exist_ok=True)
    link = context / repo.name
    if link.is_symlink() or link.exists():
        if link.resolve() != repo:
            fail(f"{link} 가 이미 다른 것을 가리킨다: {link.resolve()}")
        print(f"이미 걸려 있다: {link}")
    else:
        link.symlink_to(repo, target_is_directory=True)
        print(f"걸었다: {link} → {repo}")
    if git(top, "check-ignore", "-q", f".context/{repo.name}").returncode:
        common = Path(git(top, "rev-parse", "--git-common-dir", must=True).stdout.strip())
        exclude = (common if common.is_absolute() else top / common) / "info" / "exclude"
        exclude.parent.mkdir(exist_ok=True)
        with exclude.open("a", encoding="utf-8") as handle:
            handle.write("\n.context/\n")
        print(f"이 저장소가 .context/ 를 무시하지 않아 {exclude} 에 더했다. 커밋되지 않는다.")


def next_steps(repo):
    board = repo / "board.md"
    lines, on = [], False
    for line in board.read_text(encoding="utf-8", errors="replace").splitlines() if board.is_file() else []:
        if line.startswith("## "):
            on = "다음 할 일" in line
        elif on and line.strip() and not line.lstrip().startswith("<!--"):
            lines.append(line.rstrip())
    return lines


def overdue(repo):
    today, found = date.today().isoformat(), []
    for path in [repo / "board.md"] + sorted((repo / "decisions").rglob("*.md")):
        if path.is_file():
            for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
                match = DUE.search(line)
                if match and match.group(1) <= today:
                    found.append(f"{match.group(1)}  {path.relative_to(repo)}: {line.strip(' |-*')[:110]}")
    return sorted(found)


def cmd_brief(args):
    repo = open_repo(args.repo)
    base, label = "", ""
    for name in SESSION_VARS:
        if os.environ.get(name) and not base:
            base = git(repo, "log", "-1", "--format=%H", "-F", f"--grep=Session-Id: {os.environ[name]}").stdout.strip()
            label = "이 세션의 마지막 커밋 뒤"
    if not base:
        base = git(repo, "log", "-1", "--format=%H", "--", "board.md").stdout.strip()
        label = "board.md 를 마지막으로 고친 뒤"
    span = [f"{base}..HEAD"] if base else ["--since=1.day"]
    log = git(repo, "log", "--date=format:%m-%d %H:%M", *span,
              "--format=%ad%x09%(trailers:key=Session-Id,valueonly,separator=%x2C)%x09%s").stdout.splitlines()
    print(f"[결정 기록 · {repo.name}] {repo}")
    if log:
        print(f"그동안 바뀐 것 ({label if base else '최근 하루'}, 커밋 {len(log)}개, 최근 순)")
        for line in log[:8]:
            when, session, subject = (line.split("\t") + ["", ""])[:3]
            print(f"  {when} [{session[:8] or '-'}] {subject[:100]}")
        if len(log) > 8:
            print(f"  … 나머지 {len(log) - 8}개는 git log 로 본다")
    else:
        print(f"그동안 바뀐 것 없음 ({label if base else '최근 하루'})")
    steps = next_steps(repo)
    if steps:
        print("다음 할 일 (board.md)")
        print("\n".join(f"  {line[:110]}" for line in steps[:6]))
    due = overdue(repo)
    if due:
        print(f"다시 볼 날이 지난 결정 {len(due)}개. 사용자에게 알리고 같이 검토한다. 바로 바꾸지 않는다")
        print("\n".join(f"  {line}" for line in due[:5]))
    dirty = git(repo, "status", "--porcelain").stdout.splitlines()
    if dirty:
        print(f"커밋 안 된 변경 {len(dirty)}개. 다른 세션이 고치는 중일 수 있으니 건드리지 않는다")
        print("\n".join(f"  {line}" for line in dirty[:6]))
    over = start_levels(repo, settings(repo))[1]
    if over:
        shown = ", ".join(f"{name} {kb(size)}(기준 {kb(limit)})" for name, size, limit in over)
        print(f"세션 시작 문서가 기준을 10% 넘게 넘었다: {shown}. 사용자에게 정리를 한 번 제안한다")


def broken_links(repo, docs):
    tops = {path.name for path in repo.iterdir() if path.is_dir() and path.name != ".git"}
    checked, broken = 0, []
    for rel, text in docs:
        if rel.name.startswith("deleted-"):
            continue
        text = re.sub(r"~~[^\n]*?~~", "", text)
        found = {}
        for match in re.finditer(r"\.context/" + re.escape(repo.name) + r"/([^\s)`\"'|,]+)", text):
            target = match.group(1).rstrip(".,)")
            found[f".context/{repo.name}/{target}"] = [target]
        for match in re.finditer(r"\]\(([^)#\s]+\.(?:md|html|sql|sh|py|csv|json|txt))\)", text):
            if not re.match(r"[a-z]+:|/", match.group(1)):
                found[match.group(1)] = [str(rel.parent / match.group(1)), match.group(1)]
        for match in re.finditer(r"`([A-Za-z0-9_][^`\s]*/[^`\s]*\.(?:md|html))`", text):
            if match.group(1).split("/")[0] in tops:
                found[match.group(1)] = [str(rel.parent / match.group(1)), match.group(1)]
        for shown, candidates in found.items():
            if re.search(r"[…{*<]", shown):
                continue
            checked += 1
            if not any((repo / os.path.normpath(candidate)).exists() for candidate in candidates):
                broken.append(f"{rel} → {shown}")
    return checked, broken


def cmd_check(args):
    repo = open_repo(args.repo)
    docs = read_docs(repo)
    checked, broken = broken_links(repo, docs)
    if args.links:
        if broken:
            print("\n".join(f"  {line}" for line in broken))
        print(f"참조 검사 {checked}건, 깨짐 {len(broken)}건")
        sys.exit(1 if broken else 0)

    limit = settings(repo)
    readme_text = (repo / "README.md").read_text(encoding="utf-8", errors="replace")
    cutoff = (date.today() - timedelta(days=STALE_DAYS)).isoformat()
    big, bare, no_status, odd, stale = [], [], [], [], []
    for rel, text in docs:
        size = len(text.encode("utf-8"))
        if size > limit["doc"] and str(rel) not in ("README.md", "board.md"):
            noted = str(rel) in readme_text or rel.name in readme_text
            big.append(f"{kb(size)}  {rel}" + ("" if noted else "  ← README 에 「필요할 때만 연다」 안내가 없다"))
        keys = front(text)
        if keys is None:
            bare.append(str(rel))
            continue
        status, updated = (keys.get("status") or "").split(" ")[0], keys.get("updated", "")
        if not status:
            no_status.append(str(rel))
        elif status not in limit["statuses"]:
            odd.append(f"{rel} ({status})")
        elif status == "living" and re.fullmatch(r"\d{4}-\d{2}-\d{2}", updated) and updated < cutoff:
            stale.append(f"{updated}  {rel}")
    rows, over, near = start_levels(repo, limit)
    dirty = git(repo, "status", "--porcelain").stdout.splitlines()
    due = overdue(repo)
    unlisted = [line for line in big if "←" in line]

    def show(title, lines, most=10):
        print(title)
        print("".join(f"     {line}\n" for line in lines[:most]), end="")

    print(f"결정 기록 저장소 점검: {repo.name} ({date.today()})\n")
    print("1. 세션 시작 문서  " + " · ".join(f"{name} {kb(size)}(기준 {kb(top)})" for name, size, top in rows))
    show(f"2. {kb(limit['doc'])} 넘는 문서  {len(big)}개", big)
    show(f"3. 깨진 참조  {len(broken)}건 (검사 {checked}건)", broken, 20)
    show(f"4. 머리말  없음 {len(bare)}개 · status 없음 {len(no_status)}개 · 목록 밖 status {len(odd)}개", bare + no_status + odd)
    show(f"5. 오래 안 고친 living 문서({STALE_DAYS}일 넘음)  {len(stale)}개", sorted(stale))
    show(f"6. 커밋 안 된 변경  {len(dirty)}개", dirty)
    show(f"7. 다시 볼 날이 지난 결정  {len(due)}개", due, 5)

    if over:
        print(f"\n판정: 정리할 때다 (기준을 10% 넘게 넘음: {', '.join(row[0] for row in over)})")
    elif near:
        print(f"\n판정: 곧 정리할 때다 (기준 근처: {', '.join(row[0] for row in near)})")
    else:
        print("\n판정: 아직 괜찮다")
    fix = [f"깨진 참조 {len(broken)}건"] * bool(broken) + [f"README 에 안내 없는 큰 문서 {len(unlisted)}개"] * bool(unlisted)
    fix += [f"머리말이 없거나 목록 밖인 문서 {len(bare + no_status + odd)}개"] * bool(bare + no_status + odd)
    if fix:
        print(f"고칠 것: {', '.join(fix)}")
    if due:
        print(f"볼 것: 다시 볼 날이 지난 결정 {len(due)}개. 사용자에게 알리고 같이 검토한다. 바로 바꾸지 않는다")
    if dirty:
        print("참고: 커밋 안 된 변경은 다른 세션이 고치는 중일 수 있다. 정리할 때 건드리지 않는다")


def cmd_list(args):
    repo = open_repo(args.repo)
    shown = summarized = 0
    for rel, text in read_docs(repo):
        keys = front(text) or {}
        status = (keys.get("status") or "-").split(" ")[0]
        if args.status and status not in args.status:
            continue
        summary = keys.get("summary", "")
        shown += 1
        summarized += bool(summary)
        print(f"{status:<9} {keys.get('updated') or '-':<10} {rel}" + (f"  · {summary}" if summary else ""))
    print(f"문서 {shown}개, summary 있는 문서 {summarized}개")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command")
    new = commands.add_parser("new")
    new.add_argument("name")
    new.add_argument("--root", default=ROOT)
    new.add_argument("--title")
    new.add_argument("--about")
    new.add_argument("--work")
    link = commands.add_parser("link")
    link.add_argument("repo")
    link.add_argument("--into", default=".")
    brief = commands.add_parser("brief")
    brief.add_argument("repo")
    check = commands.add_parser("check")
    check.add_argument("repo")
    check.add_argument("--links", action="store_true")
    listing = commands.add_parser("list")
    listing.add_argument("repo")
    listing.add_argument("status", nargs="*")
    args = parser.parse_args()
    if not args.command:
        parser.print_help()
        sys.exit(2)
    {"new": cmd_new, "link": cmd_link, "brief": cmd_brief, "check": cmd_check, "list": cmd_list}[args.command](args)


if __name__ == "__main__":
    main()
