#!/usr/bin/env python3
"""린터가 낸 위반을 파일별 건수로 세어 기준 파일(JSON)과 견준다. 기준보다 늘면 실패한다.

    python3 baseline.py init  <기준 파일> --mode ceiling|exact -- <린터 명령>
    python3 baseline.py check <기준 파일> [--hint "고치는 방법"] -- <린터 명령>
    python3 baseline.py prune <기준 파일> [--since <기본 브랜치 커밋> [--then <그때 건수 JSON>]] -- <린터 명령>
    python3 baseline.py count -- <린터 명령>

린터를 돌리는 폴더(저장소나 패키지의 루트)에서 부른다. `--` 뒤의 명령을 직접 실행해 표준 출력을 읽는다.
종료 코드가 --ok(기본 0,1)에 없으면 린터가 죽은 것으로 보고 견주지 않는다. `--` 가 없으면 표준 입력을 읽고,
이때는 린터가 죽었는지 알 수 없다.

읽는 줄은 `파일:줄` 이나 `파일(줄,열)` 로 시작하는 줄이다. 다른 꼴의 줄과 이 폴더에 없는 파일을 가리키는
줄은 건너뛰고 몇 줄인지 알린다. 글자까지 같은 줄은 한 번만 센다.

기준 파일의 모양: {"mode": "ceiling" 또는 "exact", "counts": {"파일": 건수}}
  ceiling  늘 때만 실패한다. prune 은 --since(FETCH_HEAD 등)와 갈라진 뒤로 이 브랜치가 바꾼 파일만,
           이 브랜치가 줄인 만큼만 내린다. 갈라질 때부터 있던 여유분은 다른 브랜치가 쓰고 있을 수 있어
           남긴다. 그 여유분을 알려면 갈라진 커밋에서 count 로 뽑은 건수(--then)가 필요하다.
  exact    줄어도 실패한다. prune 은 전체를 지금 건수로 다시 쓴다.
init 은 기준 파일이 이미 있으면 쓰지 않고, prune 은 늘어난 파일이 하나라도 있으면 쓰지 않는다.
새 위반이 기준에 섞여 들어가는 길을 두지 않으려는 것이다.

종료 코드: 0 통과, 1 실패(늘었다, exact 인데 줄었다, 기준이 모두 지워진다), 2 쓸 수 없는 입력.
"""
import argparse
import json
import os
import re
import subprocess
import sys

HIT = re.compile(r"(?P<file>.+?)(?::\d+(?=[:\s,]|$)|\(\d+(?:,\d+)?\)(?=[:\s]|$))")
COLOR = re.compile(r"\x1b\[[0-9;]*m")
MODES = ("ceiling", "exact")
DEFAULT_HINT = "새로 생긴 위반을 고친다. 기준 파일의 숫자를 올리거나 줄을 더해 넘기지 않는다"


class Stop(Exception):
    """쓸 수 없는 입력이다. 종료 코드 2 로 끝낸다."""


def say(*lines):
    print(*lines, sep="\n", file=sys.stderr)


def read_hits(text):
    """린터 출력에서 {파일: [그 파일의 위반 줄]}, 건너뛴 줄, 그 가운데 위반처럼 생긴 줄을 뽑는다."""
    hits, skipped, lost, seen, root = {}, [], [], set(), os.path.realpath(".")
    for line in COLOR.sub("", text).splitlines():
        line = line.strip()
        if not line or line in seen:
            continue
        seen.add(line)
        match = HIT.match(line)
        path = match.group("file") if match else ""
        if os.path.isabs(path):
            path = os.path.relpath(os.path.realpath(path), root)
        if path:
            path = os.path.normpath(path).replace(os.sep, "/")
        if path and not path.startswith("../") and os.path.isfile(path):
            hits.setdefault(path, []).append(line)
        else:
            skipped.append(line)
            if match:
                lost.append(line)
    return hits, skipped, lost


def parse(text, name):
    """기준 파일을 읽는다. 같은 파일이 두 번 있거나 건수가 1 이상의 정수가 아니면 멈춘다."""
    def pairs(items):
        keys = set()
        for key, _ in items:
            if key in keys:
                raise Stop(f'{name}: "{key}" 가 두 번 있다. 한 줄만 남긴다')
            keys.add(key)
        return dict(items)

    try:
        data = json.loads(text, object_pairs_hook=pairs)
    except ValueError as error:
        raise Stop(f"{name} 을 JSON 으로 읽지 못했다: {error}")
    counts = data.get("counts") if isinstance(data, dict) else None
    if not isinstance(counts, dict) or data.get("mode") not in MODES:
        raise Stop(f'{name} 은 {{"mode": "ceiling" 또는 "exact", "counts": {{"파일": 건수}}}} 모양이어야 한다')
    for file, count in counts.items():
        if type(count) is not int or count < 1:
            raise Stop(f"{name}: {file} 의 건수가 1 이상의 정수가 아니다({count!r}). 위반이 없는 파일은 줄을 지운다")
    return data["mode"], counts


