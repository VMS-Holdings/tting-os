#!/usr/bin/env python3
"""후보 목록에서 무작위로 뽑고, 나중에 대조할 기록을 JSON 으로 낸다.

    python3 draw.py --count 3 --file 후보.txt --out 기록.json
    python3 draw.py --count all --file 후보.txt                    전원의 순서를 정한다
    python3 draw.py --count 1 --redraw 기록.json --out 기록2.json   앞서 뽑힌 사람을 빼고 더 뽑는다
    python3 draw.py --check 기록.json --file 후보.txt               기록과 목록을 대조한다

목록은 한 줄에 하나다. --file 이 없으면 표준 입력에서 읽는다. 네트워크를 쓰지 않는다.
뽑기는 운영체제 난수로 하는 비복원 추출이다. 예측할 수 없고, 같은 입력으로 다시 돌려도 같은 결과가 나오지 않는다.
지문은 표기를 맞춘 후보(NFC, 공백 정리)를 코드포인트 순으로 정렬해 줄바꿈으로 이은 UTF-8 글의 SHA-256 이다.
후보 목록만으로 정해지고 당첨자와는 무관하다.
끝나는 값은 0 뽑았다(대조가 맞다), 1 대조가 어긋난다, 2 뽑지 않고 멈췄다.
"""
import argparse
import hashlib
import json
import secrets
import sys
import unicodedata
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path

METHOD = "secrets.SystemRandom().sample (운영체제 난수, 비복원 추출)"


class Stop(Exception):
    """뽑지 않고 멈춘다. error 값의 뜻은 SKILL.md 의 표에 있다."""

    def __init__(self, error, message, **extra):
        super().__init__(message)
        self.result = {"ok": False, "error": error, "message": message, **extra}


def read_text(path):
    try:
        raw = sys.stdin.buffer.read() if path == "-" else Path(path).read_bytes()
        return raw.decode("utf-8-sig")
    except (OSError, UnicodeDecodeError) as error:
        raise Stop("invalid_input", f"읽지 못했다: {path}: {error}")


def loose(name):
    """대소문자, 띄어쓰기, 전각과 반각, 보이지 않는 글자만 다른 이름을 같은 값으로 만든다."""
    folded = unicodedata.normalize("NFKC", name).casefold()
    return "".join(ch for ch in folded if not ch.isspace() and unicodedata.category(ch) != "Cf")


def read_names(path):
    """한 줄에 하나인 목록을 읽는다. 표기를 맞춘 이름들과 빈 줄의 수를 돌려준다."""
    lines = [" ".join(unicodedata.normalize("NFC", line).split()) for line in read_text(path).splitlines()]
    names = [line for line in lines if loose(line)]
    return names, len(lines) - len(names)


def read_record(path):
    try:
        record = json.loads(read_text(path))
        lists = all(isinstance(record[key], list) and all(isinstance(name, str) for name in record[key])
                    for key in ("candidates", "winners"))
        if not lists or not isinstance(record["candidates_sha256"], str):
            raise TypeError
    except (ValueError, KeyError, TypeError):
        raise Stop("invalid_input", f"추첨 기록으로 읽을 수 없다: {path}")
    return record


def fingerprint(candidates):
    return hashlib.sha256("\n".join(sorted(candidates)).encode("utf-8")).hexdigest()


def pool(names, excluded, exact):
    """중복을 한 번으로 세고 제외할 이름을 뺀다. 표기만 다른 이름이 섞여 있으면 멈춘다."""
    unique = list(dict.fromkeys(names))
    if not exact:
        groups = {}
        for name in dict.fromkeys(unique + excluded):
            groups.setdefault(loose(name), []).append(name)
        similar = [group for group in groups.values() if len(group) > 1]
        if similar:
            raise Stop("similar_candidates", "표기만 다른 이름이 있어 뽑지 않았다. 같은 사람인지 사용자가 확인한다.",
                       similar=similar)
    gone = set(excluded)
    return unique, [name for name in unique if name not in gone]


def draw(names, blank, excluded, count, allow_fewer, exact, out, previous=None):
    """count 가 None 이면 후보 전원을 뽑는다. 멈출 까닭이 없을 때만 난수를 쓴다."""
    unique, candidates = pool(names, excluded, exact)
    if not candidates:
        raise Stop("no_candidates", "뽑을 후보가 없다.", input_count=len(names), excluded_count=len(unique))
    wanted = count or len(candidates)
    if wanted > len(candidates) and not allow_fewer:
        raise Stop("insufficient_candidates", "후보가 뽑을 수보다 적다. 전원을 뽑을지 수를 줄일지 사용자가 정한다.",
                   candidate_count=len(candidates), requested=wanted)
    try:
        file = open(out, "x", encoding="utf-8") if out else None
    except OSError as error:
        raise Stop("record_not_writable", f"기록 파일을 새로 만들 수 없어 뽑지 않았다: {error}")
    winners = secrets.SystemRandom().sample(candidates, min(wanted, len(candidates)))
    record = {
        "ok": True,
        "draw_id": secrets.token_hex(6),
        "drawn_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "method": METHOD,
        "previous_draw_id": previous,
        "input_count": len(names),
        "blank_lines": blank,
        "duplicates_removed": len(names) - len(unique),
        "duplicated": sorted(name for name, seen in Counter(names).items() if seen > 1),
        "excluded_count": len(unique) - len(candidates),
        "excluded_not_found": sorted(set(excluded) - set(unique)),
        "candidate_count": len(candidates),
        "requested": wanted,
        "winner_count": len(winners),
        "winners": winners,
        "candidates_sha256": fingerprint(candidates),
        "candidates": sorted(candidates),
    }
    if not file:
        return {**record, "saved_to": None}
    try:
        with file:
            file.write(json.dumps(record, ensure_ascii=False, indent=2) + "\n")
    except OSError as error:
        print(f"기록 파일에 쓰지 못했다. 아래 출력이 하나뿐인 기록이다: {error}", file=sys.stderr)
        return {**record, "saved_to": None}
    del record["candidates"]  # 후보 전체는 파일에 있다. 화면에는 발표에 쓸 값만 낸다
    return {**record, "saved_to": out}


