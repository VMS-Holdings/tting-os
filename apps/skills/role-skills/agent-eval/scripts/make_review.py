#!/usr/bin/env python3
"""사람이 단축키로 판정하는 검수 화면(HTML 한 장)을 만든다.

    python3 make_review.py <스펙.json> [-o review.html] [--shuffle 씨앗]

스펙의 모양은 references/review-screen.md 에 있고, 화면의 틀은 references/review-template.html 이다.
만든 파일은 다른 파일이나 네트워크 없이 브라우저에서 열린다.
스펙에 고칠 곳이 있으면 화면을 만들지 않고 고칠 곳을 알려 준다.

  -o         만들 파일. 주지 않으면 스펙 옆의 review.html
  --shuffle  항목 순서를 이 씨앗으로 섞어 파일 안에 고정한다
"""
import argparse
import json
import random
import sys
from pathlib import Path

TEMPLATE = Path(__file__).resolve().parent.parent / "references" / "review-template.html"
SLOT = "__SPEC__"
TOP_KEYS = {"title", "storage_key", "guide", "verdicts", "answers", "flags", "items"}
ITEM_KEYS = {"id", "fields", "link", "badge", "export"}
MAX_VERDICTS = 9  # 숫자 키 1~9
MAX_FLAGS = 4     # U, I, O, P


def filled(value):
    return isinstance(value, str) and value.strip() != ""


def repeated(values):
    seen, twice = set(), []
    for value in values:
        if value in seen and value not in twice:
            twice.append(value)
        seen.add(value)
    return twice


def check(spec):
    """고칠 곳을 문장 목록으로 돌려준다. 비어 있으면 화면을 만들 수 있다."""
    if not isinstance(spec, dict):
        return ["스펙의 맨 바깥은 객체여야 한다"]
    errors = [f"모르는 키 `{key}`. 쓸 수 있는 키: {', '.join(sorted(TOP_KEYS))}" for key in sorted(set(spec) - TOP_KEYS)]
    if not filled(spec.get("title")):
        errors.append("`title` 이 없다")
    if not filled(spec.get("storage_key")):
        errors.append("`storage_key` 가 없다. 검수 회차마다 다른 값을 준다. 같은 값을 다시 쓰면 지난 회차의 판정이 섞인다")
    if "guide" in spec and not isinstance(spec["guide"], str):
        errors.append("`guide` 는 글이어야 한다")

    verdicts = spec.get("verdicts")
    needs_answer = False
    if not isinstance(verdicts, list) or not verdicts:
        errors.append("`verdicts` 가 없다")
    else:
        if len(verdicts) > MAX_VERDICTS:
            errors.append(
                f"`verdicts` 가 {len(verdicts)}개다. 숫자 키에는 {MAX_VERDICTS}개까지 담긴다. 선택지를 줄이지 말고 "
                "맞음과 틀림 둘로 묻고, 틀림에 `needs_answer` 를 켜서 `answers` 에서 정답을 고르게 한다")
        for number, verdict in enumerate(verdicts, 1):
            if not isinstance(verdict, dict) or not filled(verdict.get("value")) or not filled(verdict.get("label")):
                errors.append(f"`verdicts` {number}번째에 `value` 와 `label` 이 있어야 한다")
            elif not isinstance(verdict.get("needs_answer", False), bool):
                errors.append(f"`verdicts` {number}번째의 `needs_answer` 는 true 나 false 다")
            elif verdict.get("needs_answer"):
                needs_answer = True
        for value in repeated([v.get("value") for v in verdicts if isinstance(v, dict)]):
            errors.append(f"`verdicts` 의 `value` 가 겹친다: {value}")

    answers = spec.get("answers", [])
    if not isinstance(answers, list) or not all(filled(a) for a in answers):
        errors.append("`answers` 는 글의 목록이어야 한다")
    elif answers and not needs_answer:
        errors.append("`answers` 가 있는데 `needs_answer` 를 켠 판정이 없다. 정답을 고를 판정에 `needs_answer` 를 켠다")

    flags = spec.get("flags", [])
    if not isinstance(flags, list):
        errors.append("`flags` 는 목록이어야 한다")
    else:
        if len(flags) > MAX_FLAGS:
            errors.append(f"`flags` 가 {len(flags)}개다. 표시는 {MAX_FLAGS}개까지 둔다")
        for number, flag in enumerate(flags, 1):
            if not isinstance(flag, dict) or not filled(flag.get("field")) or not filled(flag.get("label")):
                errors.append(f"`flags` {number}번째에 `field` 와 `label` 이 있어야 한다")
        for field in repeated([f.get("field") for f in flags if isinstance(f, dict)]):
            errors.append(f"`flags` 의 `field` 가 겹친다: {field}")

    items = spec.get("items")
    if not isinstance(items, list) or not items:
        errors.append("`items` 가 비어 있다")
        return errors
    ids = []
    for number, item in enumerate(items, 1):
        where = f"`items` {number}번째"
        if not isinstance(item, dict):
            errors.append(f"{where}가 객체가 아니다")
            continue
        for key in sorted(set(item) - ITEM_KEYS):
            errors.append(f"{where}에 모르는 키 `{key}`. 화면에 보일 것은 `fields` 에, 결과에만 실을 것은 `export` 에 넣는다")
        if isinstance(item.get("id"), bool) or not isinstance(item.get("id"), (str, int)) or str(item["id"]).strip() == "":
            errors.append(f"{where}에 `id` 가 없다")
        else:
            ids.append(str(item["id"]).strip())
        fields = item.get("fields")
        if not isinstance(fields, list) or not fields:
            errors.append(f"{where}에 `fields` 가 없다")
        elif not all(isinstance(f, dict) and filled(f.get("label")) and isinstance(f.get("value"), (str, int, float))
                     and not isinstance(f.get("value"), bool) for f in fields):
            errors.append(f"{where}의 `fields` 는 `label` 과 `value`(글이나 수)를 가진 객체의 목록이어야 한다")
        if "link" in item and not (isinstance(item["link"], str) and item["link"].startswith(("http://", "https://"))):
            errors.append(f"{where}의 `link` 는 http 나 https 주소여야 한다")
        if "badge" in item and not filled(item["badge"]):
            errors.append(f"{where}의 `badge` 는 글이어야 한다")
        if "export" in item and not isinstance(item["export"], dict):
            errors.append(f"{where}의 `export` 는 객체여야 한다")
    twice = repeated(ids)
    if twice:
        shown = ", ".join(twice[:5]) + (" 등" if len(twice) > 5 else "")
        errors.append(f"`id` 가 겹치는 항목이 {len(twice)}개다: {shown}. 판정이 `id` 로 저장되어 서로 덮어쓴다")
    return errors


