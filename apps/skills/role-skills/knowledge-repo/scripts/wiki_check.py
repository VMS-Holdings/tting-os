#!/usr/bin/env python3
"""마크다운 위키에서 기계가 볼 수 있는 어긋남을 찾아 적는다. 읽기만 하고 아무것도 고치지 않는다.

    python3 wiki_check.py <위키 폴더> [--docs wiki] [--index index.md] [--log log.md]
                          [--stale-days 90] [--log-limit 500]

위키 폴더 아래에 목차(index.md), 변경 이력(log.md), 정리 문서(wiki/<유형>/<이름>.md)가 있다고 본다.
정리 문서 머리말의 sources 는 위키 폴더에서 본 원본 자료의 경로이거나 http 로 시작하는 링크다.
이름이 _ 나 . 으로 시작하는 폴더(_archive 등)는 보지 않는다.

고칠 것            깨진 링크, 없는 원본, 목차에 없는 문서, 목차가 가리키는 없는 문서,
                   목차 절과 폴더가 다름, 같은 이름의 문서, 머리말
볼 것              들어오는 링크 없음, 이견 표시, 확인하지 못한 것, 뒤처진 문서, 출처 하나,
                   출처 링크 없는 원본, 변경 이력 길이
읽어서 확인할 것   코드 링크(.../blob/<커밋>/<경로>). 지금 코드와 맞는지는 여기서 보지 못한다.
                   커밋이 아닌 브랜치 이름으로 건 링크에는 (커밋에 고정되지 않음)을 붙인다

볼 수 없었던 검사는 0 으로 적지 않고 「보지 못함」과 까닭을 적는다. 일부만 본 검사는 건수 옆에
「일부 보지 못함」과 까닭을 적는다. 목차에서 유형 절 아래의 하위 절은 그 유형 절로 견준다.
종료 코드: 0 고칠 것이 없다, 1 고칠 것이 있다, 2 위키 폴더나 정리 문서 폴더가 없다
"""
import argparse
import re
import sys
from datetime import date
from pathlib import Path

REQUIRED = ("title", "created", "updated", "type", "sources")
FIX = ("깨진 링크", "없는 원본", "목차에 없는 문서", "목차가 가리키는 없는 문서",
       "목차 절과 폴더가 다름", "같은 이름의 문서", "머리말")
LOOK = ("들어오는 링크 없음", "이견 표시", "확인하지 못한 것", "뒤처진 문서", "출처 하나",
        "출처 링크 없는 원본", "변경 이력 길이")
UNVERIFIED = "확인하지 못한 것"
WIKILINK = re.compile(r"\[\[([^\]\n]+)\]\]")
MDLINK = re.compile(r"(?<!!)\[[^\]\n]*\]\(\s*<?([^)\s>]+)>?[^)\n]*\)")
MARKER = re.compile(r"\^\[([^\]\s]+)\]")
CODE_LINK = re.compile(r"https?://[^\s<>\"')\]]+/blob/([^/\s<>\"')\]]+)/[^\s<>\"')\]]+")
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*#*\s*$")
LOG_ENTRY = re.compile(r"(?m)^## \[\d{4}-\d{2}-\d{2}\]")


def read(path):
    return path.read_text(encoding="utf-8", errors="replace").lstrip("﻿")


def scalar(value):
    value = value.strip()
    if value[:1] in ("'", '"'):
        close = value.find(value[0], 1)
        return value[1:close] if close > 0 else value[1:]
    return re.sub(r"(^|\s)#.*$", "", value).strip()


def front(text):
    """머리말을 (값, 본문, 머리말이 있었는지)로 돌려준다. `키: 값`, `키: [a, b]`, 아래 줄의 `- 값` 만 읽는다."""
    lines = text.split("\n")
    end = next((i for i in range(1, len(lines)) if lines[i].strip() == "---"), None)
    if lines[0].strip() != "---" or end is None:
        return {}, text, False
    data, key = {}, None
    for raw in lines[1:end]:
        item = re.match(r"\s*-\s+(.*)$", raw)
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        if item and key and isinstance(data[key], list):
            data[key].append(scalar(item.group(1)))
        elif ":" in raw:
            key, _, value = raw.partition(":")
            key, value = key.strip(), value.strip()
            if value.startswith("["):
                inner = value[1:value.rfind("]")] if "]" in value else value[1:]
                data[key] = [scalar(v) for v in inner.split(",") if v.strip()]
            else:
                data[key] = scalar(value) or []
    return data, "\n".join(lines[end + 1:]), True


def prose(text):
    """코드 블록과 `코드` 를 뺀 글. 링크 문법을 보여 주는 예시를 링크로 세지 않으려는 것이다."""
    keep, fenced = [], False
    for line in text.split("\n"):
        if re.match(r"\s*(```|~~~)", line):
            fenced = not fenced
        elif not fenced:
            keep.append(re.sub(r"`[^`\n]*`", "", line))
    return "\n".join(keep)


def as_list(value):
    if not value:
        return []
    return value if isinstance(value, list) else [value]


