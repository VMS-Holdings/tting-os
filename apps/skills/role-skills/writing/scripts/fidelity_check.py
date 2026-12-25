#!/usr/bin/env python3
"""고친 글이 원문과 같은 말을 하는지 견준다.

    python3 scripts/fidelity_check.py <원문 파일> <고친 글 파일>

1. 변경률: 글자 기준으로 얼마나 바뀌었는지 낸다. 30%를 넘으면 지나친 손질을 의심하고,
   50%를 넘으면 멈춘다. 같은 문장은 그대로 맞추고 바뀐 문장 안에서 글자를 견준다.
2. 대조: 숫자와 단위, 따옴표 인용, 코드 표시, 주소, 한정어, 부정, 인과 표현의 개수를
   두 글에서 세어 다르면 「빠짐」, 「더해짐」, 「단위가 바뀜」으로 알린다.
3. 관문: 고친 글에 남은 줄표, 문장을 대신한 화살표, 등호 압축을 막는다.
4. 후보: 한곳에 몰린 표현과 세 번 이상 되풀이된 어구를 보여 준다. 고칠지는 읽고 정한다.

종료 코드: 0 깨끗함, 1 살펴볼 것이 있음(대조, 관문, 변경률 30% 초과), 2 변경률 50% 초과,
3 사용법이나 파일 오류. 후보는 종료 코드를 바꾸지 않는다.

개수만 센다. 부정이 걸리는 범위, 문장 사이의 관계, 한글로 쓴 수(두 번, 세 배)는 세지 못한다.
"""
import difflib
import re
import sys
from collections import Counter
from pathlib import Path

SUSPECT, STOP, REPEAT = 0.30, 0.50, 3

FENCE = re.compile(r"(?ms)^[ \t]*(```|~~~).*?^[ \t]*\1[ \t]*$")
CODE = re.compile(r"`[^`\n]+`")
URL = re.compile(r"https?://[^\s)>\]\"']+")
QUOTE = re.compile(r'"([^"\n]{1,300})"|“([^”\n]{1,300})”|「([^」\n]{1,300})」|『([^』\n]{1,300})』')
UNIT = ("%p|%|퍼센트포인트|퍼센트|밀리초|ms|영업일|시간|개월|분기|번째|초|분|시|일|주|달|월|년|"
        "배|명|건|개|원|회|번|차|위|곳|장|줄|쪽|권|편|KB|MB|GB|TB|km|kg|cm|mm|px|pt")
# 날짜(2026-03-04)와 시각(14:20)은 한 덩어리로 세고 단위를 붙이지 않는다. 띄어 쓴 단위는 뒤에
# 조사나 문장 부호가 올 때만 단위로 본다. 「3 개선」의 「개」를 단위로 읽지 않기 위해서다.
NUMBER = re.compile(
    rf"(\d{{4}}-\d{{2}}-\d{{2}}|\d{{1,2}}:\d{{2}}(?::\d{{2}})?)"
    rf"|(\d+(?:,\d{{3}})*(?:\.\d+)*[백천만억조]*)"
    rf"(?:({UNIT})|\s({UNIT})(?=[^가-힣]|$|[을를이가은는의에도로과와만까부입으씩짜쯤]))?")

# 한정어는 이름마다 센다. 뜻이 같은 말은 한 이름으로 묶어, 그 안에서 바꿔 쓴 것은 알리지 않는다.
QUALIFIERS = {name: re.compile(pattern, re.M) for name, pattern in {
    # 어림
    "약": r"(?<![가-힣])약\s?(?=\d)", "대략": "대략|얼추", "정도": "정도", "가량": "가량", "쯤": "쯤",
    "안팎": r"안팎|(?<![국사])내외", "거의": "거의", "남짓": "남짓",
    # 범위와 한도
    "최대": "최대", "최소": "최소", "적어도": "적어도", "이상": r"이상(?![하한해했적형징스])",
    "이하": "이하", "미만": "미만", "초과": "초과", "이내": "이내",
    # 양과 빈도
    "일부": r"일부(?!러)", "대부분": "대부분|대다수", "대개": "대개|보통|주로", "모두": r"모두|전부(?!터)|모든",
    "전체": "전체", "항상": "항상|언제나|매번", "가끔": "가끔|때때로|간혹|종종|이따금",
    "자주": "자주|흔히", "드물게": "드물",
    # 조건
    "~만": r"(?<=[가-힣])(?<![지다미불자그천백억])만(?=[\s.,)]|을\s|이\s|은\s|으로|의\s|$)",
    "뿐": "뿐", "한해": r"(?<!제)한해|한하여|한정", "제외": "제외", "다만": r"다만|(?:^|\s)단,", "예외": "예외",
    # 가능성과 추정, 일이 끝났는지
    "~ㄹ 수 있다": r"수(?:도|는)?\s?있", "~것 같다": r"것\s?같|(?<!반)듯",
    "~로 보인다": r"(?:로|으로)\s?보(?:인|입|여(?!\s?[주줄준줍줬]))", "추정": "추정|짐작", "예상": "예상|전망",
    "아마": r"아마(?!추)", "가능성": "가능성", "아직": "아직", "~하는 중": r"(?:확인|검토|진행|조사|논의|준비)\s?중",
    "잠정": "잠정|임시", "예정": "예정|계획",
    # 의무
    "~야 한다": r"[해셔어아여워]야|야만|[가-힣]야\s(?:한다|합니다|해요|했|할|하는|돼요|됩니다|된다|되는)",
    "반드시": r"반드시|꼭(?=\s)|필수", "절대": "절대",
}.items()}
# 부정과 인과는 묶음 전체의 수를 견준다. 「않다」를 「못하다」로 바꾼 것은 알리지 않는다.
NEGATION = re.compile(r"않|(?<!잘)못|없|아니|아닌|아님|아닙|(?<![가-힣])안\s(?=[가-힣])|불가")
CAUSE = re.compile(r"때문|그래서|따라서|그러므로|므로|니까|덕분|탓에|위해|위한|려고|도록|(?:로|으로)\s?인해")

