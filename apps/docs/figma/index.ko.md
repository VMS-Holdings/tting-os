---
title: Figma 연결하기
summary: Figma 에서 토큰을 만들어 연결하는 법과 할 수 있는 일.
group: settings
order: 2
---

Figma 는 내 계정에서 만든 토큰으로 연결해요. 토큰은 최대 90일까지 쓸 수 있고, 끝나기 일주일 전에 앱이 알려 줘요.

## 토큰 만들기

1. **설정 → 연결**의 Figma 줄에서 **계정 추가**를 누르고, 열린 창에서 **Figma 열기**를 눌러요.
2. Figma 왼쪽 위의 내 이름을 누르고 **Settings** 를 골라요.

![내 이름을 누르고 Settings 를 고르는 화면](shots/settings.png)

3. **Security** 탭의 **Personal access tokens** 에서 **Generate new token** 을 눌러요.

![Security 탭에서 Generate new token 을 누르는 화면](shots/security.png)

4. 이름을 적고, 기간은 **90 days** 로, 권한은 아래 다섯 개를 골라요.
   - `current_user:read`
   - `file_comments:read`
   - `file_comments:write`
   - `file_content:read`
   - `file_metadata:read`

![이름 · 기간 · 권한을 고르는 화면](shots/generate.png)

5. **Generate token** 을 누르고, 나온 칸에서 **Copy this token** 을 눌러 복사해요. 토큰은 한 번만 보여요. 복사하지 못했으면 새로 만드세요.

![토큰을 복사하는 화면](shots/copy.png)

## 연결하기

앱으로 돌아와 토큰을 붙여 넣고 **확인하고 저장**을 눌러요. 연결되면 Figma 줄에 내 이름과 이메일이 보여요.

토큰은 비밀번호와 같아요. 다른 사람에게 보내지 마세요. 이 앱은 토큰을 이 컴퓨터에만 암호화해 둬요.

## 할 수 있는 일

- **화면 읽기**: Figma 링크를 주고 「이 화면을 코드로 만들어 줘」처럼 AI 에게 시켜요. 크기 · 간격 · 색 · 글꼴 · 글을 읽고, 그림과 아이콘을 이 컴퓨터에 내려받아요.
- **댓글 읽기**: 「이 파일에서 아직 해결 안 된 댓글만 정리해 줘」처럼 시켜요.
- **댓글 올리기**: AI 가 쓴 댓글은 오늘의 **내 차례**에서 다는 곳과 글을 확인하고 **올리기**를 눌러야 내 이름으로 올라가요. 계정 줄의 **댓글 올리기**를 끄면 쓰지도 못해요.
- **할 일로 받기**: 연결할 때 **Task로 보기**를 켜 두고 Slack · Linear · 메일에 올라온 Figma 파일에서 나를 언급한 댓글이 할 일이 될지 판정을 거쳐 들어와요. 볼 파일은 앱이 찾아요.

Figma 에는 이름으로 파일을 찾는 기능이 없어 링크를 줘야 해요. 디자인을 그리거나 고치지는 못해요.

## 다른 에이전트에서 쓰기

이 앱이 켜져 있으면 Claude Code 같은 바깥 에이전트도 같은 Figma 도구를 쓸 수 있어요.

```
claude mcp add -s user --transport http tting-task-manager-figma http://127.0.0.1:7990/mcp/figma
```

## 안 될 때

- **토큰이 곧 만료된다고 나올 때**: 위 순서로 토큰을 새로 만들고, 연결 줄의 메뉴에서 **바꾸기…** 를 눌러 넣어요. 있던 연결이 그대로 이어져요.
- **필요한 권한이 없다고 나올 때**: 권한 다섯 개를 모두 고른 토큰을 새로 만들어 넣어요.
- **요청 한도에 걸렸다고 나올 때**: Figma 는 좌석마다 파일을 읽는 횟수를 정해 둬요. View 와 Collab 좌석은 한 달에 20번까지, Dev 와 Full 좌석은 1분에 10번 이상이에요.
