#!/usr/bin/env python3
"""되돌리기 어려운 쓰기의 앞뒤 대조를 맡는다. 시스템을 부르지 않고 파일도 쓰지 않는다. 저장해 둔 파일만 읽는다.

    python3 guard.py fingerprint --plan 요청.json [...] --state 읽은값.json [...] [--ignore 키] [--exact-in 키]
    python3 guard.py check --approved 지문 --plan 요청.json [...] --state 다시읽은값.json [...] [--ignore 키] [--exact-in 키]
    python3 guard.py unchanged --before 읽은값.json --now 다시읽은값.json [--ignore 키] [--exact-in 키]
    python3 guard.py changes --before 읽은값.json --sent 요청.json [--partial] [--ignore 키] [--exact-in 키]
    python3 guard.py verify --sent 요청.json --read 쓴뒤읽은값.json [--before 읽은값.json] [--ignore 키] [--exact] [--exact-in 키]

fingerprint  승인받을 지문을 만든다. 모양은 `계획 8자-상태 8자` 다.
             앞은 --plan 파일들의 바이트에서, 뒤는 --state 파일들의 내용에서 나온다. 파일 이름과 순서는 보지 않는다.
             --state 가 JSON 이면 키 순서를 맞추고 아래처럼 값을 맞춘 뒤에 센다. JSON 이 아니면 바이트 그대로 센다.
check        실행 직전에 같은 계산을 다시 해 승인받은 지문과 견준다. --state 에는 방금 다시 읽은 파일을 준다.
unchanged    대상 하나를 계획 때 읽은 값과 방금 다시 읽은 값으로 견준다. 여러 건을 차례로 보낼 때 둘째 건부터 쓰기 직전에 쓴다.
changes      고치기 전 값과 보낼 값을 견줘 바뀌는 칸과, 고치기 전에는 값이 있었는데 요청에서 빠진 칸을 낸다.
verify       보낸 값이 쓴 뒤 다시 읽은 값에 그대로 들어 있는지 본다. --before 를 주면 요청이 바꾼 칸만 본다.
--ignore     그 이름의 키를 깊이와 상관없이 빼고 센다. 여러 번 줄 수 있다.
--exact-in   그 이름의 칸 안에서는 빈 값을 맞춰 주지 않는다. 안쪽 키가 칸 이름이 아니라 값인 자유 형식 칸에 쓴다. 여러 번 줄 수 있다.
--exact      verify 전체에서 빈 값을 맞춰 주지 않는다. 요청에 적은 키가 다시 읽은 값에 있어야 한다. 0 이 뜻을 갖는 수치에 쓴다.

값을 견줄 때 맞춰 주는 것: 시스템이 빼고 돌려주는 빈 값(null, false, 0, 빈 글자, 빈 목록, 빈 객체,
_UNSPECIFIED 로 끝나는 값), 글자로 돌아오는 숫자, 글자와 숫자만 든 목록의 순서.
verify 는 시스템이 더 채운 칸도 보지 않는다. 요청에 적은 빈 값은 다시 읽은 값에서도 비어 있어야 통과한다.
끝나는 값은 0 통과, 1 어긋난다, 2 견주지 않고 멈췄다.
"""
import argparse
import hashlib
import json
import re
import sys
import time
from pathlib import Path

FINGERPRINT = re.compile(r"[0-9a-f]{8}-[0-9a-f]{8}")
MISSING = object()


class Stop(Exception):
    """견주지 않고 멈춘다. error 값의 뜻은 references/guarded-write.md 의 표에 있다."""

    def __init__(self, error, message, **extra):
        super().__init__(message)
        self.result = {"ok": False, "error": error, "message": message, **extra}


def read_bytes(path):
    try:
        return Path(path).read_bytes()
    except OSError as error:
        raise Stop("invalid_input", f"읽지 못했다: {path}: {error}")


def read_object(path):
    try:
        value = json.loads(read_bytes(path).decode("utf-8-sig"))
    except (ValueError, UnicodeDecodeError) as error:
        raise Stop("invalid_input", f"JSON 으로 읽지 못했다: {path}: {error}")
    if not isinstance(value, dict):
        raise Stop("invalid_input", f"JSON 객체가 아니다: {path}. 대상 하나의 값만 담은 파일을 준다.")
    return value


