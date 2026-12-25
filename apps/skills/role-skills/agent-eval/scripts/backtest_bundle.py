#!/usr/bin/env python3
"""백테스트 표본의 기록을 사람마다 기준 시점으로 잘라, 판정에 보낼 묶음 파일을 만든다.

    python3 backtest_bundle.py <sample.csv> <records.csv>... --out-dir <묶음 폴더> --manifest <명단.csv>
                               --max-chars <글자 수> [--days 60] [--state-source <출처>]...
                               [--cap <출처>=<개수>]... [--max-people 500]

sample.csv 의 열: id, cutoff(기준 시점), 층을 나눴으면 stratum.
records.csv 의 열: id, source(출처 이름), ts(기록 시각), text, 나중에 고칠 수 있는 자료면 modified_at(수정 시각).
이 밖의 열은 묶음에 옮기지 않고, 옮기지 않은 열의 이름을 알려 준다.

남기는 기록은 [cutoff - days, cutoff) 안의 것이다. --state-source 로 준 출처는 지금 상태를 담은 자료로 보고
cutoff 전에 생긴 행을 기간과 상관없이 남긴다. 어느 출처든 modified_at 이 cutoff 이후인 행은 버린다.
같은 사람, 같은 출처의 같은 글은 한 줄로 합쳐 횟수(×N)를 붙인다. 기록이 남지 않은 사람은 묶음에 넣지 않는다.
묶음에는 id 와 출처별 글만 들어간다. 사람의 순서는 id 의 해시 순이라 표본 파일의 정렬이 실리지 않는다.
시각은 ISO 8601 로 읽고, 시간대가 없으면 UTC 로 본다.
입력에 쓸 수 없는 곳(겹친 id, 읽지 못한 시각, 빠진 열, 이미 묶음이 든 폴더)이 있으면 아무것도 쓰지 않고
종료 코드 2 로 끝난다.

  --out-dir       묶음 파일(batch_001.jsonl ...)을 쓸 폴더. 판정하는 쪽에 보여 줄 폴더다
  --manifest      명단을 쓸 CSV. 열은 id, stratum, status(sent 나 no_records), batch, chars 다. 묶음 폴더 밖에 둔다
  --max-chars     묶음 하나에 담을 글자 수
  --days          기록을 볼 기간(일). 기본 60
  --state-source  지금 상태를 담은 출처의 이름. 여러 번 쓸 수 있다
  --cap           그 출처에서 한 사람에게 남길 기록 수. 최근 것부터 남긴다. 여러 번 쓸 수 있다
  --max-people    묶음 하나에 담을 사람 수의 상한. 기본 500
"""
import argparse
import csv
import hashlib
import json
import re
import sys
from collections import Counter, defaultdict
from datetime import datetime, timedelta, timezone
from pathlib import Path

CARRIED = ("id", "source", "ts", "text", "modified_at")
DROPS = ["표본에 없는 사람", "빈 글", "기준 시점 이후", "기준 시점 뒤에 고쳐짐", "기간보다 앞"]


def stop(message):
    """입력이나 인자를 쓸 수 없을 때 까닭을 내고 종료 코드 2 로 끝낸다."""
    print(message, file=sys.stderr)
    sys.exit(2)


def parse_time(raw):
    """UTC 로 맞춘 시각과, 시간대 표시가 없었는지를 돌려준다."""
    text = raw.strip()
    if text.upper().endswith(" UTC"):
        text = text[:-4] + "+00:00"
    elif text[-1:] in ("Z", "z"):
        text = text[:-1] + "+00:00"
    text = re.sub(r"\.(\d+)", lambda found: "." + (found.group(1) + "000000")[:6], text, count=1)
    moment = datetime.fromisoformat(text)
    if moment.tzinfo is None:
        return moment.replace(tzinfo=timezone.utc), True
    return moment.astimezone(timezone.utc), False