def write(path, mode, counts):
    with open(path, "w", encoding="utf-8") as file:
        json.dump({"mode": mode, "counts": dict(sorted(counts.items()))}, file, ensure_ascii=False, indent=2)
        file.write("\n")


def git(*args):
    return subprocess.run(["git", *args], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, encoding="utf-8")


def lower_changed(path, base, now, since, then_path):
    """ceiling 기준에서 이 브랜치가 바꾼 파일의 상한만 min(상한, 지금 건수 + 갈라질 때의 여유분) 으로 내린다."""
    found = git("merge-base", "HEAD", since)
    if found.returncode:
        raise Stop(
            f"HEAD 와 {since} 의 공통 조상을 찾지 못했다. --since 에는 기본 브랜치의 커밋을 준다."
            " 얕은 클론이면 git fetch --unshallow origin 으로 이력을 받은 뒤 다시 한다"
        )
    since = found.stdout.strip()
    diff = git("diff", "-z", "--name-only", "--no-renames", "--relative", since)
    new = git("ls-files", "-z", "--others", "--exclude-standard")
    changed = set((diff.stdout + new.stdout).split("\0"))
    old = git("show", f"{since}:./{os.path.relpath(path).replace(os.sep, '/')}")
    old_limits = parse(old.stdout, f"{since[:12]} 의 {path}")[1] if old.returncode == 0 else {}
    then = None
    if then_path:
        try:
            with open(then_path, encoding="utf-8") as file:
                then = json.load(file)
        except (OSError, ValueError) as error:
            raise Stop(f"--then 파일을 읽지 못했다: {error}")
        if not isinstance(then, dict):
            raise Stop("--then 파일은 count 가 찍은 {파일: 건수} 모양이어야 한다")
    result = {}
    for file, limit in base.items():
        if not os.path.isfile(file):
            continue
        if file in changed:
            room = 0
            if file in old_limits and git("cat-file", "-e", f"{since}:./{file}").returncode == 0:
                if then is None:
                    raise Stop(
                        f"{file} 은 갈라진 커밋({since[:12]}) 때도 기준에 있던 파일이라 그때 건수가 필요하다. 그 커밋을 임시"
                        " 폴더에 꺼내 거기서 `baseline.py count -- <린터 명령>` 의 출력을 파일로 받아 --then 에 준다"
                    )
                room = max(0, old_limits[file] - then.get(file, 0))
            limit = min(limit, now.get(file, 0) + room)
        if limit:
            result[file] = limit
    return result


def run_linter(command, ok):
    try:
        codes = {int(code) for code in ok.split(",")}
        done = subprocess.run(command, stdout=subprocess.PIPE, encoding="utf-8", errors="replace")
    except ValueError:
        raise Stop(f"--ok 는 0,1 처럼 쉼표로 이은 숫자다: {ok}")
    except OSError as error:
        raise Stop(f"린터를 실행하지 못했다: {error}")
    if done.returncode not in codes:
        raise Stop(
            f"린터가 종료 코드 {done.returncode} 로 끝나 위반 목록을 믿을 수 없다. 견주지 않았다."
            f" 위반이 있을 때 이 린터가 내는 코드라면 --ok 에 더한다(지금 {ok})"
        )
    return done.stdout