def without(value, ignore):
    """이름이 ignore 에 든 키를 깊이와 상관없이 뺀다."""
    if isinstance(value, dict):
        return {key: without(item, ignore) for key, item in value.items() if key not in ignore}
    if isinstance(value, list):
        return [without(item, ignore) for item in value]
    return value


def state_value(path, ignore, exact):
    """상태 파일을 견줄 모양으로 읽는다. JSON 이 아니면 바이트 그대로 돌려준다."""
    raw = read_bytes(path)
    try:
        value = json.loads(raw.decode("utf-8-sig"))
    except (ValueError, UnicodeDecodeError):
        if ignore or exact:
            raise Stop("invalid_input", f"JSON 이 아닌 상태 파일에는 --ignore 와 --exact-in 을 쓸 수 없다: {path}")
        return raw
    return canon(without(value, ignore), exact=exact)


def state_bytes(path, ignore, exact):
    value = state_value(path, ignore, exact)
    return value if isinstance(value, bytes) else json.dumps(value, ensure_ascii=False, sort_keys=True).encode("utf-8")


def half(contents):
    digests = sorted(hashlib.sha256(content).hexdigest() for content in contents)
    return hashlib.sha256("\n".join(digests).encode("ascii")).hexdigest()[:8]


def fingerprint(plan, state, ignore, exact):
    return half(read_bytes(path) for path in plan) + "-" + half(state_bytes(path, ignore, exact) for path in state)


def state_age(state):
    """가장 오래된 상태 파일이 저장된 지 몇 초인지."""
    return int(time.time() - min(Path(path).stat().st_mtime for path in state))


def is_empty(value):
    return (value is None or value is False or value in ("", "0", [], {})
            or (isinstance(value, str) and value.endswith("_UNSPECIFIED")))


def canon(value, drop_empty=True, exact=frozenset()):
    """견줄 모양으로 바꾼다. 숫자는 글자로, 글자와 숫자만 든 목록은 정렬한다. drop_empty 면 객체 안의 빈 칸을 지운다.
    이름이 exact 에 든 칸은 그 안쪽의 빈 칸을 지우지 않는다."""
    if isinstance(value, dict):
        items = {key: canon(item, drop_empty and key not in exact, exact) for key, item in value.items()}
        return {key: item for key, item in items.items() if not (drop_empty and is_empty(item))}
    if isinstance(value, list):
        items = [canon(item, drop_empty, exact) for item in value]
        return sorted(items, key=str) if all(isinstance(item, (str, bool)) for item in items) else items
    if isinstance(value, bool):
        return value
    if isinstance(value, int):
        return str(value)
    if isinstance(value, float):
        return str(int(value)) if value.is_integer() else repr(value)
    return value


def same(left, right):
    return (is_empty(left) and is_empty(right)) or left == right


# 값 하나를 견주는 방식은 셋이다. strict 와 inner 두 값으로 가린다.
#   보통 칸            strict 거짓, inner 거짓. 빈 값끼리는 같게 보고 안쪽의 빈 칸도 지우고 견준다.
#   --exact-in 칸 자체  strict 거짓, inner 참.   칸이 통째로 빈 것은 없는 것과 같게 보되 안쪽의 빈 칸은 지우지 않는다.
#   그 안쪽, --exact    strict 참,   inner 참.   빈 값을 맞춰 주지 않는다. 요청에 적은 키가 읽은 값에 있어야 한다.
def alike(left, right, strict, inner, exact):
    """두 값이 같은 값인지."""
    left, right = canon(left, not inner, exact), canon(right, not inner, exact)
    return left == right if strict else same(left, right)