def read_rows(path, needed):
    try:
        with open(path, newline="", encoding="utf-8-sig") as handle:
            reader = csv.DictReader(handle)
            rows, columns = list(reader), reader.fieldnames or []
    except OSError as error:
        stop(f"파일을 읽지 못했다: {path} ({error.strerror})")
    lacking = [column for column in needed if column not in columns]
    if lacking:
        stop(f"{path}: {', '.join(lacking)} 열이 없다")
    return rows, columns


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("sample")
    parser.add_argument("records", nargs="+")
    parser.add_argument("--out-dir", required=True)
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--max-chars", type=int, required=True)
    parser.add_argument("--days", type=int, default=60)
    parser.add_argument("--state-source", action="append", default=[])
    parser.add_argument("--cap", action="append", default=[], metavar="출처=개수")
    parser.add_argument("--max-people", type=int, default=500)
    args = parser.parse_args()
    if args.max_chars < 1 or args.days < 1 or args.max_people < 1:
        stop("--max-chars, --days, --max-people 는 1 이상이다")
    caps = {}
    for spec in args.cap:
        name, _, count = spec.rpartition("=")
        if not name or not count.isdigit() or int(count) < 1:
            stop(f"--cap 은 <출처>=<개수> 로 쓴다: {spec}")
        caps[name] = int(count)
    out_dir, manifest = Path(args.out_dir), Path(args.manifest)
    if out_dir.resolve() in manifest.resolve().parents:
        stop("명단은 묶음 폴더 밖에 둔다. 묶음 폴더는 판정하는 쪽이 읽는다")
    if out_dir.is_dir() and any(out_dir.glob("batch_*.jsonl")):
        stop(f"묶음 폴더에 이미 batch 파일이 있다: {out_dir}. 지난 묶음과 섞이지 않게 빈 폴더를 준다")

    naive = 0
    people = {}  # id -> (기준 시점, 층)
    rows, _ = read_rows(args.sample, ("id", "cutoff"))
    for number, row in enumerate(rows, 2):
        person = (row["id"] or "").strip()
        if not person or person in people:
            stop(f"{args.sample} {number}줄: id 가 비었거나 겹친다 ({person or '빈 값'})")
        try:
            cutoff, no_zone = parse_time(row["cutoff"] or "")
        except ValueError:
            stop(f"{args.sample} {number}줄: cutoff 를 시각으로 읽지 못했다 ({row['cutoff']})")
        naive += no_zone
        people[person] = (cutoff, (row.get("stratum") or "").strip())
    if not people:
        stop(f"{args.sample}: 표본이 비었다")

    window = timedelta(days=args.days)
    dropped, left_columns = Counter(), []
    kept = defaultdict(lambda: defaultdict(dict))  # id -> 출처 -> 글 -> [횟수, 가장 늦은 시각]
    for path in args.records:
        rows, columns = read_rows(path, ("id", "source", "ts", "text"))
        left_columns += [column for column in columns if column not in CARRIED and column not in left_columns]
        for number, row in enumerate(rows, 2):
            person, source, text = ((row[key] or "").strip() for key in ("id", "source", "text"))
            if person not in people:
                dropped["표본에 없는 사람"] += 1
                continue
            if not source:
                stop(f"{path} {number}줄: source 가 비었다")
            if not text:
                dropped["빈 글"] += 1
                continue
            try:
                moment, no_zone = parse_time(row["ts"] or "")
                changed = (row.get("modified_at") or "").strip()
                changed_at, changed_no_zone = parse_time(changed) if changed else (None, False)
            except ValueError:
                stop(f"{path} {number}줄: ts 나 modified_at 을 시각으로 읽지 못했다")
            naive += no_zone + changed_no_zone
            cutoff = people[person][0]
            if moment >= cutoff:
                dropped["기준 시점 이후"] += 1
            elif changed_at is not None and changed_at >= cutoff:
                dropped["기준 시점 뒤에 고쳐짐"] += 1
            elif source not in args.state_source and moment < cutoff - window:
                dropped["기간보다 앞"] += 1
            else:
                seen = kept[person][source].setdefault(text, [0, moment])
                seen[0], seen[1] = seen[0] + 1, max(seen[1], moment)

    bundles, per_source, lines, total, capped = {}, Counter(), 0, 0, 0  # bundles: id -> (출처별 글, 글자 수)
    for person, sources in kept.items():
        records = {}
        for source in sorted(sources):
            newest_first = sorted(sources[source].items(), key=lambda item: (-item[1][1].timestamp(), item[0]))
            limit = caps.get(source, len(newest_first))
            capped += max(0, len(newest_first) - limit)
            records[source] = [text if seen[0] == 1 else f"{text} ×{seen[0]}" for text, seen in newest_first[:limit]]
            per_source[source] += 1
            lines += len(records[source])
        chars = sum(len(text) for texts in records.values() for text in texts)
        bundles[person] = (records, chars)
        total += chars

    batches, current, size = [], [], 0
    for person in sorted(bundles, key=lambda one: hashlib.sha256(one.encode("utf-8")).hexdigest()):
        chars = bundles[person][1]
        if current and (size + chars > args.max_chars or len(current) >= args.max_people):
            batches.append(current)
            current, size = [], 0
        current.append(person)
        size += chars
    if current:
        batches.append(current)

    out_dir.mkdir(parents=True, exist_ok=True)
    batch_of, oversize = {}, []
    for number, members in enumerate(batches, 1):
        name = f"batch_{number:03d}.jsonl"
        with open(out_dir / name, "w", encoding="utf-8") as handle:
            for person in members:
                handle.write(json.dumps({"id": person, "records": bundles[person][0]}, ensure_ascii=False) + "\n")
                batch_of[person] = name
        if sum(bundles[person][1] for person in members) > args.max_chars:
            oversize.append(name)
    manifest.parent.mkdir(parents=True, exist_ok=True)
    with open(manifest, "w", newline="", encoding="utf-8") as handle:
        writer = csv.writer(handle)
        writer.writerow(["id", "stratum", "status", "batch", "chars"])
        for person, (_, stratum) in people.items():
            sent = person in bundles
            writer.writerow([person, stratum, "sent" if sent else "no_records", batch_of.get(person, ""),
                             bundles[person][1] if sent else 0])

    print(f"표본 {len(people)}명 가운데 기록이 있는 사람 {len(bundles)}명, 기록이 없어 묶음에서 뺀 사람 {len(people) - len(bundles)}명")
    print("출처별 사람 수: " + (", ".join(f"{source} {count}" for source, count in sorted(per_source.items())) or "없음"))
    print(f"옮긴 기록 {lines}줄, 글자 수 합 {total}")
    print("버린 행: " + ", ".join(f"{why} {dropped[why]}" for why in DROPS))
    print(f"합친 뒤 --cap 으로 잘린 줄: {capped}")
    if left_columns:
        print(f"옮기지 않은 열: {', '.join(left_columns)}")
    if naive:
        print(f"시간대 표시가 없는 시각 {naive}개는 UTC 로 읽었다")
    names = "" if not batches else " (batch_001.jsonl" + (f" ~ batch_{len(batches):03d}.jsonl)" if len(batches) > 1 else ")")
    print(f"묶음 {len(batches)}개: {out_dir}{names}. 명단: {manifest}")
    if oversize:
        print(f"한 사람의 기록이 --max-chars 를 넘는 묶음: {', '.join(oversize)}. --cap 으로 상한을 건다")


if __name__ == "__main__":
    main()