def day(value):
    """YYYY-MM-DD 로 시작하는 값을 날짜로 읽는다. 뒤에 시각이 붙어 있어도 된다."""
    head = re.match(r"\d{4}-\d{2}-\d{2}", str(value).strip())
    try:
        return date.fromisoformat(head.group(0)) if head else None
    except ValueError:
        return None


def slug_of(link):
    return link.split("|")[0].split("#")[0].strip().rsplit("/", 1)[-1]


def links(text, base, pages, by_slug):
    """글 안의 [[이름]] 과 .md 상대 경로 링크를 (가리키는 정리 문서, 깨진 링크의 표기)로 가른다."""
    hits, broken = [], []
    for raw in WIKILINK.findall(text):
        hits += by_slug.get(slug_of(raw), [])
        if slug_of(raw) not in by_slug:
            broken.append(f"[[{slug_of(raw)}]]")
    for href in MDLINK.findall(text):
        path = href.split("#")[0].split("?")[0]
        if not path.endswith(".md") or re.match(r"[A-Za-z][\w+.-]*:", path):
            continue
        target = (base / path).resolve()
        if path.startswith("/"):
            broken.append(f"{href} (/ 로 시작하는 경로는 위키가 저장소의 하위 폴더일 때 깨진다)")
        elif target in pages:
            hits.append(target)
        elif not target.is_file():
            broken.append(href)
    return hits, broken


def open_items(body):
    """「확인하지 못한 것」 절에 적힌 줄 수."""
    count, inside = 0, False
    for line in body.split("\n"):
        heading = HEADING.match(line)
        if heading:
            inside = heading.group(2) == UNVERIFIED
        elif inside and line.strip():
            count += 1
    return count


