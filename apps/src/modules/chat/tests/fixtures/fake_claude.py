#!/usr/bin/env python3
# 가짜 `claude -p` (stream-json). 사용자 줄마다 FAKE_FIXTURE 의 줄을 흘리고,
# control_request 를 내면 control_response 를 받아 tool_result 를 만든다. FAKE_HANG=1 이면 result 전에 멈춘다.
# FAKE_WAIT_FILE 이 있으면 result 전에 그 파일이 생길 때까지 기다린다.
# FAKE_DIE=1 이면 result 전에 오류로 끝난다.
# FAKE_IN_USE=1 이면 `--session-id` 로 뜬 프로세스는 진짜 CLI 처럼 「이미 쓰는 세션」 오류로 끝난다.
# FAKE_COST_DIR 이 있으면 진짜 CLI 처럼 비용을 센다: 말 하나에 1 을 쓰고, `--resume` 하면 기록 파일의 누적에서 이어 세고,
# 누적은 끝날 때만(SIGTERM 포함) 기록 파일에 남긴다.
# FAKE_CONTEXT 가 있으면 `get_context_usage` 요청에 그 파일의 내용으로 답한다.
import json, os, signal, sys, time
lines = [l for l in open(os.environ["FAKE_FIXTURE"]).read().splitlines() if l.strip()]
hang = os.environ.get("FAKE_HANG") == "1"
wait_file = os.environ.get("FAKE_WAIT_FILE")
with open(os.environ.get("FAKE_ARGS_LOG", os.devnull), "a") as f:
    f.write(json.dumps(sys.argv[1:]) + "\n")
# 진짜 CLI 처럼 init 에는 이번에 만든(이은) 세션 id 를 싣는다
args = sys.argv[1:]
sid = next((args[i + 1] for i, a in enumerate(args[:-1]) if a in ("--session-id", "--resume")), None)
cost_dir = os.environ.get("FAKE_COST_DIR")
record = os.path.join(cost_dir, f"{sid}.jsonl") if cost_dir else None
total = turn = 0
if record and "--resume" in args and os.path.exists(record):
    total = json.loads(open(record).read().splitlines()[-1])["totalCostUSD"]
def leave(*_):
    if record:
        with open(record, "a") as f:
            f.write(json.dumps({"type": "cost-state", "totalCostUSD": total}) + "\n")
    os._exit(143)
signal.signal(signal.SIGTERM, leave)
while True:
    inp = sys.stdin.readline()
    if not inp:
        break
    asked = json.loads(inp)
    if asked.get("type") == "control_request" and asked["request"].get("subtype") == "get_context_usage" and os.environ.get("FAKE_CONTEXT"):
        usage = json.load(open(os.environ["FAKE_CONTEXT"]))
        print(json.dumps({"type": "control_response", "response": {"subtype": "success", "request_id": asked["request_id"], "response": usage}}), flush=True)
    if asked.get("type") != "user":
        continue
    total, turn = total + 1, 1
    with open(os.environ.get("FAKE_STDIN_LOG", os.devnull), "a") as f:
        f.write(inp)
    if os.environ.get("FAKE_IN_USE") == "1" and "--session-id" in args:
        sys.stderr.write(f"Error: Session ID {sid} is already in use.\n")
        sys.stderr.flush()
        time.sleep(0.3)
        sys.exit(1)
    for l in lines:
        o = json.loads(l)
        if hang and o.get("type") == "result":
            while True:
                time.sleep(1)
        if os.environ.get("FAKE_DIE") == "1" and o.get("type") == "result":
            time.sleep(0.3)
            sys.exit(3)
        if wait_file and o.get("type") == "result":
            while not os.path.exists(wait_file):
                time.sleep(0.05)
        if sid and o.get("type") == "system" and o.get("subtype") == "init":
            l = json.dumps({**o, "session_id": sid})
        if record and o.get("type") == "result":
            l = json.dumps({**o, "total_cost_usd": total, "model_usage_since_last_result": {"m": {"costUSD": turn}}})
        print(l, flush=True)
        if o.get("type") == "control_request":
            resp = json.loads(sys.stdin.readline())
            beh = resp["response"]["response"]["behavior"]
            tid = o["request"].get("tool_use_id", "t")
            print(json.dumps({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": tid,
                  "content": "ok" if beh == "allow" else "user denied", "is_error": beh != "allow"}]}, "parent_tool_use_id": None}), flush=True)