def covers(read, sent, strict, inner, exact):
    """read 에 sent 가 그대로 들어 있는지. 객체는 sent 에 적은 칸만 보고, 목록은 같은 길이로 원소마다 본다.
    read 는 canon(값, not inner) 으로, sent 는 빈 칸을 지우지 않은 모양으로 받는다."""
    if not strict and is_empty(canon(sent, not inner, exact)):
        return is_empty(read)
    if isinstance(sent, dict):
        return isinstance(read, dict) and all(
            (key in read or not inner) and covers(read.get(key), item, inner, inner or key in exact, exact)
            for key, item in sent.items())
    if isinstance(sent, list):
        return (isinstance(read, list) and len(read) == len(sent)
                and all(covers(r, s, inner, inner, exact) for r, s in zip(read, sent)))
    return read == sent


def join(path, key):
    return f"{path}.{key}" if path else key


def differing(left, right, path=""):
    """두 값에서 서로 다른 자리의 경로."""
    if isinstance(left, dict) and isinstance(right, dict):
        return [found for key in sorted(set(left) | set(right))
                for found in differing(left.get(key, MISSING), right.get(key, MISSING), join(path, key))]
    return [] if left is right or (MISSING not in (left, right) and left == right) else [path or "(전체)"]


def unchanged(before_path, now_path, ignore, exact):
    if Path(before_path).resolve() == Path(now_path).resolve():
        raise Stop("invalid_input", "--before 와 --now 가 같은 파일이다. 방금 다시 읽은 값은 새 파일에 저장해서 준다.")
    paths = differing(state_value(before_path, ignore, exact), state_value(now_path, ignore, exact))
    result = {"ok": not paths, "state_age_sec": state_age([now_path])}
    if paths:
        result.update(error="state_changed", changed=paths,
                      message="계획 때 읽은 뒤에 대상이 바뀌었다. 이 건은 보내지 않고 멈춘다.")
    return result


def changes(before, sent, partial, exact):
    rows, dropped = [], []

    def walk(b, s, path, strict, name):
        inner = strict or name in exact
        if isinstance(b, dict) and isinstance(s, dict):
            for key in sorted(set(b) | set(s)):
                if key in s:
                    walk(b.get(key), s[key], join(path, key), inner, key)
                elif not partial and (inner or not is_empty(canon(b[key], key not in exact, exact))):
                    dropped.append(join(path, key))
        elif not alike(b, s, strict, inner, exact):
            rows.append({"path": path, "before": b, "sent": s,
                         "cleared": not isinstance(s, (bool, int, float)) and s in (None, "", [], {})})

    walk(before, sent, "", False, None)
    result = {"ok": not dropped, "changes": rows, "dropped": dropped}
    if dropped:
        result.update(error="fields_dropped",
                      message="고치기 전에는 값이 있었는데 요청에 없는 칸이 있다. 요청에 없는 칸을 지우는 쓰기라면 그 값이 지워진다. "
                              "그대로 둘 칸은 고치기 전 값을 싣고, 지울 칸은 빈 값으로 적는다.")
    return result