def check(root, docs, index, log, stale_days, log_limit):
    found = {kind: [] for kind in FIX + LOOK}
    unseen, partial, code_links, raws = {}, {}, [], {}

    def rel(path):
        try:
            return path.relative_to(root).as_posix()
        except ValueError:
            return path.as_posix()

    def note_code(where, text):
        for link in CODE_LINK.finditer(text):
            pinned = re.fullmatch(r"[0-9a-f]{7,40}", link.group(1))
            entry = (where, link.group(0) + ("" if pinned else "  (커밋에 고정되지 않음)"))
            if entry not in code_links:
                code_links.append(entry)

    # 정리 문서를 모은다
    pages, by_slug = {}, {}
    for path in sorted(docs.rglob("*.md")):
        parts = path.relative_to(docs).parts
        if any(part.startswith(("_", ".")) for part in parts):
            continue
        text = read(path)
        meta, body, has = front(text)
        pages[path] = {"meta": meta, "body": prose(body), "has": has, "inbound": 0,
                       "folder": parts[0] if len(parts) > 1 else ""}
        by_slug.setdefault(path.stem, []).append(path)
        note_code(rel(path), text)
    folders = {page["folder"].lower() for page in pages.values() if page["folder"]}
    for slug, paths in by_slug.items():
        if len(paths) > 1:
            found["같은 이름의 문서"].append(f"{slug}: " + ", ".join(rel(p) for p in paths))

    # 문서마다 머리말, 링크, 원본 자료를 본다
    for path, page in pages.items():
        here, meta, body = rel(path), page["meta"], page["body"]
        if not page["has"]:
            found["머리말"].append(f"{here}: 머리말이 없다")
        missing = [key for key in REQUIRED if not meta.get(key)]
        if page["has"] and missing:
            found["머리말"].append(f"{here}: {', '.join(missing)} 없음")
        for key in ("created", "updated"):
            if meta.get(key) and day(meta[key]) is None:
                found["머리말"].append(f"{here}: {key} 가 YYYY-MM-DD 꼴이 아니다 ({meta[key]})")
        if folders and meta.get("type") and meta["type"] != page["folder"]:
            found["머리말"].append(f"{here}: type 은 {meta['type']} 인데 폴더는 {page['folder'] or '유형 폴더 밖'}")

        hits, broken = links(body, path.parent, pages, by_slug)
        for target in hits:
            pages[target]["inbound"] += target != path
        clash = as_list(meta.get("contradictions"))
        broken += [f"contradictions: {slug}" for slug in clash if slug_of(slug) not in by_slug]
        found["깨진 링크"] += [f"{here} → {mark}" for mark in broken]

        sources, latest = as_list(meta.get("sources")), None
        for source in dict.fromkeys(sources + MARKER.findall(body)):
            if re.match(r"https?://", source):
                continue
            file = (root / source).resolve()
            if not file.is_file():
                found["없는 원본"].append(f"{here} → {source}")
                continue
            if file not in raws:
                raws[file] = front(read(file))[0]
                if not raws[file].get("source_url"):
                    found["출처 링크 없는 원본"].append(rel(file))
                note_code(rel(file), "\n".join(str(value) for value in raws[file].values()))
            ingested = day(raws[file].get("ingested"))
            if ingested and (latest is None or ingested > latest):
                latest = ingested
        updated = day(meta.get("updated"))
        if updated and latest and (latest - updated).days > stale_days:
            found["뒤처진 문서"].append(
                f"{here}: 고친 날 {updated}, 가장 새 원본 {latest} ({(latest - updated).days}일 차이)")
        if len(sources) == 1:
            found["출처 하나"].append(f"{here}: {sources[0]}")
        if str(meta.get("contested")).lower() == "true" or clash:
            found["이견 표시"].append(here + (f": 어긋나는 문서 {', '.join(clash)}" if clash else ""))
        if open_items(body):
            found[UNVERIFIED].append(f"{here}: {open_items(body)}줄")
    found["들어오는 링크 없음"] = [rel(path) for path, page in pages.items() if not page["inbound"]]

    # 목차와 견준다
    if not index.is_file():
        found["목차에 없는 문서"].append(f"목차 파일이 없다: {rel(index)}")
        unseen["목차가 가리키는 없는 문서"] = unseen["목차 절과 폴더가 다름"] = "목차 파일이 없다"
    else:
        listed, section, depth, matched, skipped = set(), "", 0, False, 0
        for line in prose(read(index)).split("\n"):
            heading = HEADING.match(line)
            if heading:
                level, title = len(heading.group(1)), heading.group(2).lower()
                # 유형 절 아래의 더 깊은 제목은 하위 절이다. 그 아래의 줄도 유형 절로 견준다
                if title in folders or not (section in folders and level > depth):
                    section, depth = title, level
                continue
            hits, broken = links(line, index.parent, pages, by_slug)
            found["목차가 가리키는 없는 문서"] += broken
            listed.update(hits)
            if section in folders:
                matched = matched or bool(hits)
                found["목차 절과 폴더가 다름"] += [f"{rel(hit)}: 목차에서는 {section} 절" for hit in hits
                                             if pages[hit]["folder"].lower() != section]
            else:
                skipped += len(hits)
        found["목차에 없는 문서"] += [rel(path) for path in pages if path not in listed]
        if not folders:
            unseen["목차 절과 폴더가 다름"] = "정리 문서가 유형 폴더로 나뉘어 있지 않다. type 과 폴더도 견주지 못했다"
        elif not matched:
            unseen["목차 절과 폴더가 다름"] = "목차의 절 제목 가운데 유형 폴더 이름과 같은 것이 없다"
        elif skipped:
            partial["목차 절과 폴더가 다름"] = f"제목이 유형 폴더 이름과 다른 절에 놓인 문서 {skipped}개는 견주지 못했다"

    # 변경 이력의 길이를 센다
    if log.is_file():
        entries = len(LOG_ENTRY.findall(read(log)))
        if entries > log_limit:
            found["변경 이력 길이"].append(f"{rel(log)}: {entries}건 (기준 {log_limit}건)")
    else:
        unseen["변경 이력 길이"] = f"변경 이력 파일이 없다: {rel(log)}"
    return found, unseen, partial, code_links, len(pages), len(raws)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("root", help="위키 폴더")
    parser.add_argument("--docs", default="wiki", help="정리 문서 폴더 (기본 wiki)")
    parser.add_argument("--index", default="index.md", help="목차 파일 (기본 index.md)")
    parser.add_argument("--log", default="log.md", help="변경 이력 파일 (기본 log.md)")
    parser.add_argument("--stale-days", type=int, default=90,
                        help="원본 자료가 문서보다 이 날수 넘게 새로우면 뒤처진 문서로 본다 (기본 90)")
    parser.add_argument("--log-limit", type=int, default=500,
                        help="변경 이력이 이 건수를 넘으면 알린다 (기본 500)")
    args = parser.parse_args()

    root = Path(args.root).resolve()
    docs = (root / args.docs).resolve()
    if not docs.is_dir():
        print(f"정리 문서 폴더가 없다: {root / args.docs}", file=sys.stderr)
        return 2
    found, unseen, partial, code_links, pages, raws = check(
        root, docs, root / args.index, root / args.log, args.stale_days, args.log_limit)

    print(f"위키 점검: {root}")
    print(f"정리 문서 {pages}개, 원본 자료 {raws}개")
    totals = {}
    for title, kinds in (("고칠 것", FIX), ("볼 것", LOOK)):
        totals[title] = sum(len(found[kind]) for kind in kinds)
        print(f"\n{title} {totals[title]}건")
        for kind in kinds:
            if kind in unseen:
                print(f"  [{kind}] 보지 못함: {unseen[kind]}")
                continue
            tail = f"  (일부 보지 못함: {partial[kind]})" if kind in partial else ""
            print(f"  [{kind}] {len(found[kind])}{tail}")
            for line in found[kind]:
                print(f"    {line}")
    print(f"\n읽어서 확인할 것: 코드 링크 {len(code_links)}개")
    for where, url in code_links:
        print(f"    {where}  {url}")
    print(f"\n요약: 고칠 것 {totals['고칠 것']}건, 볼 것 {totals['볼 것']}건, "
          f"보지 못한 검사 {len(unseen)}개, 일부만 본 검사 {len(partial)}개, 코드 링크 {len(code_links)}개")
    return 1 if totals["고칠 것"] else 0


if __name__ == "__main__":
    sys.exit(main())