# 후보: (이름, 정규식, 세는 범위, 몇 번부터 보이는지)
HINTS = [(name, re.compile(pattern, re.M), scope, at_least) for name, pattern, scope, at_least in [
    ("~에 대한, ~에 대해", r"에 대한|에 대해", "문단", 3),
    ("~를 통해", r"[을를] 통해", "문단", 3),
    ("추측으로 끝맺기(~로 보인다, ~것 같다)",
     r"(?:로|으로) 보(?:인다|여요|입니다)|것 같(?:다|아요|습니다)", "문단", 3),
    ("결산 접속어(결론적으로, 따라서, 요약하면)", r"결론적으로|따라서|요약하면|요컨대|이를 통해", "글", 3),
    ("A 가 아니라 B", r"[이가] 아니라|[이가] 아닌,|에 그치지 않", "글", 2),
    ("결말 공식(~할 때다, ~인 셈이다)", r"[할될] 때(?:다|예요|입니다)[.]|[인는] 셈", "글", 2),
    ("권고로 끝맺기(~해야 한다, ~할 필요가 있다)",
     r"야 (?:한다|합니다|해요)[.]|필요가 있(?:다|어요|습니다)[.]", "글", 5),
    ("내용 없는 예고(다음과 같다, 두 가지다)", r"다음과 같|[두세네] 가지(?:다|예요|입니다)[.]", "글", 1),
    ("근거보다 앞선 총평(핵심은, 결론부터 말하면)", r"핵심은|결론부터 말하면|중요한 것은|중요한 점은", "글", 1),
    ("메모처럼 끝난 줄(~임, ~함, ~필요)",
     r"^(?![ \t]*#).*(?:[가-힣](?:(?<![게책모])임|(?<!포)함|됨)|했음|있음|없음|필요|예정)[.]?[ \t]*$", "글", 1),
    ("가운뎃점 나열", r"[가-힣A-Za-z0-9]·[가-힣A-Za-z0-9]", "글", 1),
]]
METAPHOR = re.compile(
    r"(\S+)\s(자리|칸|갈래|축|층|뼈대|기둥|덩어리)(?=[을를이가은는에의도로라다인입였]|[\s.,]|$)", re.M)
OPENER = re.compile(r"(?:또한|게다가|아울러|더불어|그리고|나아가)[,\s]")


def _blank(match):
    return re.sub(r"[^\n]", " ", match.group(0))


def no_code(text):
    """코드 블록, 코드 표시, 주소를 빈칸으로 바꾼 글. 줄 수는 그대로다."""
    for pattern in (FENCE, CODE, URL):
        text = pattern.sub(_blank, text)
    return text


def prose(text):
    """관문과 후보가 보는 글. 인용 줄, 표 줄, 따옴표 안은 남의 글이나 자료라 뺀다."""
    text = QUOTE.sub(_blank, no_code(text))
    return "\n".join("" if line.lstrip().startswith((">", "|")) else line for line in text.split("\n"))


def sentences(text):
    out = []
    for line in FENCE.sub("", text).split("\n"):
        out += [part.strip() for part in re.split(r"(?<=[.!?])\s+", line) if part.strip()]
    return out


def clip(text, width=64):
    text = " ".join(text.split())
    return text if len(text) <= width else text[:width - 1] + "…"


