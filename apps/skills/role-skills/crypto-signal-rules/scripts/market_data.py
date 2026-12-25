#!/usr/bin/env python3
"""비트코인 지표의 오늘 값을 공개 API 에서 받아 표로 낸다. 키도 설치도 필요 없다.

    python3 market_data.py

받지 못한 값은 「확인 불가」로 적는다. 판정 기준은 SKILL.md 의 H1, H4, H5 와 같다.
"""
import json
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
from statistics import fmean

KST = timezone(timedelta(hours=9))
URLS = {
    "coinmetrics": "https://community-api.coinmetrics.io/v4/timeseries/asset-metrics?assets=btc"
                   "&metrics=PriceUSD,CapMVRVCur,HashRate&frequency=1d&page_size=400&paging_from=end",
    "fng": "https://api.alternative.me/fng/?limit=2",
    "binance_funding": "https://fapi.binance.com/fapi/v1/fundingRate?symbol=BTCUSDT&limit=3",
    "bybit_funding": "https://api.bybit.com/v5/market/funding/history?category=linear&symbol=BTCUSDT&limit=3",
    "upbit": "https://api.upbit.com/v1/ticker?markets=KRW-USDT,KRW-BTC",
    "binance_price": "https://api.binance.com/api/v3/ticker/price?symbol=BTCUSDT",
}


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request, timeout=20) as response:
        return json.load(response)


def kst(ms):
    return datetime.fromtimestamp(ms / 1000, KST).strftime("%Y-%m-%d %H:%M")


def average(values, days, end):
    return fmean(values[end - days:end])


def price(raw):
    days = sorted(raw["coinmetrics"]["data"], key=lambda d: d["time"])
    p = [float(d["PriceUSD"]) for d in days]
    return (f"${p[-1]:,.0f} (7일 {p[-1] / p[-8] - 1:+.1%}, 30일 {p[-1] / p[-31] - 1:+.1%})", "",
            days[-1]["time"][:10], "CoinMetrics 일봉")


def mvrv(raw):
    last = max(raw["coinmetrics"]["data"], key=lambda d: d["time"])
    value = float(last["CapMVRVCur"])
    if value < 1:
        verdict = "H1 강: 1~2년 보유의 매수 근거"
    elif value <= 1.3:
        verdict = "H1: 1년 보유에 우호"
    elif value <= 3:
        verdict = "H1: 근거 없음"
    else:
        verdict = "H1: 과열, 비중 축소 근거"
    return f"{value:.3f}", verdict, last["time"][:10], "CoinMetrics"


def hash_ribbon(raw):
    days = sorted(raw["coinmetrics"]["data"], key=lambda d: d["time"])
    h, p = [float(d["HashRate"]) for d in days], [float(d["PriceUSD"]) for d in days]
    above = [average(h, 30, end) > average(h, 60, end) for end in range(60, len(h) + 1)]
    cross = next((i for i in range(len(above) - 1, 0, -1) if above[i] != above[i - 1]), None)
    when = days[cross + 59]["time"][:10] if cross else "받은 기간 안에 없음"
    momentum = fmean(p[-10:]) > fmean(p[-20:])
    if above[-1]:
        verdict = "H4 약~중: 6개월 이상 보유의 보조 근거" + (", 가격 모멘텀 있음" if momentum else ", 가격 모멘텀 없음")
    else:
        verdict = "H4: 회복 전이라 근거 없음"
    return (f"30일선이 60일선 {'위' if above[-1] else '아래'} (마지막 교차 {when})", verdict,
            days[-1]["time"][:10], "CoinMetrics 해시레이트로 계산")


def fear_greed(raw):
    today, before = raw["fng"]["data"][:2]
    value = int(today["value"])
    if value <= 20:
        verdict = "H5 약: 30일 반등만, 이것만으로 사지 않는다"
    elif value >= 80:
        verdict = "H5: 매도 신호 아님"
    else:
        verdict = "H5: 근거 없음"
    return (f"{value} (전날 {before['value']})", verdict,
            kst(int(today["timestamp"]) * 1000)[:10], "alternative.me")


def funding(raw):
    try:
        rows = [(int(r["fundingTime"]), float(r["fundingRate"])) for r in raw["binance_funding"]]
        source = "Binance"
    except (KeyError, TypeError, ValueError):
        rows = [(int(r["fundingRateTimestamp"]), float(r["fundingRate"]))
                for r in raw["bybit_funding"]["result"]["list"]]
        source = "Bybit"
    value = fmean(rate for _, rate in rows)
    if value < 0:
        verdict = "H5 중: 1~3개월 매수 근거"
    elif value > 0.0003:
        verdict = "H5: 과열 경고"
    else:
        verdict = "H5: 근거 없음"
    return f"{value:+.4%} (8시간마다, 최근 3회 평균)", verdict, kst(max(t for t, _ in rows)), source


def korea(raw):
    ticker = {t["market"]: t for t in raw["upbit"]}
    won, usdt = ticker["KRW-BTC"], ticker["KRW-USDT"]["trade_price"]
    premium = won["trade_price"] / (float(raw["binance_price"]["price"]) * usdt) - 1
    return (f"₩{won['trade_price']:,.0f} (김치프리미엄 {premium:+.2%})", "",
            kst(won["timestamp"]), "Upbit, Binance")


ROWS = {"BTC 가격": price, "업비트 가격": korea, "MVRV": mvrv, "해시 리본": hash_ribbon,
        "Fear & Greed": fear_greed, "펀딩비": funding}


def table(raw):
    lines = ["| 지표 | 값 | 판정 | 기준 시각 | 출처 |", "|---|---|---|---|---|"]
    for name, read in ROWS.items():
        try:
            cells = read(raw)
        except (KeyError, IndexError, TypeError, ValueError, ZeroDivisionError):
            cells = ("확인 불가", "", "", "")
        lines.append("| " + " | ".join([name, *cells]) + " |")
    return "\n".join(lines)


def main():
    raw = {}
    with ThreadPoolExecutor() as pool:
        for name, job in {name: pool.submit(fetch, url) for name, url in URLS.items()}.items():
            try:
                raw[name] = job.result()
            except (OSError, ValueError) as error:
                print(f"{name}: {error}")
    print(table(raw))


if __name__ == "__main__":
    main()
