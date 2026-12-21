---
type: decision
id: cmdk-scope
urn_id: unv:decision:a1b2c3d4e5f6
title: ⌘K Search 개인 vault 제외
description: ⌘K 검색에서 개인 vault 글은 제외한다
status: stable
rank: preferred
fact_key: ai-tting:cmdk.search_scope
value: team-only
qualifiers:
  scope: ai-tting
  env: all
time:
  phenomenon_at: "2026-12-09T12:40:00+09:00"
  result_at: "2026-12-09T13:33:30+09:00"
sources:
  - id: linear-816
    resource: https://linear.app/x/issue/ADSDATA-816
    title: ADSDATA-816
relations:
  - rel: supersedes
    to: unv:decision:0ld0ld0ld0ld
  - rel: applies_to
    to: ./search-env-prod.md
generated:
  by: tting-task-manager/2a7b43fa01
  at: "2026-12-09T13:33:30+09:00"
verified:
  by: human:alex
  at: "2026-12-09T14:00:00+09:00"
tags: [search, privacy]
---

개인 vault(Carrier · Stock) 글은 ⌘K 검색에서 제외한다.[^linear-816]

관련: [prod 검색 모드](./search-env-prod.md), [배포 규칙](../ops/deploy-rule.md)

[^linear-816]: ADSDATA-816