def numbers(text):
    """(쉼표를 뺀 값, 단위, 글에 적힌 모양) 의 목록."""
    return [(m.group(1) or m.group(2).replace(",", ""), m.group(3) or m.group(4) or "", m.group(0).strip())
            for m in NUMBER.finditer(no_code(text))]


def quotes(text):
    return [" ".join(next(g for g in m.groups() if g).split()) for m in QUOTE.finditer(no_code(text))]


EXTRACT = {
    "숫자": lambda text: [value for value, _, _ in numbers(text)],
    "인용": quotes,
    "코드": lambda text: CODE.findall(FENCE.sub(" ", text)),
    "주소": lambda text: [url.rstrip(".,;:") for url in URL.findall(text)],
    "한정어": lambda text: [name for name, rx in QUALIFIERS.items() for _ in rx.finditer(no_code(text))],
    "부정": lambda text: ["부정 표현"] * len(NEGATION.findall(no_code(text))),
    "인과": lambda text: ["인과 표현"] * len(CAUSE.findall(no_code(text))),
}


def _matched(a, b):
    """두 글에서 같은 순서로 남은 글자 수. 긴 구간은 어절 단위로 센다."""
    if len(a) * len(b) > 4_000_000:
        a, b = a.split(" "), b.split(" ")
        blocks = difflib.SequenceMatcher(None, a, b, autojunk=False).get_matching_blocks()
        return sum(len(word) + 1 for m in blocks for word in a[m.a:m.a + m.size])
    return sum(m.size for m in difflib.SequenceMatcher(None, a, b, autojunk=False).get_matching_blocks())


def change_rate(before, after):
    a, b = (" ".join(text.split()) for text in (before, after))
    if not a and not b:
        return 0.0
    units_a, units_b = (re.findall(r"[^.!?]*[.!?]+\s*|[^.!?]+$", text) for text in (a, b))
    same = 0
    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, units_a, units_b, autojunk=False).get_opcodes():
        if tag == "equal":
            same += sum(map(len, units_a[i1:i2]))
        elif tag == "replace":
            same += _matched("".join(units_a[i1:i2]), "".join(units_b[j1:j2]))
    return min(1.0, max(0.0, 1 - 2 * same / (len(a) + len(b))))


def contrast(before, after):
    """원문과 고친 글에서 개수가 달라진 것. 바뀐 문장 가운데 그 말이 든 것을 두 개까지 붙인다."""
    kept = set(sentences(before)) & set(sentences(after))
    changed = {"원문": [s for s in sentences(before) if s not in kept],
               "고친 글": [s for s in sentences(after) if s not in kept]}
    shown = {value: raw for text in (after, before) for value, _, raw in numbers(text)}
    lines = []
    for kind, extract in EXTRACT.items():
        count_b, count_a = Counter(extract(before)), Counter(extract(after))
        found = {side: [(s, set(extract(s))) for s in group] for side, group in changed.items()}
        for key in sorted(set(count_b) | set(count_a)):
            if count_b[key] == count_a[key]:
                continue
            side, verb = ("원문", "빠짐") if count_a[key] < count_b[key] else ("고친 글", "더해짐")
            name = shown.get(key, key) if kind == "숫자" else key
            lines.append(f"[{kind}] {verb}: {name} (원문 {count_b[key]}번, 고친 글 {count_a[key]}번)")
            lines += [f"      {side}: {clip(s)}" for s, keys in found[side] if key in keys][:2]
    pairs_b, pairs_a = (Counter((value, unit) for value, unit, _ in numbers(text)) for text in (before, after))
    gone, came = pairs_b - pairs_a, pairs_a - pairs_b
    for value in sorted({value for value, _ in gone} & {value for value, _ in came}):
        was, now = (", ".join(sorted(v + u for (v, u), n in side.items() if v == value for _ in range(n)))
                    for side in (gone, came))
        if was.count(",") == now.count(","):
            lines.append(f"[숫자] 단위가 바뀜: 원문 {was} / 고친 글 {now}")
    return lines


def gate(text):
    """줄표, 문장을 대신한 화살표, 등호 압축이 든 (이름, 행, 줄). 숫자 사이의 화살표와 범위 줄표는 둔다."""
    raw, hits = text.split("\n"), []
    for number, line in enumerate(prose(text).split("\n"), 1):
        for m in re.finditer(r"[—―–ㅡ→⇒↔←⇐]|(?<=[가-힣])=(?=[^\s=>])", line):
            mark, left, right = m.group(0), line[:m.start()].rstrip(), line[m.end():].lstrip()
            between_numbers = re.search(r"[\d%p)]$", left) and re.match(r"[+\-−(]?\d", right)
            if mark in "–→⇒↔←⇐" and between_numbers:
                continue
            name = "등호 압축" if mark == "=" else "줄표" if mark in "—―–ㅡ" else "화살표"
            hits.append((name, number, raw[number - 1].strip()))
    return hits


