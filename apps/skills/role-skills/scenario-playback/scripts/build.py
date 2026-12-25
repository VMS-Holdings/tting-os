#!/usr/bin/env python3
"""시나리오 데이터(JSON)를 검사해 틀에 넣고, 혼자 열리는 HTML 한 장을 만든다.

    python3 build.py <data.json> --out <결과.html>
    python3 build.py <data.json> --check          검사만 하고 파일은 만들지 않는다

오류가 하나라도 있으면 파일을 만들지 않고 1 로 끝난다. 경고는 파일을 만들되 고칠 곳을 알려 준다.
데이터 형식은 references/data-schema.md 에 있다.
"""
import argparse
import json
import re
import sys
from pathlib import Path

TEMPLATE = Path(__file__).resolve().parent.parent / "references" / "template.html"
TONES = ("ok", "warn", "fail", "info", "alt")
STYLES = ("primary", "plain", "off")
ID = re.compile(r"\A[A-Za-z0-9_:.-]+\Z")
TOP = {"mode", "title", "eyebrow", "lead", "assumptions", "timeNote", "legend", "channels", "state", "screens",
       "shared", "groups", "scenarios", "decisions", "sources", "sourceBase", "footnote"}
SCREEN = {"label", "source", "captured", "estimated", "extends", "bar", "body", "actions"}
STEP = {"t", "screen", "nav", "tap", "dialog", "sheet", "toast", "set", "say", "mark"}
NODES = {  # 부품: (꼭 있어야 하는 칸, 더 쓸 수 있는 칸)
    "title": (("text",), ()),
    "text": (("text",), ("small",)),
    "list": (("items",), ()),
    "notice": (("text",), ("tone", "id")),
    "field": (("label",), ("value", "placeholder", "error", "id")),
    "choice": (("items",), ("label", "selected")),
    "button": (("label",), ("id", "style")),
    "box": ((), ("text", "height")),
    "loading": ((), ("text",)),
    "html": (("html",), ()),
}
WORDS = ("text", "label", "value", "placeholder", "error", "html")  # 글이어야 하는 칸
SCENE_GAP = 0.4  # 화면이 바뀌는 움직임이 끝나는 데 걸리는 시간(초)


class Obj(dict):
    """같은 키가 두 번 나온 것을 기억하는 dict. JSON 은 뒤의 값으로 조용히 덮어쓰기 때문이다."""
    dups = ()


def pairs(items):
    obj, dups = Obj(), []
    for key, value in items:
        if key in obj:
            dups.append((key, obj[key], value))
        else:
            obj[key] = value
    obj.dups = dups
    return obj


