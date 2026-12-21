---
title: Slack 연결하기
summary: 내 워크스페이스에 Slack 앱을 만들어 연결하는 법과 할 수 있는 일.
group: settings
order: 1
---

Slack 은 내 워크스페이스에 만든 앱으로만 연결할 수 있어요. 설정은 이 앱이 모두 채워 두어서, 페이지를 열어 몇 번 누르고 Client ID 하나만 옮기면 돼요. 같은 워크스페이스의 동료가 이미 만들었으면 그 Client ID 를 받아 **로그인하기**부터 하세요.

## Slack 앱 만들기

1. **설정 → 연결 → 메신저**의 Slack 줄에서 **계정 추가**를 누르고, 열린 창에서 **Slack 앱 만들기**를 눌러요. 브라우저가 Slack 에 로그인되어 있지 않으면 먼저 로그인해요.
2. **Workspace** 에서 연결할 워크스페이스를 고르고 **Next** 를 눌러요. 워크스페이스는 나중에 바꿀 수 없어요.

![워크스페이스를 고르고 Next 를 누르는 화면](shots/create.png)

3. **Create and Install** 을 눌러요.

![Create and Install 을 누르는 화면](shots/install.png)

4. **Allow** 를 눌러요. 워크스페이스가 앱을 승인제로 쓰면 이 단추 대신 승인 요청이 보여요. 관리자가 승인한 뒤에 이어서 하세요.

![Allow 를 누르는 화면](shots/allow.png)

## Client ID 복사하기

1. **Go to App Settings** 를 눌러요. 그 위의 설치 안내는 개발자용이라 하지 않아도 돼요.

![Go to App Settings 를 누르는 화면](shots/ready.png)

2. **Basic Information** 에서 **Client ID** 를 복사해요. Client Secret 은 쓰지 않으니 복사하지 마세요.

![Basic Information 의 Client ID](shots/client-id.png)

이 페이지를 닫았으면 [api.slack.com/apps](https://api.slack.com/apps) 에서 tting-task-manager 를 누르면 다시 열려요.

## 로그인하기

앱으로 돌아와 Client ID 를 넣고 **브라우저에서 로그인**을 누른 뒤, 브라우저에서 **Allow** 를 눌러요. 연결되면 메신저의 Slack 줄에 워크스페이스와 내 이메일이 보여요.

Client ID 는 비밀이 아니에요. 연결 줄에서 복사해 같은 워크스페이스의 동료에게 보내면, 동료는 앱을 만들지 않고 로그인만 하면 돼요.

## 할 수 있는 일

- **대화에서 찾고 읽기**: 「#release 에서 오늘 정한 것만 정리해 줘」처럼 AI 에게 시켜요. 공개 채널 전부와 내가 들어 있는 비공개 채널 · DM 을 읽어요. 읽은 글은 저장하지 않아요.
- **보내기**: AI 가 쓴 메시지는 오늘의 **내 차례**에서 받는 곳과 글을 확인하고 **보내기**를 눌러야 내 이름으로 나가요. 계정 줄의 **메시지 보내기**를 끄면 쓰지도 못해요.
- **할 일로 받기**: 연결할 때 **Task로 보기**를 켜 두면 채널에서 나를 부른 메시지가 할 일이 될지 판정을 거쳐 들어와요. DM 은 모으지 않아요.

## 다른 에이전트에서 쓰기

이 앱이 켜져 있으면 Claude Code 같은 바깥 에이전트도 같은 Slack 도구를 쓸 수 있어요.

```
claude mcp add -s user --transport http tting-task-manager-slack http://127.0.0.1:7990/mcp/slack
```

## 안 될 때

- **redirect_uri 오류**: Slack 앱의 **OAuth & Permissions → Redirect URLs** 에 `http://127.0.0.1` 이 있는지 보세요.
- **필요한 권한이 없다고 나올 때**: 앱을 직접 만들었거나 권한을 지운 경우예요. 위 순서로 앱을 새로 만들고, 새 Client ID 로 계정을 추가하면 있던 연결이 그대로 이어져요.
- **다시 로그인하라고 나올 때**: 30일 넘게 이 앱을 켜지 않았거나 Slack 에서 앱을 지운 경우예요. 연결 줄의 **다시 연결**을 눌러요.
