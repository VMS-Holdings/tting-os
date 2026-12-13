---
name: memory-mcp-tools
description: tting-os-memory 읽기 전용 MCP 16도구 설명 (memory 서버 :7891)
---
# Memory MCP 도구

수집한 원문(Slack · GitHub · Linear · Notion · 캘린더 · 메일 알림)과 활동·요청·주제를 읽기만 한다. 쓰기 도구는 없다.
1:1·그룹 DM 은 저장하지 않으므로 찾을 수 없다. 목록 도구는 `limit`(기본 30, 최대 100)을 받는다.

## search_items
원문을 제목·본문·요약에서 부분 일치로 찾는다. 결과마다 id · kind · source · 제목 · 요약 · 앞부분 본문 · url.

## search_items.args.q
찾을 낱말 (부분 일치)

## search_items.args.kind
원문 종류로 좁히기 (issue · commit · message · doc · event · mail · project · person · topic · task)

## search_items.args.source
출처로 좁히기 (slack · github · linear · notion · calendar · mail · agent · roster)

## search_items.args.limit
최대 개수 (기본 30, 최대 100)

## get_item
원문 하나를 연결(links)·같은 스레드 글·본문 속 링크(link_refs)와 함께 읽는다. id 대신 원문 url 도 받는다.

## get_item.args.id
원문 id 또는 url

## list_activities
사람·날짜별 활동(글쓰기 · PR 열기 · 커밋 · 문서 수정 · 회의 등)을 최신순으로 본다.

## list_activities.args.person
사람 id 또는 handle

## list_activities.args.day
날짜 YYYY-MM-DD (한국 시간 하루)

## list_activities.args.verb
활동 종류 (post · open · update · commit · edit · meeting · notice · review_requested · assigned · handoff)

## list_activities.args.target
이 사람이 받은 활동만 (리뷰 요청 · 담당 지정 등). 사람 id · handle 또는 `me`. 주면 오래된 것부터 `seq` 순으로 준다.

## list_activities.args.after
이 `seq` 다음 활동부터 (커서). 응답의 `next` 를 다음 호출에 넘긴다. 주면 오래된 것부터 준다.

## list_activities.args.limit
최대 개수 (기본 30, 최대 100)

## list_open_asks
아직 열린 요청(ask) 할 일. 스레드마다 하나다. 요청한 사람 · 받은 사람 · 원문 · 기한을 같이 준다.

## list_open_asks.args.person
이 사람이 요청했거나 받은 것만 (id 또는 handle)

## list_open_asks.args.limit
최대 개수 (기본 30, 최대 100)

## get_thread
스레드 하나의 글을 시간순으로 읽는다. 열린 요청과 감시 상태도 같이 준다.

## get_thread.args.key
스레드 키(`slack:<채널>:<ts>` · `github:<repo>#<n>` · `linear:<키>`) 또는 그 스레드의 원문 id

## get_thread.args.limit
최대 글 수 (기본 30, 최대 100)

## list_people
명부 사람과 소스별 계정 매핑(identities)을 본다.

## list_people.args.q
이름·handle 부분 일치

## list_people.args.limit
최대 개수 (기본 30, 최대 100)

## get_person
사람 한 명: 계정 매핑 · 연결된 원문(작성 · 담당 · 멘션 · 참석 · 리뷰 요청) · 최근 활동 · 열린 요청.

## get_person.args.person
사람 id 또는 handle

## get_person.args.limit
각 목록 최대 개수 (기본 30, 최대 100)

## list_topics
주제 목록과 딸린 원문 수 · 요약.

## list_topics.args.limit
최대 개수 (기본 30, 최대 100)

## get_topic
주제 하나: 요약 · 근거 검증을 통과한 주장 · 딸린 원문 (규칙 + 사람이 넣고 뺀 것 반영).

## get_topic.args.topic
주제 id 또는 slug

## get_topic.args.limit
딸린 원문 최대 개수 (기본 30, 최대 100)

## list_projects
프로젝트(Linear 프로젝트 등)와 딸린 원문 수.

## list_projects.args.limit
최대 개수 (기본 30, 최대 100)

## search_channel_messages
Slack 채널 하나의 글을 최신순으로 본다 (낱말로 좁히기 가능).

## search_channel_messages.args.channel
채널 id 또는 이름 (`#` 없어도 됨)

## search_channel_messages.args.q
본문 부분 일치

## search_channel_messages.args.limit
최대 개수 (기본 30, 최대 100)

## list_recent_changes
최근 몇 시간 안에 새로 들어오거나 바뀐 원문.

## list_recent_changes.args.hours
몇 시간 전부터 (기본 24, 최대 720)

## list_recent_changes.args.kind
원문 종류로 좁히기

## list_recent_changes.args.limit
최대 개수 (기본 30, 최대 100)

## get_day_digest
하루 요약: 그날 들어온 원문 종류별 수 · 생긴 요청 · vault 의 `episodic/day/<날짜>/` 요약 파일(digest.md · channel-*.md).

## get_day_digest.args.day
날짜 YYYY-MM-DD (없으면 오늘, 한국 시간)

## list_watched_threads
답을 기다리며 지켜보는 Slack 스레드 (내가 쓰거나 나를 부른 스레드, 마지막 답글 뒤 며칠).

## list_watched_threads.args.active_only
기한이 남은 것만 (기본 true)

## list_watched_threads.args.limit
최대 개수 (기본 30, 최대 100)

## get_collect_status
수집·보강 상태: 종류별 원문 수 · 활동 수 · 보강 대기 · 구독별 커서와 마지막 결과 · 최근 수집/보강 회차와 비용.

## list_subscriptions
수집 구독(계정 · 사람 · 채널 단위)과 커서 · 마지막 동기화 결과.

## list_subscriptions.args.source
출처로 좁히기

## list_subscriptions.args.limit
최대 개수 (기본 30, 최대 100)