def check(record, names, excluded):
    """기록이 앞뒤가 맞는지 본다. names 를 주면 그 목록이 기록의 후보와 같은지도 본다."""
    candidates, winners, problems = record["candidates"], record["winners"], []
    if fingerprint(candidates) != record["candidates_sha256"]:
        problems.append("기록의 후보 목록이 기록의 지문과 맞지 않는다")
    if len(set(winners)) != len(winners) or not set(winners) <= set(candidates):
        problems.append("당첨자가 겹치거나 후보 목록에 없는 이름이다")
    if (record.get("candidate_count"), record.get("winner_count")) != (len(candidates), len(winners)):
        problems.append("기록에 적힌 수가 목록의 길이와 다르다")
    result = {"draw_id": record.get("draw_id"), "drawn_at": record.get("drawn_at"),
              "candidate_count": len(candidates), "winners": winners,
              "candidates_sha256": record["candidates_sha256"]}
    if names is not None:
        listed = set(pool(names, excluded, True)[1])
        result["list_sha256"] = fingerprint(listed)
        if result["list_sha256"] != record["candidates_sha256"]:
            problems.append("건넨 목록의 지문이 기록의 지문과 다르다")
            result["only_in_list"] = sorted(listed - set(candidates))
            result["only_in_record"] = sorted(set(candidates) - listed)
    return {"ok": not problems, **result, "problems": problems}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--count", help="뽑을 수. all 이면 후보 전원을 뽑아 순서를 정한다")
    parser.add_argument("--file", help="후보 목록 파일. 없으면 표준 입력에서 읽는다")
    parser.add_argument("--exclude-file", help="후보에서 뺄 이름의 목록 파일")
    parser.add_argument("--redraw", metavar="RECORD", help="이 기록의 후보에서 그 당첨자를 빼고 더 뽑는다")
    parser.add_argument("--check", metavar="RECORD", help="기록이 앞뒤가 맞는지, --file 의 목록과 같은지 본다")
    parser.add_argument("--out", help="기록을 쓸 새 파일. 이미 있으면 뽑지 않는다")
    parser.add_argument("--allow-fewer", action="store_true", help="후보가 모자라면 전원을 뽑는다. 사용자가 승인했을 때만 붙인다")
    parser.add_argument("--exact", action="store_true", help="표기만 다른 이름을 다른 사람으로 본다. 사용자가 확인했을 때만 붙인다")
    args = parser.parse_args()
    try:
        excluded = read_names(args.exclude_file)[0] if args.exclude_file else []
        if args.check:
            names = read_names(args.file)[0] if args.file else None
            result = check(read_record(args.check), names, excluded)
            code = 0 if result["ok"] else 1
        else:
            if args.count != "all" and not (args.count and args.count.isdecimal() and int(args.count) >= 1):
                raise Stop("invalid_count", "뽑을 수(--count)는 1 이상의 정수이거나 all 이다.", given=args.count)
            count = None if args.count == "all" else int(args.count)
            if args.redraw:
                if args.file or args.exclude_file:
                    raise Stop("invalid_input", "--redraw 는 기록의 후보와 당첨자를 쓴다. 목록 파일과 함께 쓰지 않는다.")
                record = read_record(args.redraw)
                if not check(record, None, [])["ok"]:
                    raise Stop("record_mismatch", "기록의 후보나 당첨자가 앞뒤가 맞지 않아 이어 뽑지 않았다.")
                result = draw(record["candidates"], 0, record["winners"], count, args.allow_fewer, True,
                              args.out, record.get("draw_id"))
            else:
                if not args.file and sys.stdin.isatty():
                    raise Stop("invalid_input", "후보 목록이 없다. --file 로 주거나 표준 입력으로 넘긴다.")
                names, blank = read_names(args.file or "-")
                result = draw(names, blank, excluded, count, args.allow_fewer, args.exact, args.out)
            code = 0
    except Stop as stop:
        result, code = stop.result, 2
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return code


if __name__ == "__main__":
    sys.exit(main())
