#!/usr/bin/env python3
"""긴 무인 실행의 산정표와 진행 줄을 셈하고, 서야 하는지를 종료 코드로 알린다.

    python3 longrun.py quote --count 전체=1836500 --count 90일=412000 --unit-cost 0.0012 --per-sec 45
    python3 longrun.py status 진행표.json
    python3 longrun.py tick 진행표.json --step main --done 1737800 --spent 2085
    python3 longrun.py tick 진행표.json --step main --done 1831400 --state 끝남 --evidence "기록 1,831,400 + 제외 5,100"

진행표는 JSON 파일 하나다. contract 는 사람이 승인한 조건이고 progress 는 tick 만 쓴다.
칸의 뜻은 references/progress-file.md 에 있다. done 과 spent 는 이 실행 전체의 누적이다.
네트워크를 쓰지 않고, tick 이 건네받은 진행표를 고치는 것 말고는 아무 파일도 쓰지 않는다.
종료 코드: 0 계속 또는 끝남, 1 정해 둔 조건에 따라 선다(대기, 멈춤), 2 진행표와 실제가 어긋났다, 3 읽거나 쓸 수 없다.
"""
import argparse
import json
import math
import os
import sys
import tempfile
from datetime import datetime

STATES = ("아직", "진행", "끝남", "멈춤")
WHO = ("에이전트", "사람")
CAP_FACTOR = 1.5  # 예산 상한의 기본 제안은 산정 금액의 1.5배다
DRIFT = 0.05      # 굳힌 대상 건수가 승인받은 건수와 이보다 크게 다르면 멈춘다
EVERY_MIN = 10    # 확인 간격의 기본값
KEYS = {"contract": {"run_id", "approved_at", "unit", "approved_count", "budget", "max_fail_rate", "windows",
                     "check_every_min", "decisions", "steps"},
        "budget": {"limit", "unit"}, "windows": {"start", "end"},
        "steps": {"id", "name", "who", "when", "check", "upto", "in_window", "every_session"}}


class Bad(Exception):
    """읽거나 쓸 수 없다. 3 으로 끝낸다."""


class Parser(argparse.ArgumentParser):
    def error(self, message):
        self.exit(3, f"읽거나 쓸 수 없다: {message}\n")


def need(ok, message):
    if not ok:
        raise Bad(message)


def positive(value, whole=False):
    kinds = int if whole else (int, float)
    return isinstance(value, kinds) and not isinstance(value, bool) and math.isfinite(value) and value > 0


def num(x):
    """100 이상은 정수로, 1 보다 작은 수는 유효숫자 셋까지 적는다."""
    if x == 0:
        return "0"
    if abs(x) >= 100:
        return f"{x:,.0f}"
    if abs(x) >= 1:
        return f"{x:,.2f}"
    return f"{x:.{2 - math.floor(math.log10(abs(x)))}f}"


def money(x, unit):
    return f"{unit}{num(x)}" if unit in "$€£¥₩" else f"{num(x)}{unit}"


