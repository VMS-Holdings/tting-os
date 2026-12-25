#!/usr/bin/env python3
"""PNG 가 깨진 결과인지 눈으로 보기 전에 거른다. 설치할 것이 없다.

    python3 png_check.py frames/*.png [--min-kb 10] [--same-size]

파일마다 판정(통과 / 깨짐 의심), 파일 크기, 가로x세로, 사유를 탭으로 나눠 낸다.
깨짐 의심으로 보는 것: PNG 로 읽히지 않는다, 한 가지 색뿐이다, --min-kb 보다 작다,
--same-size 를 줬는데 다른 파일과 가로세로가 다르다.
깨짐 의심이 하나라도 있으면 1 로 끝난다.
"""
import argparse
import struct
import sys
import zlib
from collections import Counter
from pathlib import Path

SIGNATURE = b"\x89PNG\r\n\x1a\n"
CHANNELS = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}  # 색 종류별 채널 수
ADAM7 = ((0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2))


def chunks(data):
    """(종류, 내용)을 차례로 낸다. 서명이 없거나, 조각이 상했거나, 끝이 잘렸으면 ValueError."""
    if data[:8] != SIGNATURE:
        raise ValueError("PNG 가 아니다")
    at = 8
    while at + 12 <= len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        end = at + 12 + length
        if end > len(data):
            break
        body = data[at + 8:end - 4]
        if zlib.crc32(kind + body) != struct.unpack(">I", data[end - 4:end])[0]:
            raise ValueError(f"{kind.decode('latin-1')} 조각이 상했다")
        yield kind, body
        if kind == b"IEND":
            return
        at = end
    raise ValueError("끝이 잘렸다")


def unfilter(kind, line, prev, step):
    """필터가 걸린 한 줄을 원래 바이트로 되돌린다. step 은 왼쪽 화소까지의 바이트 수다."""
    if kind == 0:
        return line
    if kind == 2:
        return prev if not line.strip(b"\0") else bytes((a + b) & 255 for a, b in zip(line, prev))
    out = bytearray(line)
    if kind == 1:
        if not line[step:].strip(b"\0"):
            return line[:step] * (len(line) // step)
        for i in range(step, len(out)):
            out[i] = (out[i] + out[i - step]) & 255
    elif kind == 3:
        for i in range(len(out)):
            left = out[i - step] if i >= step else 0
            out[i] = (out[i] + (left + prev[i]) // 2) & 255
    elif kind == 4:
        for i in range(len(out)):
            a = out[i - step] if i >= step else 0
            b = prev[i]
            c = prev[i - step] if i >= step else 0
            pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
            out[i] = (out[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
    else:
        raise ValueError(f"모르는 필터 {kind}")
    return bytes(out)


def unpack(line, depth, count):
    """8비트보다 얕은 줄을 화소마다 한 바이트로 편다."""
    if depth >= 8:
        return line
    mask = (1 << depth) - 1
    return bytes(line[i * depth >> 3] >> (8 - depth - (i * depth & 7)) & mask for i in range(count))


def rgba(pixel, kind, depth, palette, alpha):
    """화소 하나를 8비트 (r, g, b, a) 로 바꾼다."""
    if kind == 3:
        i = pixel[0]
        rgb = tuple(palette[i * 3:i * 3 + 3]) if palette and i * 3 + 3 <= len(palette) else (0, 0, 0)
        return rgb + (alpha[i] if i < len(alpha) else 255,)
    if depth < 8:
        values = [pixel[0] * 255 // ((1 << depth) - 1)]
    else:
        values = list(pixel[::depth // 8])
    if kind in (0, 4):
        values = values[:1] * 3 + values[1:]
    return tuple(values) + ((255,) if kind in (0, 2) else ())


def one_color(path):
    """(가로, 세로, 색)을 낸다. 색은 그림 전체가 한 가지 색일 때만 (r, g, b, a) 이고 아니면 None 이다."""
    head = palette = None
    alpha, idat = b"", []
    for kind, body in chunks(path.read_bytes()):
        if kind == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif kind == b"PLTE":
            palette = body
        elif kind == b"tRNS":
            alpha = body
        elif kind == b"IDAT":
            idat.append(body)
    if head is None or not idat:
        raise ValueError("그림 자료가 없다")
    width, height, depth, kind, _, _, interlace = head
    if kind not in CHANNELS or depth not in (1, 2, 4, 8, 16) or not width or not height:
        raise ValueError("머리 정보가 이상하다")
    bits = CHANNELS[kind] * depth
    step = max(1, bits // 8)
    unit = step if depth >= 8 else 1
    try:
        raw = zlib.decompress(b"".join(idat))
    except zlib.error:
        raise ValueError("그림 자료를 풀지 못했다") from None
    if interlace:
        passes = [(-(-(width - x) // dx), -(-(height - y) // dy)) for x, y, dx, dy in ADAM7]
    else:
        passes = [(width, height)]
    at, first = 0, None
    for count, rows in passes:
        if count <= 0 or rows <= 0:
            continue
        size = (count * bits + 7) // 8
        prev = bytes(size)
        for _ in range(rows):
            if at + 1 + size > len(raw):
                raise ValueError("그림 자료가 모자라다")
            prev = unfilter(raw[at], raw[at + 1:at + 1 + size], prev, step)
            at += 1 + size
            pixels = unpack(prev, depth, count)
            if first is None:
                first = pixels[:unit]
            if pixels != first * count:
                return width, height, None
    return width, height, rgba(first, kind, depth, palette, alpha)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="+", type=Path, help="PNG 파일")
    parser.add_argument("--min-kb", type=float, default=10, help="이보다 작은 파일은 깨짐 의심으로 본다. 0 이면 보지 않는다 (기본 10)")
    parser.add_argument("--same-size", action="store_true", help="가로세로가 다른 파일을 깨짐 의심으로 본다. 움직이는 그림의 프레임에 쓴다")
    args = parser.parse_args()

    rows = []
    for path in args.files:
        kb, size, reasons = 0.0, None, []
        try:
            kb = path.stat().st_size / 1024
            width, height, color = one_color(path)
            size = (width, height)
            if color:
                name = "rgb(%d,%d,%d)" % color[:3] if color[3] == 255 else "rgba(%d,%d,%d,%d)" % color
                reasons.append(f"한 가지 색 {name}")
            if kb < args.min_kb:
                reasons.append(f"{args.min_kb:g}KB 보다 작다")
        except OSError as error:
            reasons.append(f"읽지 못했다: {error.strerror}")
        except ValueError as error:
            reasons.append(str(error))
        rows.append((path, kb, size, reasons))

    if args.same_size:
        sizes = Counter(size for _, _, size, _ in rows if size)
        if len(sizes) > 1:
            usual = sizes.most_common(1)[0][0]
            for _, _, size, reasons in rows:
                if size and size != usual:
                    reasons.append(f"다른 파일({usual[0]}x{usual[1]})과 크기가 다르다")

    print("판정\t파일\tKB\t가로x세로\t사유")
    for path, kb, size, reasons in rows:
        shape = f"{size[0]}x{size[1]}" if size else "-"
        print(f"{'깨짐 의심' if reasons else '통과'}\t{path}\t{kb:.1f}\t{shape}\t{'; '.join(reasons)}")
    bad = sum(bool(reasons) for *_, reasons in rows)
    print(f"{len(rows)}개 중 깨짐 의심 {bad}개")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
