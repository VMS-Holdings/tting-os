---
title: 시작하기 전에
summary: AI CLI 를 준비하는 법. 없으면 앱이 작동하지 않아요.
group: start
order: 1
---

tting-task-manager 는 이 컴퓨터에 설치된 AI CLI 로 일해요. **Claude Code 나 Antigravity 가 없으면 작동하지 않아요.** 둘 가운데 쓰는 것 하나만 준비하면 돼요.

| CLI | 로그인 |
|---|---|
| Claude Code | Claude 구독(Pro · Max · Team · Enterprise)이나 Claude Console 계정 |
| Antigravity | Google 계정 |

Codex 와 Grok 은 사용량을 보거나 계정을 바꾸는 데만 써요. 이것만 있으면 일을 시킬 수 없어요.

## 설치하기

![AI CLI 준비 화면: 설치하기와 직접 돌릴 명령](shots/setup.ko.png)

앱을 처음 켜면 **AI CLI 를 준비해 주세요** 화면이 나와요. **설치하기**를 누르면 앱이 공식 설치 명령을 돌려요. 터미널에서 직접 설치해도 돼요.

macOS:

```
curl -fsSL https://claude.ai/install.sh | bash
curl -fsSL https://antigravity.google/cli/install.sh | bash
```

Windows PowerShell:

```
irm https://claude.ai/install.ps1 | iex
irm https://antigravity.google/cli/install.ps1 | iex
```

## 로그인하기

설치가 끝나면 **브라우저에서 로그인**을 눌러요. Windows 의 Antigravity 는 **터미널에서 로그인**을 눌러요. 터미널에서 이미 로그인해 두었으면 앱이 그 로그인을 찾아 바로 준비돼요.

Claude Code 를 API 키나 클라우드 계정(Amazon Bedrock · Google Vertex AI)으로 쓰고 있어도 그대로 일해요.

## CLI 가 없을 때

**준비 없이 둘러보기**를 누르면 화면은 볼 수 있지만 대화 · Run · 할 일 판정은 멈춰 있어요. 화면 맨 위의 **준비하기**로 언제든 돌아와요.

둘 가운데 하나만 준비했으면 앱이 그 CLI 의 모델로 일해요. 일마다 쓸 모델은 설정 → **모델**에서 골라요.