def span(seconds):
    minutes = int(seconds // 60)
    if minutes < 1:
        return "1분 미만"
    days, rest = divmod(minutes, 1440)
    hours, mins = divmod(rest, 60)
    if days:
        return f"{days}일 {hours}시간" if hours else f"{days}일"
    if hours:
        return f"{hours}시간 {mins}분" if mins else f"{hours}시간"
    return f"{mins}분"


def parse_time(text, what):
    try:
        moment = datetime.fromisoformat(str(text).replace("Z", "+00:00"))
    except ValueError:
        raise Bad(f"{what} 의 시각을 읽을 수 없다. ISO 8601 로 적는다: {text!r}")
    return moment if moment.tzinfo else moment.astimezone()


def when(moment):
    return moment.strftime("%m-%d %H:%M")


def load(path):
    try:
        with open(path, encoding="utf-8") as file:
            doc = json.load(file)
    except OSError as error:
        raise Bad(f"진행표를 열 수 없다: {error}")
    except ValueError as error:
        raise Bad(f"진행표가 JSON 이 아니다. 쓰다가 잘렸을 수 있다: {error}")
    c = doc.get("contract") if isinstance(doc, dict) else None
    need(isinstance(c, dict), "contract 가 없다")
    steps, budget, windows = c.get("steps"), c.setdefault("budget", {}), c.setdefault("windows", [])
    need(isinstance(steps, list) and steps, "contract.steps 가 비었다")
    for where, items in (("contract", [c]), ("budget", [budget]), ("windows", windows), ("steps", steps)):
        for item in items:
            need(isinstance(item, dict), f"{where} 의 값이 객체가 아니다")
            extra = sorted(set(item) - KEYS[where])
            need(not extra, f"{where} 에 모르는 칸이 있다: {', '.join(extra)}. 오타면 그 조건이 빠진 채 돈다")
    need(isinstance(c.get("run_id"), str) and c["run_id"].strip(), "contract.run_id(이름표)가 없다")
    need(c.get("approved_at"), "contract.approved_at(승인 시각)이 없다. 승인받은 뒤에 진행표를 쓴다")
    parse_time(c["approved_at"], "contract.approved_at")
    ids = [s.get("id") for s in steps]
    need(all(isinstance(i, str) and i for i in ids) and len(set(ids)) == len(ids), "steps 의 id 가 없거나 겹친다")
    for s in steps:
        need(s.get("who") in WHO, f"{s['id']}: who 는 {' 또는 '.join(WHO)} 이다")
        need(all(isinstance(s.get(k), str) and s[k].strip() for k in ("name", "check")),
             f"{s['id']}: name 과 check(끝났다고 볼 조건)를 적는다")
        need(s.get("upto", "대상") == "대상" or positive(s["upto"], whole=True),
             f"{s['id']}: upto 는 양의 정수이거나 \"대상\" 이다")
    need(c.get("approved_count") is None or positive(c["approved_count"], whole=True),
         "contract.approved_count 는 양의 정수다")
    need(not budget or positive(budget.get("limit")), "contract.budget.limit 은 양수다")
    need(c.get("max_fail_rate") is None or (positive(c["max_fail_rate"]) and c["max_fail_rate"] < 1),
         "contract.max_fail_rate 는 0 과 1 사이다")
    need(positive(c.setdefault("check_every_min", EVERY_MIN)), "contract.check_every_min 은 양수다")
    need(all(isinstance(d, str) for d in c.setdefault("decisions", [])), "contract.decisions 는 글의 목록이다")
    edges = [edge for pair in spans(c) for edge in pair]
    need(all(a < b for a, b in zip(edges, edges[1:])), "contract.windows 는 이른 구간부터 적고 서로 겹치지 않는다")
    need(bool(edges) == any(s.get("in_window") for s in steps),
         "windows 를 적었으면 그 안에서만 도는 단계에 in_window 를 적는다. windows 가 없으면 in_window 도 적지 않는다")
    p = doc.setdefault("progress", {})
    for key, empty in (("target", None), ("steps", {}), ("ticks", []), ("excluded", [])):
        p.setdefault(key, empty)
    need(set(p["steps"]) <= set(ids) and all(row.get("state") in STATES for row in p["steps"].values()),
         "progress.steps 에 계약에 없는 단계나 모르는 상태가 있다")
    need(all(t.get("step") in ids for t in p["ticks"]), "progress.ticks 에 계약에 없는 단계가 있다")
    return doc


def save(path, doc):
    """중간에 끊겨도 반쯤 쓰인 진행표가 남지 않게, 옆에 다 쓴 뒤 바꿔 넣는다."""
    temp, path = None, os.path.realpath(path)  # 링크로 건네받았으면 링크가 가리키는 파일을 고친다
    try:
        handle, temp = tempfile.mkstemp(dir=os.path.dirname(os.path.abspath(path)), prefix=".longrun-")
        with os.fdopen(handle, "w", encoding="utf-8") as file:
            json.dump(doc, file, ensure_ascii=False, indent=2)
            file.write("\n")
        os.chmod(temp, os.stat(path).st_mode & 0o777)
        os.replace(temp, path)
    except OSError as error:
        if temp and os.path.exists(temp):
            os.unlink(temp)
        raise Bad(f"진행표에 쓰지 못했다: {error}")


def spans(c):
    return [(parse_time(w.get("start"), "contract.windows"), parse_time(w.get("end"), "contract.windows"))
            for w in c["windows"]]


def state(doc, step):
    return doc["progress"]["steps"].get(step["id"], {}).get("state", "아직")


def upto(doc, step):
    """이 단계가 끝날 때 기록돼 있어야 할 누적 건수. 세지 않는 단계는 None 이다."""
    return doc["progress"]["target"] if step.get("upto") == "대상" else step.get("upto")


def facts(doc):
    """진행표에서 지금 값을 모은다. 값마다 마지막으로 적힌 것을 쓴다."""
    c, p = doc["contract"], doc["progress"]
    last = {}
    for tick in p["ticks"]:
        last.update({k: tick[k] for k in ("done", "spent", "per_sec") if k in tick})
    done = last.get("done")
    # 건수를 수로 정해 둔 단계(소량 시험)가 끝났는데 기록되지 않은 건수는 실패로 센다
    closed = max([s["upto"] for s in c["steps"] if state(doc, s) == "끝남" and s.get("upto", "대상") != "대상"] or [0])
    return {"done": done, "closed": closed, "failed": max(0, closed - done) if done is not None else 0,
            "spent": last.get("spent"), "per_sec": last.get("per_sec"),
            "excluded": sum(e["count"] for e in p["excluded"]), "total": p["target"] or c.get("approved_count")}


def pace(doc, sid):
    """초당 처리 건수. 마지막 확인에 잰 값이 있으면 그것을, 없으면 직전 확인 이후의 속도를 쓴다. 첫 확인에는 없다.
    구간을 정해 둔 실행은 두 확인 사이에서 구간 안에 든 시간만 센다. 구간 사이에 서 있던 시간까지 세면
    다음 구간의 첫 확인에서 속도가 터무니없이 낮게 나온다."""
    ticks = [t for t in doc["progress"]["ticks"] if t["step"] == sid and "done" in t]
    if ticks and "per_sec" in ticks[-1]:
        return ticks[-1]["per_sec"]
    if len(ticks) >= 2:
        (t0, d0), (t1, d1) = [(parse_time(t["at"], "ticks.at"), t["done"]) for t in ticks[-2:]]
        seconds = (t1 - t0).total_seconds()
        if doc["contract"]["windows"]:
            seconds = sum(max(0.0, (min(t1, end) - max(t0, start)).total_seconds())
                          for start, end in spans(doc["contract"]))
        if seconds > 0 and d1 > d0:
            return (d1 - d0) / seconds
    return None


def count_gap(doc, f):
    """대상 전량을 세는 단계를 끝내도 되는지 본다. 기록 + 제외 = 대상 이 아니면 어긋남의 글을 낸다."""
    target, unit = doc["progress"]["target"], doc["contract"].get("unit", "건")
    if not target or f["done"] is None:
        return "건수. 대상을 굳히고 기록을 센 값이 있어야 이 단계가 끝난다"
    got = f["done"] + f["excluded"]
    if got == target:
        return None
    return (f"건수. 기록 {f['done']:,} + 제외 {f['excluded']:,} = {got:,}{unit}. "
            f"대상 {target:,}{unit}보다 {abs(target - got):,}{unit} {'적다' if got < target else '많다'}")


def judge(doc, now, reading, found=()):
    """멈춤 조건, 구간을 기다릴 일, 어긋남을 찾는다. reading 이면 끊긴 단계도 본다."""
    c, p, f = doc["contract"], doc["progress"], facts(doc)
    unit, stops, waits, gaps = c.get("unit", "건"), [], [], list(found)
    todo = [s for s in c["steps"] if state(doc, s) != "끝남"]
    for n, s in enumerate(c["steps"], 1):
        row, name, now_state = p["steps"].get(s["id"], {}), f"{n}단계 「{s['name']}」", state(doc, s)
        note = (row.get("evidence") or "").strip()
        if now_state == "멈춤":
            stops.append(f"{name} 멈춤. {note or '까닭이 적혀 있지 않다'}")
        if now_state == "끝남" and not note:
            gaps.append(f"끝남 기록. {name}: 확인한 것(evidence)이 비어 있다")
        if now_state == "끝남" and s.get("upto") == "대상" and count_gap(doc, f):
            gaps.append(count_gap(doc, f))
        if now_state != "진행":
            continue
        limit = upto(doc, s)
        if limit and f["done"] is not None and f["done"] > limit:
            gaps.append(f"건수. 기록 {f['done']:,}{unit} > {n}단계의 {limit:,}{unit}. "
                        "같은 이름표를 다른 실행이 썼거나 중복으로 셌다")
        age = (now - parse_time(row["at"], "steps.at")).total_seconds() if row.get("at") else None
        if reading and s["who"] == "에이전트" and (age is None or age > c["check_every_min"] * 60):
            seen = f"마지막 기록이 {span(age)} 전" if age is not None else "적힌 시각이 없다"
            gaps.append(f"끊김. {name}: 진행인데 {seen} (확인 간격 {c['check_every_min']:g}분)")
    cap, cur = c["budget"].get("limit"), c["budget"].get("unit", "$")
    if cap and f["spent"] is not None:
        if f["spent"] > cap:
            stops.append(f"예산. 쓴 돈 {money(f['spent'], cur)} > 상한 {money(cap, cur)}")
        elif f["done"] and f["total"] and f["done"] < f["total"] and f["spent"] / f["done"] * f["total"] > cap:
            each = f["spent"] / f["done"]
            stops.append(f"예산. 지금 단가({unit}당 {money(each, cur)})로 끝까지 가면 "
                         f"{money(each * f['total'], cur)} > 상한 {money(cap, cur)}")
    worst = c.get("max_fail_rate")
    if worst is not None and f["failed"] / (f["closed"] or 1) > worst:
        stops.append(f"실패율. {f['failed'] / f['closed']:.2%} > 기준 {worst:.2%} "
                     f"(기록 {f['done']:,} / {f['closed']:,}{unit})")
    approved = c.get("approved_count")
    if p["target"] and approved and abs(p["target"] - approved) / approved > DRIFT:
        stops.append(f"대상 건수. 굳힌 {p['target']:,}{unit}, 승인받은 {approved:,}{unit}. "
                     f"차이 {abs(p['target'] - approved) / approved:.1%} > 기준 {DRIFT:.0%}")
    if c["windows"] and todo:
        inside = any(start <= now < end for start, end in spans(c))
        ahead = [start for start, _ in spans(c) if start > now]
        left = sum((end - max(now, start)).total_seconds() for start, end in spans(c) if end > now)
        if not inside and any(s.get("in_window") and (s is todo[0] or state(doc, s) == "진행") for s in todo):
            if ahead:
                waits.append(f"지금은 실행 구간 밖이다. 다음 구간은 {when(ahead[0])} 부터다")
            else:
                stops.append(f"구간. 마지막 구간이 {when(spans(c)[-1][1])} 에 끝났다")
        started = any(s.get("upto") == "대상" and state(doc, s) != "아직" for s in c["steps"])
        if not started and f["per_sec"] and f["total"] and f["done"] is not None and f["done"] < f["total"]:
            seconds = (f["total"] - f["done"]) / f["per_sec"]  # 전량 단계가 시작된 뒤에는 구간 끝에서 선다
            if seconds > left:
                stops.append(f"시간. 남은 {f['total'] - f['done']:,}{unit} 처리에 {span(seconds)} 예상 > "
                             + (f"남은 구간 {span(left)}" if left else "남은 구간 없음"))
    verdict = "어긋남" if gaps else "멈춤" if stops else "대기" if waits else "계속" if todo else "끝남"
    return stops, waits, gaps, verdict, 2 if gaps else 1 if stops or waits else 0


def block(doc, index, now):
    """고정된 모양의 진행 줄. 둘째 줄과 셋째 줄은 적을 값이 있을 때만 나온다."""
    c, f = doc["contract"], facts(doc)
    step, unit = c["steps"][index], c.get("unit", "건")
    line, limit = f"{index + 1}/{len(c['steps'])} {step['name']}", upto(doc, step)
    if limit and f["done"] is not None:
        percent = min(100, f["done"] * 100 // limit)
        line += f" [{'█' * (percent // 10)}{'░' * (10 - percent // 10)}] {percent}% ({f['done']:,} / {limit:,}{unit})"
    lines, parts, cap, cur = [line], [], c["budget"].get("limit"), c["budget"].get("unit", "$")
    if f["spent"] is not None:
        parts.append(money(f["spent"], cur) + (f" / 상한 {money(cap, cur)}" if cap else ""))
    speed = pace(doc, step["id"])
    if state(doc, step) == "진행" and limit and f["done"] is not None and f["done"] < limit and speed:
        rest = span((limit - f["done"]) / speed)
        parts.append(f"남은 시간 {rest}" if rest == "1분 미만" else f"남은 시간 약 {rest}")
    if c["windows"]:
        here = [end for start, end in spans(c) if start <= now < end]
        ahead = [start for start, _ in spans(c) if start > now]
        parts.append(f"구간 끝까지 {span((here[0] - now).total_seconds())} ({when(here[0])})" if here
                     else f"다음 구간 {when(ahead[0])} 부터" if ahead
                     else f"마지막 구간 {when(spans(c)[-1][1])} 지남")
    if parts:
        lines.append(", ".join(parts))
    extra = []
    if f["failed"]:
        extra.append(f"실패 {f['failed']:,}{unit} ({f['failed'] / f['closed']:.2%})")
    if f["excluded"]:
        extra.append(f"제외 {f['excluded']:,}{unit}")
    return lines + ([", ".join(extra)] if extra else [])


def report(doc, index, now, reading, found=()):
    """진행 줄과 판정을 글로 만든다. 다 만든 뒤에 찍어야 3 으로 끝날 때 반쯤 찍힌 글이 남지 않는다."""
    stops, waits, gaps, verdict, code = judge(doc, now, reading, found)
    lines = block(doc, index, now)
    lines += [f"멈춤 조건: {t}" for t in stops] + [f"대기: {t}" for t in waits] + [f"어긋남: {t}" for t in gaps]
    return lines + [f"판정: {verdict}"], code


def clock(text):
    return parse_time(text, "--now") if text else datetime.now().astimezone()


def status(args):
    doc, now = load(args.file), clock(args.now)
    c, p = doc["contract"], doc["progress"]
    steps, unit = c["steps"], c.get("unit", "건")
    lines = [f"이름표: {c['run_id']}", f"승인: {when(parse_time(c['approved_at'], 'contract.approved_at'))}"]
    if p["target"] or c.get("approved_count"):
        approved = f" (승인받은 건수 {c['approved_count']:,}{unit})" if c.get("approved_count") else ""
        lines.append(f"대상: {format(p['target'], ',') + unit if p['target'] else '아직 굳히지 않음'}{approved}")
    lines += [f"정한 것: {decision}" for decision in c["decisions"]] + ["단계 | 누가 | 상태 | 확인"]
    for n, s in enumerate(steps, 1):
        row, now_state = p["steps"].get(s["id"], {}), state(doc, s)
        who = s["who"] + (f" ({s['when']})" if s.get("when") else "")
        note = row.get("evidence") if now_state in ("끝남", "멈춤") and row.get("evidence") else s["check"]
        lines.append(f"{n} {s['name']} | {who} | {now_state} | {note}")
    again = [f"{n} {s['name']}" for n, s in enumerate(steps, 1) if s.get("every_session")]
    if again:
        lines.append("세션마다 다시: " + ", ".join(again))
    todo = [i for i, s in enumerate(steps) if state(doc, s) != "끝남"]
    index = todo[0] if todo else len(steps) - 1
    at = f", {steps[index]['when']}" if steps[index].get("when") else ""
    lines.append(f"다음: {index + 1} {steps[index]['name']} ({steps[index]['who']}{at})" if todo else "다음: 없음")
    more, code = report(doc, index, now, True)
    print("\n".join(lines + more))
    return code


def tick(args):
    doc, now = load(args.file), clock(args.now)
    c, p = doc["contract"], doc["progress"]
    ids = [s["id"] for s in c["steps"]]
    if args.step in ids:
        index = ids.index(args.step)
    else:
        need(args.step.isdecimal() and 1 <= int(args.step) <= len(ids), f"--step 은 단계의 id 나 번호다: {args.step}")
        index = int(args.step) - 1
    step, stamp = c["steps"][index], now.isoformat(timespec="seconds")
    row = p["steps"].setdefault(step["id"], {"state": "아직"})
    measured = {k: v for k, v in (("done", args.done), ("spent", args.spent), ("per_sec", args.per_sec))
                if v is not None}
    wanted, evidence, found = args.state, (args.evidence or "").strip(), []
    need(measured or wanted or args.target is not None or args.exclude is not None, "적을 것이 없다")
    need(all(v >= 0 and math.isfinite(v) for v in measured.values()) and measured.get("per_sec", 1) > 0,
         "잰 값은 0 이상이고 --per-sec 는 양수다")
    need(bool(evidence) == (wanted in ("끝남", "멈춤")),
         "--state 끝남 에는 확인한 것을, --state 멈춤 에는 멈춘 까닭을 --evidence 로 함께 준다. 다른 때에는 주지 않는다")
    if args.target is not None:
        need(args.target > 0, "--target 은 양의 정수다")
        need(p["target"] in (None, args.target),
             f"대상은 한 번만 굳힌다. 이미 {p['target']} 으로 굳혔다. 다시 세면 묶음의 경계가 밀린다")
        p["target"] = args.target
    if args.exclude is not None:
        need(args.exclude > 0 and (args.why or "").strip(), "--exclude 에는 양의 건수와 --why 로 까닭을 함께 준다")
        p["excluded"].append({"at": stamp, "count": args.exclude, "why": args.why.strip()})
    if "done" in measured or (wanted == "끝남" and "upto" in step):
        need("upto" not in step or upto(doc, step), "대상 건수를 먼저 굳힌다(--target)")
        need("done" in measured, "건수를 세는 단계는 --done 으로 실제 기록된 건수를 함께 주어야 끝남으로 적는다")
    if measured:
        p["ticks"].append({"at": stamp, "step": step["id"], **measured})
        wanted = wanted or ("진행" if row["state"] == "아직" else None)
    if wanted == "끝남" and "upto" in step:
        f = facts(doc)
        gap = count_gap(doc, f) if step["upto"] == "대상" else None
        if gap or f["done"] > upto(doc, step):
            found, wanted = [gap] if gap else [], "진행"  # 건수가 맞지 않으면 끝내지 않는다
    if wanted:
        row["state"] = wanted
        row.pop("evidence", None)
        if wanted in ("끝남", "멈춤"):
            row["evidence"] = evidence
    row["at"] = stamp
    lines, code = report(doc, index, now, False, found)
    save(args.file, doc)
    print("\n".join(lines))
    return code


def quote(args):
    need(args.unit_cost is not None or args.per_sec is not None, "--unit-cost 나 --per-sec 가운데 하나는 준다")
    need(args.unit_cost is None or (args.unit_cost >= 0 and math.isfinite(args.unit_cost)), "--unit-cost 는 0 이상이다")
    need(args.per_sec is None or positive(args.per_sec), "--per-sec 는 양수다")
    head = ["범위", "건수"]
    head += ["예상 비용", f"상한 제안({CAP_FACTOR:g}배)"] if args.unit_cost is not None else []
    rows = [" | ".join(head + (["예상 시간"] if args.per_sec else []))]
    for item in args.count:
        label, _, value = item.rpartition("=")
        need(value.isdecimal() and int(value) > 0, f"--count 는 [이름=]양의 정수다: {item}")
        cells = [label or "대상", f"{int(value):,}{args.unit}"]
        if args.unit_cost is not None:
            cost = int(value) * args.unit_cost
            cells += [money(cost, args.money), money(cost * CAP_FACTOR, args.money)]
        if args.per_sec:
            cells.append(span(int(value) / args.per_sec))
        rows.append(" | ".join(cells))
    print("\n".join(rows))
    return 0


def main():
    parser = Parser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True, parser_class=Parser)
    q = sub.add_parser("quote", help="범위별 건수로 예상 비용, 상한 제안, 예상 시간을 낸다")
    q.add_argument("--count", action="append", required=True, metavar="[이름=]건수", help="여러 번 줄 수 있다")
    q.add_argument("--unit-cost", type=float, help="한 건의 비용. 실측 출처가 있는 값을 준다")
    q.add_argument("--per-sec", type=float, help="초당 처리 건수. 잰 값을 준다")
    q.add_argument("--unit", default="건", help="대상을 세는 단위")
    q.add_argument("--money", default="$", help="돈의 단위")
    s = sub.add_parser("status", help="진행표를 읽어 단계표, 다음 단계, 진행 줄, 판정을 낸다. 아무것도 쓰지 않는다")
    s.add_argument("file")
    s.add_argument("--now", help="지금 시각을 정해 준다. 시험할 때만 쓴다")
    t = sub.add_parser("tick", help="잰 값이나 단계의 상태를 진행표에 적고 진행 줄과 판정을 낸다")
    t.add_argument("file")
    t.add_argument("--step", required=True, help="단계의 id 나 번호")
    t.add_argument("--done", type=int, help="이 실행의 이름표로 실제 기록된 건수(누적). 내용이 빈 기록은 빼고 센다")
    t.add_argument("--spent", type=float, help="쓴 돈(누적)")
    t.add_argument("--per-sec", type=float, help="기록에서 잰 초당 처리 건수")
    t.add_argument("--state", choices=STATES, help="단계의 상태")
    t.add_argument("--evidence", help="끝남이면 확인한 것, 멈춤이면 멈춘 까닭")
    t.add_argument("--target", type=int, help="굳힌 대상 건수. 한 번만 적는다")
    t.add_argument("--exclude", type=int, help="다시 해도 되지 않아 대상에서 빼는 건수")
    t.add_argument("--why", help="--exclude 의 까닭")
    t.add_argument("--now", help="지금 시각을 정해 준다. 시험할 때만 쓴다")
    args = parser.parse_args()
    for stream in (sys.stdout, sys.stderr):  # 막대 글자를 싣지 못하는 출력에서도 죽지 않게 한다
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="replace")
    try:
        return {"quote": quote, "status": status, "tick": tick}[args.command](args)
    except Bad as bad:
        print(f"읽거나 쓸 수 없다: {bad}", file=sys.stderr)
    except (ArithmeticError, AttributeError, KeyError, TypeError, ValueError) as error:
        print(f"읽거나 쓸 수 없다: 진행표의 모양이 맞지 않다 ({type(error).__name__}: {error})", file=sys.stderr)
    return 3


if __name__ == "__main__":
    sys.exit(main())