class Build:
    def __init__(self, data):
        self.data = data
        self.errors, self.warnings, self.notes = [], [], []
        self.tones = {}  # 색 -> 처음 쓰인 자리
        self.uses_key = False
        self.groups, self.extended = [], set()

    def error(self, text):
        self.errors.append(text)

    def warn(self, text):
        self.warnings.append(text)

    # ── 작은 검사 ──
    def only(self, where, obj, allowed):
        if not isinstance(obj, dict):
            self.error(f"{where}: {{ }} 로 감싼 객체여야 한다")
            return {}
        for key in obj:
            if key not in allowed:
                self.error(f"{where}: 모르는 키 「{key}」. 쓸 수 있는 키: {', '.join(sorted(allowed))}")
        return obj

    def text(self, where, value, required=True):
        if isinstance(value, str) and value.strip():
            return value
        if value in (None, "") and not required:
            return ""
        self.error(f"{where}: 글이 있어야 한다")
        return ""

    def tone(self, where, value, page=True):
        """색 이름을 확인한다. 페이지에 보이는 색(page)은 legend 에 뜻이 있는지 나중에 본다."""
        if value in (None, ""):
            return None
        if value not in TONES:
            self.error(f"{where}: 없는 색이다: 「{value}」. {' | '.join(TONES)} 중 하나다")
            return None
        if page:
            self.tones.setdefault(value, where)
        return value

    def ident(self, where, value, seen):
        if value is None:
            return None
        if not isinstance(value, str) or not ID.match(value):
            self.error(f"{where}: id 는 영문, 숫자, _ : . - 만 쓴다: 「{value}」")
            return None
        if value in seen:
            self.error(f"{where}: 한 화면에 같은 id 가 두 번 나온다: 「{value}」. 어느 것을 눌렀는지 가릴 수 없다")
        seen.add(value)
        return value

    def button(self, where, raw, seen):
        raw = {"label": raw} if isinstance(raw, str) else self.only(where, raw, {"label", "id", "style"})
        out = {"label": self.text(f"{where}.label", raw.get("label"))}
        if raw.get("style") not in (None, *STYLES):
            self.error(f"{where}.style: 없는 모양이다: 「{raw['style']}」. {' | '.join(STYLES)} 중 하나다")
        elif raw.get("style"):
            out["style"] = raw["style"]
        if raw.get("id") is not None:
            out["id"] = self.ident(f"{where}.id", raw["id"], seen)
        return out

    def items(self, where, raw, main, extra, seen):
        """목록의 항목을 {main, ...} 꼴로 맞춘다. 글만 적은 항목도 받는다."""
        out = []
        if not isinstance(raw, list) or not raw:
            self.error(f"{where}: 항목이 하나 이상 든 목록이어야 한다")
            return out
        for number, item in enumerate(raw):
            at = f"{where}[{number}]"
            item = {main: item} if isinstance(item, str) else self.only(at, item, {main, "id", *extra})
            row = {main: self.text(f"{at}.{main}", item.get(main))}
            for key in extra:
                if key == "tone":
                    if self.tone(f"{at}.tone", item.get("tone"), page=False):
                        row["tone"] = item["tone"]
                elif item.get(key):
                    row[key] = self.text(f"{at}.{key}", item[key])
            if item.get("id") is not None:
                row["id"] = self.ident(f"{at}.id", item["id"], seen)
            out.append(row)
        return out

    # ── 화면 ──
    def node(self, where, raw, seen):
        kind = raw.get("type") if isinstance(raw, dict) else None
        if kind not in NODES:
            self.error(f"{where}: 없는 부품이다: 「{kind}」. type 은 {' | '.join(NODES)} 중 하나다")
            return None
        need, more = NODES[kind]
        raw = self.only(f"{where}({kind})", raw, {"type", *need, *more})
        for key in need:
            if raw.get(key) in (None, "", []):
                self.error(f"{where}: {kind} 부품에 있어야 하는 칸이 비었다: {key}")
                return None
        for key in WORDS:
            if raw.get(key) is not None and not isinstance(raw[key], str):
                self.error(f"{where}.{key}: 글이어야 한다")
                return None
        out = {"type": kind}
        if kind == "list":
            out["items"] = self.items(f"{where}.items", raw["items"], "title", ("sub", "value", "badge", "tone"), seen)
        elif kind == "choice":
            out["items"] = self.items(f"{where}.items", raw["items"], "label", (), seen)
            out["selected"] = raw.get("selected")
            if out["selected"] is not None and (not isinstance(out["selected"], int) or not 0 <= out["selected"] < len(raw["items"])):
                self.error(f"{where}.selected: 고른 항목의 순번(0부터)이거나 null 이다")
            if raw.get("label"):
                out["label"] = raw["label"]
        elif kind == "button":
            out.update(self.button(where, {k: raw[k] for k in ("label", "id", "style") if k in raw}, seen))
        else:
            for key in ("text", "small", "label", "value", "placeholder", "error", "height", "html"):
                if raw.get(key) not in (None, "", False):
                    out[key] = raw[key]
            if not isinstance(out.get("height", 0), (int, float)):
                self.error(f"{where}.height: 높이(px)를 숫자로 적는다")
            if self.tone(f"{where}.tone", raw.get("tone"), page=False):
                out["tone"] = raw["tone"]
            if raw.get("id") is not None:
                out["id"] = self.ident(f"{where}.id", raw["id"], seen)
        return out

    def screens(self):
        raw_all = self.data.get("screens")
        if not isinstance(raw_all, dict) or not raw_all:
            self.error("screens: 화면이 하나 이상 있어야 한다")
            return {}
        out = {}
        for name, raw in raw_all.items():
            where = f"screens.{name}"
            if not ID.match(name):
                self.error(f"{where}: 화면 id 는 영문, 숫자, _ : . - 만 쓴다")
            raw = dict(self.only(where, raw, SCREEN))
            layer, chain = name, [name]
            while raw.get("extends") is not None:  # 바탕 화면의 칸을 물려받고 적은 칸만 바꾼다
                base = raw.pop("extends")
                if base not in raw_all or base in chain:
                    self.error(f"{where}: extends 가 가리키는 화면이 없거나 돌고 돈다: 「{base}」")
                    break
                chain.append(base)
                self.extended.add(base)
                layer = base
                raw = {**(raw_all[base] if isinstance(raw_all[base], dict) else {}), **raw}
            seen = set()
            bar = raw.get("bar")
            if isinstance(bar, str):
                bar = {"title": bar}
            if bar is not None:
                bar = dict(self.only(f"{where}.bar", bar, {"title", "left"}))
                bar["title"] = self.text(f"{where}.bar.title", bar.get("title"), required=False)
                if bar.get("left") not in (None, "back", "close"):
                    self.error(f"{where}.bar.left: back | close 중 하나다")
                elif bar.get("left"):
                    seen.add(bar["left"])
            body = [self.node(f"{where}.body[{i}]", n, seen) for i, n in enumerate(raw.get("body") or [])]
            source = raw.get("source") or []
            source = [source] if isinstance(source, str) else source
            if not isinstance(source, list) or not all(isinstance(s, str) and s.strip() for s in source):
                self.error(f"{where}.source: 글이거나 글의 목록이어야 한다")
                source = []
            estimated = raw.get("estimated") or False
            if estimated is not True and estimated is not False and not isinstance(estimated, str):
                self.error(f"{where}.estimated: true 이거나 배지에 쓸 글이어야 한다")
            screen = {
                "label": self.text(f"{where}.label", raw.get("label")), "layer": layer, "source": source,
                "captured": self.text(f"{where}.captured", raw.get("captured"), required=False), "estimated": estimated,
                "bar": bar, "body": [n for n in body if n],
                "actions": [self.button(f"{where}.actions[{i}]", b, seen) for i, b in enumerate(raw.get("actions") or [])],
                "ids": seen,
            }
            if screen["captured"] and estimated:
                self.warn(f"{where}: captured 와 estimated 를 함께 적었다. 실물로 확인했으면 estimated 를 지운다")
            if "추정" in json.dumps([bar, screen["body"], screen["actions"]], ensure_ascii=False):
                self.warn(f"{where}: 폰 화면 안에 「추정」 이라는 글이 있다. 화면 안에 쓰지 말고 estimated 로 표시한다")
            out[name] = screen
        return out

    # ── 단계 ──
    def overlay(self, where, raw, with_items):
        if raw is None:
            return None, set()
        seen = set()
        raw = self.only(where, raw, {"title", "text", "buttons"} | ({"items"} if with_items else set()))
        out = {"title": self.text(f"{where}.title", raw.get("title")), "text": raw.get("text") or ""}
        buttons = raw.get("buttons")
        if buttons is None:
            buttons = [] if with_items else ["확인"]
        out["buttons"] = [self.button(f"{where}.buttons[{i}]", b, seen) for i, b in enumerate(buttons)]
        if with_items:
            out["items"] = self.items(f"{where}.items", raw["items"], "label", (), seen) if raw.get("items") else []
        return out, seen

    def state_value(self, where, raw):
        if isinstance(raw, str):
            return {"text": raw}
        raw = self.only(where, raw, {"text", "tone", "key", "note"})
        out = {"text": self.text(f"{where}.text", raw.get("text"))}
        if self.tone(f"{where}.tone", raw.get("tone")):
            out["tone"] = raw["tone"]
        if raw.get("key"):
            out["key"] = self.uses_key = True
        if raw.get("note"):
            out["note"] = raw["note"]
        return out

    def steps(self, where, raw_steps, shared, used_shared):
        """use 로 끌어온 공통 구간을 펼치고 시간 순으로 놓는다. 못 찾은 use 가 있었는지도 돌려준다."""
        flat, whole = [], True
        if not isinstance(raw_steps, list):
            self.error(f"{where}: 단계의 목록이어야 한다")
            return flat, False
        for number, raw in enumerate(raw_steps):
            at = f"{where}[{number}]"
            if isinstance(raw, dict) and "use" in raw:
                self.only(at, raw, {"use", "shift"})
                if raw["use"] not in shared:
                    self.error(f"{at}: shared 에 없는 이름이다: 「{raw['use']}」")
                    whole = False
                    continue
                used_shared.add(raw["use"])
                shift = raw.get("shift") or 0
                if not isinstance(shift, (int, float)):
                    self.error(f"{at}.shift: 숫자여야 한다")
                    shift = 0
                for inner_number, inner in enumerate(shared[raw["use"]]):
                    step = dict(self.only(f"shared.{raw['use']}[{inner_number}]", inner, STEP))
                    if isinstance(step.get("t"), (int, float)):
                        step["t"] = round(step["t"] + shift, 3)
                    flat.append((f"shared.{raw['use']}[{inner_number}]", step))
            else:
                flat.append((at, dict(self.only(at, raw, STEP))))
        good = []
        for at, step in flat:
            if isinstance(step.get("t"), (int, float)) and not isinstance(step.get("t"), bool):
                good.append((at, step))
            else:
                self.error(f"{at}: t 는 숫자여야 한다")
        own = [step["t"] for at, step in good if at.startswith(where)]  # 공통 구간 사이에 끼워 적는 것은 흔한 일이라 따지지 않는다
        if own != sorted(own):
            self.warn(f"{where}: 단계가 시간 순서로 적혀 있지 않아 다시 줄 세웠다. t 를 잘못 적은 곳이 없는지 본다")
        return sorted(good, key=lambda pair: pair[1]["t"]), whole

    def scenario(self, number, raw, screens, shared, state_keys, channels, used, used_shared):
        where = f"scenarios[{number}]"
        raw = self.only(where, raw, {"id", "group", "kind", "tab", "title", "text", "verdict", "end", "steps"})
        name = raw.get("id")
        if not isinstance(name, str) or not re.match(r"\A[A-Za-z0-9_-]+\Z", name):
            self.error(f"{where}.id: 영문, 숫자, _ - 로 적는다. 주소 뒤에 붙는 이름이다")
            name = f"s{number}"
        where = f"scenarios[{number}] {name}"
        out = {
            "id": name, "group": raw.get("group"), "kind": self.tone(f"{where}.kind", raw.get("kind")),
            "title": self.text(f"{where}.title", raw.get("title")), "text": raw.get("text") or "", "verdict": [], "steps": [],
        }
        out["tab"] = raw.get("tab") or name
        if self.groups and out["group"] not in self.groups:
            self.error(f"{where}.group: groups 에 없는 이름이다: 「{out['group']}」")
        for i, pill in enumerate(raw.get("verdict") or []):
            if not isinstance(pill, list) or len(pill) != 2:
                self.error(f"{where}.verdict[{i}]: [색, 글] 두 칸이다. 색이 없으면 null 을 쓴다")
                continue
            out["verdict"].append([self.tone(f"{where}.verdict[{i}]", pill[0]), self.text(f"{where}.verdict[{i}]", pill[1])])

        screen = dialog = sheet = None
        ids = {"dialog": set(), "sheet": set()}
        last_scene = None
        listed, whole = self.steps(f"{where}.steps", raw.get("steps"), shared, used_shared)
        for at, raw_step in listed:
            step = {"t": raw_step["t"], "say": []}
            moved = False
            if "screen" in raw_step:
                if raw_step["screen"] not in screens:
                    self.error(f"{at}: screens 에 없는 화면이다: 「{raw_step['screen']}」")
                    whole = False
                else:
                    if screen and screens[screen]["layer"] != screens[raw_step["screen"]]["layer"]:
                        moved = True
                        if last_scene is not None and 0 < step["t"] - last_scene < SCENE_GAP:
                            self.warn(f"{at}: 앞 화면이 바뀐 지 {step['t'] - last_scene:.2f}초 만에 또 바뀐다. "
                                      f"움직임이 끝나게 {SCENE_GAP}초 넘게 띄운다")
                        last_scene = step["t"]
                    screen = step["screen"] = raw_step["screen"]
                    used.add(screen)
            if "nav" in raw_step:
                if raw_step["nav"] not in ("push", "pop"):
                    self.error(f"{at}: nav 는 push | pop 중 하나다")
                elif "screen" not in raw_step:
                    self.warn(f"{at}: nav 는 screen 을 바꾸는 단계에서만 쓰인다")
                else:
                    step["nav"] = raw_step["nav"]
            if "dialog" in raw_step:
                dialog, ids["dialog"] = self.overlay(f"{at}.dialog", raw_step["dialog"], False)
                step["dialog"] = dialog
            if "sheet" in raw_step:
                sheet, ids["sheet"] = self.overlay(f"{at}.sheet", raw_step["sheet"], True)
                step["sheet"] = sheet
            if "toast" in raw_step:
                toast = raw_step["toast"]
                if isinstance(toast, str):
                    toast = {"text": toast}
                if toast is not None:
                    toast = dict(self.only(f"{at}.toast", toast, {"text", "tone", "for"}))
                    toast["text"] = self.text(f"{at}.toast.text", toast.get("text"))
                    if toast.get("for") is not None and not isinstance(toast["for"], (int, float)):
                        self.error(f"{at}.toast.for: 보여 줄 시간(초)이다")
                    self.tone(f"{at}.toast.tone", toast.get("tone"), page=False)
                step["toast"] = toast
            if raw_step.get("set"):
                step["set"] = {}
                for key, value in self.only(f"{at}.set", raw_step["set"], state_keys).items():
                    step["set"][key] = self.state_value(f"{at}.set.{key}", value)
            says = raw_step.get("say") or []
            for i, say in enumerate(says if isinstance(says, list) else [says]):
                say = self.only(f"{at}.say[{i}]", say, {"ch", "text", "tone", "key"})
                row = {"ch": self.text(f"{at}.say[{i}].ch", say.get("ch")), "text": self.text(f"{at}.say[{i}].text", say.get("text"))}
                if row["ch"] and row["ch"] not in channels:
                    self.warn(f"{at}: channels 에 없는 채널이다: 「{row['ch']}」. 같은 채널을 다른 이름으로 적지 않았는지 본다")
                if self.tone(f"{at}.say[{i}].tone", say.get("tone")):
                    row["tone"] = say["tone"]
                if say.get("key"):
                    row["key"] = self.uses_key = True
                step["say"].append(row)
            if raw_step.get("mark"):
                step["mark"] = self.text(f"{at}.mark", raw_step["mark"])
            if raw_step.get("tap") is not None and (whole or screen):
                tap = step["tap"] = str(raw_step["tap"])
                top = "dialog" if dialog else "sheet" if sheet else None
                on_screen = screens[screen]["ids"] if screen in screens else set()
                if top and tap not in ids[top]:
                    hint = ""
                    if raw_step.get(top):
                        hint = f" 이 단계에서 {top} 를 띄웠다. 누르는 단계와 띄우는 단계를 나눈다."
                    elif tap in on_screen:
                        hint = " 아래 화면에는 있지만 덮여 있어 누를 수 없다."
                    self.error(f"{at}: 떠 있는 {top} 에 없는 id 를 눌렀다: 「{tap}」.{hint} "
                               f"누를 수 있는 id: {', '.join(sorted(ids[top])) or '없음'}")
                elif not top and tap not in on_screen:
                    self.error(f"{at}: 그 순간의 화면({screen})에 없는 id 를 눌렀다: 「{tap}」. 누르는 단계와 결과 단계를 "
                               f"나눴는지, 부품에 id 를 줬는지 본다. 누를 수 있는 id: {', '.join(sorted(on_screen)) or '없음'}")
                elif moved:
                    self.warn(f"{at}: 누르기와 화면 전환이 한 단계에 있어 누른 표시가 바뀐 뒤의 화면에 찍힌다. "
                              f"누르는 단계와 결과 단계를 나눈다")
            out["steps"].append(step)
        if not out["steps"]:
            self.error(f"{where}: steps 가 비어 있다")
            return out
        out["start"] = out["steps"][0]["t"]
        if whole and not any("screen" in step for step in out["steps"] if step["t"] == out["start"]):
            self.error(f"{where}: 가장 이른 단계(t={out['start']})에 screen 이 있어야 한다. 없으면 처음에 빈 화면이 보인다")
        last = out["steps"][-1]["t"]
        end = raw.get("end")
        if end is None:
            end = round(last + 1.5, 3)
        elif not isinstance(end, (int, float)) or end <= out["start"]:
            self.error(f"{where}.end: 첫 단계의 t({out['start']}) 보다 큰 숫자여야 한다")
            end = last + 1.5
        elif end < last:
            self.warn(f"{where}: end({end}) 뒤에 있는 단계는 재생되지 않는다")
        out["end"] = end
        return out

    # ── 전체 ──
    def run(self):
        data = self.data = self.only("데이터", self.data, TOP)
        self.duplicates(data, "")
        mode = data.get("mode")
        if mode not in ("fast", "full"):
            self.error("mode: fast | full 중 하나를 적는다")
        lists = {}
        for key, what in (("groups", "그룹 이름"), ("channels", "타임라인에 쓸 채널 이름"), ("assumptions", "전제")):
            lists[key] = data.get(key) or []
            if not isinstance(lists[key], list) or not all(isinstance(item, str) and item for item in lists[key]):
                self.error(f"{key}: {what}의 목록이어야 한다")
                lists[key] = []
            elif not lists[key] and key != "assumptions":
                self.error(f"{key}: {what}이 하나 이상 있어야 한다")
        self.groups, channels = lists["groups"], lists["channels"]
        words = {}
        for key in ("eyebrow", "lead", "timeNote", "sourceBase", "footnote"):
            words[key] = data.get(key) or ""
            if not isinstance(words[key], str):
                self.error(f"{key}: 글이어야 한다")
                words[key] = ""

        screens = self.screens()
        state, state_keys = [], set()
        for i, row in enumerate(data.get("state") or []):
            row = self.only(f"state[{i}]", row, {"key", "initial"})
            key = self.text(f"state[{i}].key", row.get("key"))
            if key in state_keys:
                self.error(f"state[{i}]: 같은 항목이 두 번 나온다: 「{key}」")
            state_keys.add(key)
            state.append({"key": key, "initial": self.state_value(f"state[{i}].initial", row.get("initial", "—"))})

        shared = data.get("shared") or {}
        if not isinstance(shared, dict) or not all(isinstance(steps, list) for steps in shared.values()):
            self.error("shared: {이름: [단계, ...]} 꼴이어야 한다")
            shared = {}
        used, used_shared, seen_ids, scenarios = set(), set(), set(), []
        raw_scenarios = data.get("scenarios")
        if not isinstance(raw_scenarios, list) or not raw_scenarios:
            self.error("scenarios: 시나리오가 하나 이상 있어야 한다")
            raw_scenarios = []
        for number, raw in enumerate(raw_scenarios):
            one = self.scenario(number, raw, screens, shared, state_keys, channels, used, used_shared)
            if one["id"] in seen_ids:
                self.error(f"scenarios[{number}]: 같은 id 가 두 번 나온다: 「{one['id']}」")
            seen_ids.add(one["id"])
            scenarios.append(one)
        if len(scenarios) > 20:
            self.warn(f"시나리오가 {len(scenarios)}개다. 20개를 넘으면 한눈에 고르기 어려우니 데모를 나눈다")
        if scenarios:
            for name in screens:
                if name not in used and name not in self.extended:
                    self.warn(f"screens.{name}: 어느 시나리오에도 쓰이지 않는다")
            for name in shared:
                if name not in used_shared:
                    self.warn(f"shared.{name}: 어느 시나리오에도 쓰이지 않는다")

        decisions = []
        for i, raw in enumerate(data.get("decisions") or []):
            raw = self.only(f"decisions[{i}]", raw, {"title", "text", "go"})
            if raw.get("go") is not None and raw["go"] not in seen_ids:
                self.error(f"decisions[{i}].go: 없는 시나리오다: 「{raw['go']}」")
            decisions.append({"title": self.text(f"decisions[{i}].title", raw.get("title")), "text": raw.get("text") or "", "go": raw.get("go")})
        sources = []
        for i, raw in enumerate(data.get("sources") or []):
            raw = {"label": raw} if isinstance(raw, str) else self.only(f"sources[{i}]", raw, {"label", "url", "note"})
            sources.append({"label": self.text(f"sources[{i}].label", raw.get("label")), "url": raw.get("url") or "", "note": raw.get("note") or ""})
        base = words["sourceBase"]
        if re.search(r"/(blob|tree)/(main|master|develop|trunk)(/|$)", base):
            self.warn("sourceBase 가 브랜치를 가리킨다. 코드가 바뀌면 줄 번호가 어긋나니 커밋으로 고정한다")

        legend = self.legend(data.get("legend"))
        screens = {name: screen for name, screen in screens.items() if name in used}
        self.evidence(mode, screens)

        whole = json.dumps(data, ensure_ascii=False)
        foot = "화면은 목업이다. 시간은 흐름을 보여 주려고 넣은 예시값이다."
        if "(가칭)" in whole:
            foot += " (가칭)이 붙은 이름은 아직 정해지지 않았다."
        if words["footnote"]:
            foot += " " + words["footnote"]
        for screen in screens.values():
            del screen["ids"]
        return {
            "mode": mode, "title": self.text("title", data.get("title")), "eyebrow": words["eyebrow"],
            "lead": words["lead"], "assumptions": lists["assumptions"], "timeNote": words["timeNote"],
            "legend": legend, "usesKey": self.uses_key, "state": state, "screens": screens,
            "groups": self.groups, "scenarios": scenarios, "decisions": decisions, "sources": sources,
            "sourceBase": base, "footnote": foot,
        }

    def duplicates(self, node, path):
        if isinstance(node, Obj):
            for key, first, second in node.dups:
                if path == ".legend":
                    self.warn(f"legend: 색 「{key}」 에 뜻이 둘 붙었다(「{first}」, 「{second}」). 색 하나에는 뜻 하나만 둔다")
                else:
                    self.error(f"{path.lstrip('.') or '데이터'}: 같은 키가 두 번 나온다: 「{key}」. JSON 은 뒤의 것으로 조용히 덮어쓴다")
            for key, value in node.items():
                self.duplicates(value, f"{path}.{key}")
        elif isinstance(node, list):
            for i, value in enumerate(node):
                self.duplicates(value, f"{path}[{i}]")

    def legend(self, raw):
        """색 하나에 뜻 하나. 페이지에 쓰인 색마다 뜻이 정확히 하나 있는지 본다."""
        rows = list(raw.items()) if isinstance(raw, dict) else raw or []
        if not isinstance(rows, list):
            rows = [None]
        legend, meanings = [], {}
        for row in rows:
            if not isinstance(row, (list, tuple)) or len(row) != 2 or not isinstance(row[1], str):
                self.error("legend: {색: 뜻} 이거나 [색, 뜻] 의 목록이어야 한다")
                continue
            color, meaning = row
            if not self.tone("legend", color, page=False):
                continue
            known = dict(legend)
            if color in known:
                if known[color] != meaning:
                    self.warn(f"legend: 색 「{color}」 에 뜻이 둘 붙었다(「{known[color]}」, 「{meaning}」). 색 하나에는 뜻 하나만 둔다")
                continue
            if meaning in meanings:
                self.warn(f"legend: 뜻 「{meaning}」 에 색이 둘 붙었다({meanings[meaning]}, {color}). 한 색으로 모은다")
            meanings[meaning] = color
            legend.append([color, meaning])
        known = dict(legend)
        for color, where in self.tones.items():
            if color in known:
                continue
            if color == "fail":
                legend.append(["fail", "실패"])
            else:
                self.warn(f"{where}: legend 에 뜻이 없는 색을 썼다: 「{color}」. 뜻을 적거나 색을 뺀다")
        return legend

    def evidence(self, mode, screens):
        bare = {}  # 바탕 화면 -> 근거가 없는 화면 id 들. 변형은 바탕 화면의 근거를 물려받으므로 한데 묶는다
        for name, screen in screens.items():
            if not screen["source"] and not screen["estimated"]:
                bare.setdefault(screen["layer"], []).append(name)
        if mode == "full":
            for names in bare.values():
                self.warn(f"full 모드: 화면 {', '.join(names)} 에 source 도 estimated 도 없다. "
                          f"무엇을 보고 그렸는지 적거나 추정으로 표시한다")
        elif bare:
            self.notes.append(f"fast 모드: 근거를 적지 않은 화면이 {len(bare)}개 있다. 페이지에는 화면이 근사라고 안내된다. "
                              f"검토나 공유에 쓸 것이면 mode 를 full 로 바꾸고 화면마다 source 나 estimated 를 적는다")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("data", help="시나리오 데이터(JSON)")
    parser.add_argument("--out", help="만들 HTML 파일")
    parser.add_argument("--check", action="store_true", help="검사만 한다")
    args = parser.parse_args()
    if not args.out and not args.check:
        parser.error("--out 이나 --check 가 있어야 한다")
    try:
        data = json.loads(Path(args.data).read_text(encoding="utf-8"), object_pairs_hook=pairs)
    except (OSError, ValueError) as error:
        sys.exit(f"오류  데이터를 읽지 못했다: {error}")

    build = Build(data)
    page = build.run()
    for line in build.errors:
        print(f"오류  {line}")
    for line in build.warnings:
        print(f"경고  {line}")
    for line in build.notes:
        print(f"알림  {line}")
    print(f"시나리오 {len(page['scenarios'])}개, 화면 {len(page['screens'])}개, 오류 {len(build.errors)}, 경고 {len(build.warnings)}")
    if build.errors:
        return 1
    if args.check:
        return 0
    payload = json.dumps(page, ensure_ascii=False, separators=(",", ":"))
    for raw, safe in (("<", "\\u003c"), (">", "\\u003e"), ("&", "\\u0026"), ("\u2028", "\\u2028"), ("\u2029", "\\u2029")):
        payload = payload.replace(raw, safe)
    title = re.sub(r"[<>&]", "", page["title"])
    try:
        html = TEMPLATE.read_text(encoding="utf-8")
    except OSError as error:
        sys.exit(f"오류  틀을 읽지 못했다: {error}")
    if "/*PLAYBACK_DATA*/" not in html:
        sys.exit(f"오류  틀에 데이터를 넣을 자리(/*PLAYBACK_DATA*/)가 없다: {TEMPLATE}")
    html = html.replace("PLAYBACK_TITLE", title, 1).replace("/*PLAYBACK_DATA*/", payload, 1)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(html, encoding="utf-8")
    print(f"만듦  {out} ({len(html.encode('utf-8')) // 1024} KB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