def verify(sent, read, before, exact_all, exact):
    create = before is None
    wrong, checked = [], 0

    def walk(b, s, r, path, strict, name, present):
        nonlocal checked
        inner = strict or name in exact
        if not strict and is_empty(canon(b, not inner, exact)):
            b = None
        if isinstance(s, dict) and (s or not path) and (b is None or isinstance(b, dict)):
            for key, item in s.items():
                has = isinstance(r, dict) and key in r
                walk((b or {}).get(key), item, r[key] if has else None, join(path, key), inner, key, has)
            return
        if not create and alike(s, b, strict, inner, exact):
            return
        checked += 1
        if not ((present or not strict)
                and covers(canon(r, not inner, exact), canon(s, False, exact), strict, inner, exact)):
            wrong.append({"path": path, "sent": s, "read": r})

    walk(before, sent, read, "", exact_all, None, True)
    if not checked:
        raise Stop("nothing_to_verify", "견줄 칸이 없다. 요청이 비었거나 고치기 전 값과 같다. 통과로 세지 않는다.")
    result = {"ok": not wrong, "mode": "all_sent_fields" if create else "changed_fields", "checked": checked,
              "mismatches": wrong}
    if wrong:
        result.update(error="readback_mismatch", message="다시 읽은 값이 보낸 값과 다르다. 반영됐다고 말하지 않고 여기서 멈춘다.")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)

    def shared(command, ignore_help):
        command.add_argument("--ignore", action="append", default=[], metavar="KEY", help=ignore_help)
        command.add_argument("--exact-in", action="append", default=[], metavar="KEY",
                             help="그 안에서는 빈 값을 맞춰 주지 않을 칸 이름. 안쪽 키가 값인 자유 형식 칸에 쓴다")

    for name in ("fingerprint", "check"):
        command = commands.add_parser(name)
        command.add_argument("--plan", nargs="+", required=True, metavar="FILE", help="실행할 때 그대로 보낼 파일")
        command.add_argument("--state", nargs="+", required=True, metavar="FILE", help="대상을 읽어 저장한 파일")
        shared(command, "상태에서 뺄 키 이름. 읽을 때마다 달라지는 값에만 쓴다")
        if name == "check":
            command.add_argument("--approved", required=True, metavar="FINGERPRINT", help="사용자가 승인한 계획에 적힌 지문")
    command = commands.add_parser("unchanged")
    command.add_argument("--before", required=True, metavar="FILE", help="계획 때 읽어 둔 대상 하나의 값")
    command.add_argument("--now", required=True, metavar="FILE", help="쓰기 직전에 다시 읽은 같은 대상의 값")
    shared(command, "상태에서 뺄 키 이름. fingerprint 에 준 것과 같게 준다")
    command = commands.add_parser("changes")
    command.add_argument("--before", required=True, metavar="FILE", help="고치기 전에 읽은 값")
    command.add_argument("--sent", required=True, metavar="FILE", help="보낼 요청 본문")
    command.add_argument("--partial", action="store_true", help="요청에 없는 칸을 그대로 두는 쓰기다. 빠진 칸을 세지 않는다")
    shared(command, "견주지 않을 키 이름. 시스템이 채우는 칸에 쓴다")
    command = commands.add_parser("verify")
    command.add_argument("--sent", required=True, metavar="FILE", help="보낸 요청 본문")
    command.add_argument("--read", required=True, metavar="FILE", help="쓴 뒤에 다시 읽은 값")
    command.add_argument("--before", metavar="FILE", help="고치기 전에 읽은 값. 주면 요청이 바꾼 칸만 본다")
    command.add_argument("--exact", action="store_true", help="빈 값을 맞춰 주지 않는다. 요청에 적은 키가 다시 읽은 값에 있어야 한다")
    shared(command, "견주지 않을 키 이름. 요청에만 있고 다시 읽은 값에는 없는 칸에 쓴다")
    args = parser.parse_args()
    try:
        ignore, exact = set(args.ignore), frozenset(args.exact_in)
        if args.command in ("fingerprint", "check"):
            now = fingerprint(args.plan, args.state, ignore, exact)
            result = {"ok": True, "fingerprint": now, "state_age_sec": state_age(args.state)}
            if args.command == "check":
                if not FINGERPRINT.fullmatch(args.approved):
                    raise Stop("invalid_input", "--approved 가 지문의 모양(8자-8자)이 아니다.", given=args.approved)
                changed = [name for name, a, b in zip(("plan", "state"), args.approved.split("-"), now.split("-")) if a != b]
                if changed:
                    result = {"ok": False, "error": "fingerprint_mismatch", "changed": changed,
                              "approved": args.approved, "now": now,
                              "message": "승인받은 뒤에 계획이나 대상의 상태가 바뀌었다. 아무것도 보내지 않는다."}
        elif args.command == "unchanged":
            result = unchanged(args.before, args.now, ignore, exact)
        elif args.command == "changes":
            result = changes(without(read_object(args.before), ignore), without(read_object(args.sent), ignore),
                             args.partial, exact)
        else:
            before = without(read_object(args.before), ignore) if args.before else None
            result = verify(without(read_object(args.sent), ignore), without(read_object(args.read), ignore), before,
                            args.exact, exact)
        code = 0 if result["ok"] else 1
    except Stop as stop:
        result, code = stop.result, 2
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return code


if __name__ == "__main__":
    sys.exit(main())