def clean(spec, shuffle_by):
    """화면에 심을 모양으로 다듬는다."""
    items = [{
        "id": str(item["id"]).strip(),
        "fields": [{"label": f["label"], "value": str(f["value"])} for f in item["fields"]],
        "link": item.get("link"),
        "badge": item.get("badge"),
        "export": item.get("export", {}),
    } for item in spec["items"]]
    if shuffle_by is not None:
        random.Random(shuffle_by).shuffle(items)
    return {
        "title": spec["title"].strip(),
        "storage_key": spec["storage_key"].strip(),
        "guide": spec.get("guide", ""),
        "verdicts": [{"value": v["value"], "label": v["label"], "needs_answer": bool(v.get("needs_answer"))}
                     for v in spec["verdicts"]],
        "answers": spec.get("answers", []),
        "flags": [{"field": f["field"], "label": f["label"]} for f in spec.get("flags", [])],
        "items": items,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("spec", help="검수 스펙 JSON")
    parser.add_argument("-o", "--out", help="만들 HTML 파일")
    parser.add_argument("--shuffle", type=int, metavar="씨앗", help="항목 순서를 섞을 씨앗(정수)")
    args = parser.parse_args()

    spec_path = Path(args.spec)
    try:
        spec = json.loads(spec_path.read_text(encoding="utf-8"))
    except OSError as error:
        sys.exit(f"스펙을 읽지 못했다: {spec_path} ({error.strerror})")
    except json.JSONDecodeError as error:
        sys.exit(f"스펙이 JSON 이 아니다: {spec_path} {error.lineno}줄 {error.colno}칸 ({error.msg})")
    errors = check(spec)
    if errors:
        sys.exit(f"스펙을 고친다 ({len(errors)}곳). 화면은 만들지 않았다.\n" + "\n".join(f"- {e}" for e in errors))

    try:
        template = TEMPLATE.read_text(encoding="utf-8")
    except OSError as error:
        sys.exit(f"틀을 읽지 못했다: {TEMPLATE} ({error.strerror})")
    if template.count(SLOT) != 1:
        sys.exit(f"틀에 {SLOT} 자리가 하나 있어야 한다: {TEMPLATE}")
    page = clean(spec, args.shuffle)
    # 항목의 글에 든 < 가 script 태그를 닫지 못하게 바꿔 심는다. JSON 으로는 같은 글이다.
    payload = json.dumps(page, ensure_ascii=False).replace("<", "\\u003c")
    out = Path(args.out) if args.out else spec_path.with_name("review.html")
    out.write_text(template.replace(SLOT, payload), encoding="utf-8")

    needs = sum(v["needs_answer"] for v in page["verdicts"])
    order = f"씨앗 {args.shuffle} 로 섞음" if args.shuffle is not None else "스펙의 순서 그대로"
    print(f"만들었다: {out}")
    print(f"항목 {len(page['items'])}개 ({order}), 판정 {len(page['verdicts'])}개(정답을 받는 판정 {needs}개), "
          f"표시 {len(page['flags'])}개, storage_key={page['storage_key']}")


if __name__ == "__main__":
    main()