def _adnominal(word):
    """앞말이 지시어이거나 받침 ㄴ, ㄹ 로 끝나는 꾸미는 말인가."""
    last = word[-1:]
    return last in "이그저두세" or ("가" <= last <= "힣" and (ord(last) - 0xAC00) % 28 in (4, 8))


def repeats(text):
    """두세 어절짜리 같은 어구가 REPEAT 번 이상 나온 것."""
    counts = Counter()
    for sentence in sentences(prose(text)):
        words = [w for w in (w.strip(".,!?:;()[]*_#\"'") for w in sentence.split()) if w]
        for size in (2, 3):
            counts.update(" ".join(words[i:i + size]) for i in range(len(words) - size + 1))
    found = {gram: n for gram, n in counts.items() if n >= REPEAT and len(gram.replace(" ", "")) >= 4}
    longer = [gram for gram in found if gram.count(" ") == 2]
    return {gram: n for gram, n in found.items()
            if gram.count(" ") == 2 or not any(gram in big and found[big] == n for big in longer)}


def hints(before, after):
    body, lines = prose(after), []
    for name, rx, scope, at_least in HINTS:
        blocks = [body] if scope == "글" else [p for p in re.split(r"\n[ \t]*\n", body) if p.strip()]
        for block in blocks:
            count = len(rx.findall(block))
            if count >= at_least:
                where = "글 전체에" if scope == "글" else f"「{clip(block, 24)}」 문단에"
                lines.append(f"[후보] {name}: {where} {count}번")
    run = 0
    for sentence in sentences(body) + [""]:
        run = run + 1 if OPENER.match(sentence) else 0
        if run == 2:
            lines.append(f"[후보] 접속어로 시작하는 문장이 이어진다: {clip(sentence, 40)}")
    nouns = Counter(m.group(2) for m in METAPHOR.finditer(body) if _adnominal(m.group(1)))
    if nouns:
        listed = ", ".join(f"{noun} {n}번" for noun, n in nouns.most_common())
        lines.append(f"[후보] 대상을 은유로 부른 듯한 말: {listed}")
    old = repeats(before)
    for gram, n in sorted(repeats(after).items(), key=lambda item: (-item[1], -len(item[0])))[:8]:
        lines.append(f"[후보] 되풀이: 「{gram}」 {n}번 (원문 {old.get(gram, 0)}번)")
    return lines


def main(args):
    if len(args) != 2:
        print(__doc__.strip())
        return 0 if args[:1] in (["-h"], ["--help"]) else 3
    try:
        before, after = (Path(arg).read_text(encoding="utf-8") for arg in args)
    except (OSError, UnicodeDecodeError) as error:
        print(f"파일을 읽지 못했다: {error}")
        return 3
    rate = change_rate(before, after)
    originals, remaining = sentences(before), set(sentences(after))
    touched = len([s for s in originals if s not in remaining])
    grade = ("50%를 넘었다. 멈추고 알린다" if rate > STOP else
             "30%를 넘었다. 걸리지 않은 문장까지 고쳤는지 다시 본다" if rate > SUSPECT else "30% 이하")
    print(f"변경률 {rate * 100:.1f}%: {grade}")
    print(f"  원문 {len(originals)}문장 가운데 {touched}문장이 바뀌거나 빠졌다")

    diffs = contrast(before, after)
    print(f"\n대조: {sum(not line.startswith(' ') for line in diffs)}건")
    print("\n".join("  " + line for line in diffs) if diffs else "  개수가 달라진 것이 없다")

    hits, earlier = gate(after), Counter(name for name, _, _ in gate(before))
    print(f"\n관문: {len(hits)}건")
    for name, number, line in hits:
        print(f"  [{name}] {number}행: {clip(line)}")
    for name, count in sorted(Counter(name for name, _, _ in hits).items()):
        if count > earlier[name]:
            print(f"  {name}: 원문 {earlier[name]}번, 고친 글 {count}번. 고치면서 새로 생겼다")
    if not hits:
        print("  걸린 것이 없다")

    candidates = hints(before, after)
    print(f"\n후보: {len(candidates)}건 (읽고 정한다. 종료 코드에 넣지 않는다)")
    print("\n".join("  " + line for line in candidates) if candidates else "  없다")

    code = 2 if rate > STOP else 1 if (diffs or hits or rate > SUSPECT) else 0
    verdict = ("깨끗하다", "살펴볼 것이 있다", "변경률이 50%를 넘어 멈춘다")[code]
    print(f"\n결과: {verdict} (종료 코드 {code})")
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