def main(argv):
    command = None
    if "--" in argv:
        command, argv = argv[argv.index("--") + 1:], argv[:argv.index("--")]
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("action", choices=("init", "check", "prune", "count"))
    parser.add_argument("baseline", nargs="?", help="기준 파일(JSON). count 에는 필요 없다")
    parser.add_argument("--mode", choices=MODES, help="init: ceiling 은 늘 때만 실패, exact 는 줄어도 실패")
    parser.add_argument("--hint", default=DEFAULT_HINT, help="check: 실패할 때 알릴 고치는 방법 한 문장")
    parser.add_argument("--since", help="prune(ceiling): 기본 브랜치의 커밋. 여기서 갈라진 뒤로 바꾼 파일만 내린다")
    parser.add_argument("--then", help="prune(ceiling): 갈라진 커밋에서 count 로 뽑은 건수 JSON")
    parser.add_argument("--allow-empty", action="store_true", help="prune: 기준이 모두 지워져도 쓴다")
    parser.add_argument("--ok", default="0,1", help="린터의 정상 종료 코드(기본 0,1)")
    args = parser.parse_args(argv)

    hits, skipped, lost = read_hits(run_linter(command, args.ok) if command else sys.stdin.read())
    now = {file: len(lines) for file, lines in hits.items()}
    if lost and not hits:
        raise Stop(
            f"위반처럼 생긴 줄이 {len(lost)}개인데 그 파일을 이 폴더에서 하나도 찾지 못했다. 위반 하나가 한 줄이고"
            f" `파일:줄` 로 시작하는 출력인지, 린터를 돌린 폴더에서 불렀는지 본다. 첫 줄: {lost[0]}"
        )
    if skipped:
        say(f"건너뛴 줄 {len(skipped)}개(`파일:줄` 로 시작하지 않거나 이 폴더에 없는 파일이다). 처음 3줄:",
            *(f"  {line}" for line in skipped[:3]))
    total = f"위반 {sum(now.values())}건, 파일 {len(now)}개"

    if args.action == "count":
        print(json.dumps(dict(sorted(now.items())), ensure_ascii=False, indent=2))
        return 0
    if not args.baseline:
        raise Stop("기준 파일 경로를 준다")
    if args.action == "init":
        if os.path.exists(args.baseline):
            raise Stop(f"{args.baseline} 이 이미 있다. init 은 처음 한 번만 쓴다. 다시 만들면 그 사이에 생긴 위반이 모두 기준에 들어간다")
        if not args.mode:
            raise Stop("--mode ceiling(늘 때만 실패) 이나 --mode exact(줄어도 실패) 를 고른다")
        write(args.baseline, args.mode, now)
        say(f"{args.baseline} 을 만들었다({args.mode}). {total}")
        return 0

    try:
        with open(args.baseline, encoding="utf-8") as file:
            mode, base = parse(file.read(), args.baseline)
    except FileNotFoundError:
        raise Stop(f"{args.baseline} 이 없다. 처음이면 init 으로 만든다")
    files = sorted(set(base) | set(now))
    up = [file for file in files if now.get(file, 0) > base.get(file, 0)]
    down = [f"  {file}: {base[file]} → {now.get(file, 0)}" for file in files if now.get(file, 0) < base.get(file, 0)]
    if up:
        for file in up:
            head = (f"위반이 기준 {base[file]}건에서 {now[file]}건으로 늘었다" if file in base
                    else f"기준에 없는 파일에 위반이 {now[file]}건 있다(기준에 없는 파일의 상한은 0 이다)")
            say(f"{file}: {head}. 이 파일의 위반 전체다:", *(f"  {line}" for line in hits[file]))
        say(f"고치는 방법: {args.hint}")
        if down and any(file not in base for file in up):
            say("파일을 옮겼거나 코드를 다른 파일로 떼어 냈으면 같은 커밋에서 옛 경로의 건수를 새 경로로 옮겨 적는다.")
        if args.action == "prune":
            say("늘어난 파일이 있어 기준 파일을 쓰지 않았다.")
        return 1

    if args.action == "check":
        if down and mode == "exact":
            say("위반이 기준보다 줄었다. prune 으로 기준을 내려 같이 커밋한다:", *down)
            return 1
        if down:
            say("기준보다 줄어든 파일이 있다. prune 으로 기준을 내릴 수 있다:", *down)
        say(f"{total}. 기준({mode})을 넘지 않는다.")
        return 0

    if mode == "exact":
        result = now
    elif not args.since:
        raise Stop(
            "ceiling 기준은 이 브랜치가 바꾼 파일만 내린다. git fetch origin <기본 브랜치> 를 한 뒤"
            " --since FETCH_HEAD 를 준다"
        )
    else:
        result = lower_changed(args.baseline, base, now, args.since, args.then)
    if base and not result and not args.allow_empty:
        say("기준이 모두 지워진다. 린터가 모든 파일을 끝까지 읽었는지 확인하고, 맞으면 --allow-empty 를 붙여 다시 돌린다.")
        return 1
    lowered = [f"  {file}: {base[file]} → {result.get(file, 0)}" for file in sorted(base) if result.get(file, 0) < base[file]]
    write(args.baseline, mode, result)
    say(f"{args.baseline} 을 다시 썼다({mode}). {total}. 내린 파일 {len(lowered)}개:" if lowered
        else f"{args.baseline} 에서 내릴 것이 없다({mode}). {total}.", *lowered)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except Stop as stop:
        say(str(stop))
        sys.exit(2)
