//! 출력 사실 추출 (1분 루프) — 판정 모델 + SPIRES 스키마 프롬프트.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_db::db_err;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, Ms, Store};
use tting_task_manager_index::Indexes;

use crate::memory::{Judge, RememberArgs, remember};
use crate::ontology::TBox;
use crate::schema::{self, MAX_FACTS};

const MAX_INPUT_CHARS: usize = 8000;

/// 모델 출력 → remember 인자 (≤ 20, 잘못된 fact_key 는 버린다).
fn to_remember(
    tbox: &TBox,
    out: &Value,
    origin: &str,
    origin_ref: &str,
    vault: Option<&str>,
    source_url: Option<&str>,
) -> Vec<RememberArgs> {
    out.get("statements")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_FACTS)
        .filter_map(|s| {
            let typ = s.get("type").and_then(Value::as_str)?;
            if !tbox.is_class(typ) {
                return None;
            }
            let title = s.get("title").and_then(Value::as_str)?.trim();
            if title.is_empty() {
                return None;
            }
            let body = s.get("body").and_then(Value::as_str).unwrap_or("");
            let fk = s
                .get("fact_key")
                .and_then(Value::as_str)
                .filter(|f| tbox.fact_key_re.is_match(f))
                .map(str::to_string);
            Some(RememberArgs {
                text: if body.is_empty() {
                    title.to_string()
                } else {
                    format!("{title}\n{body}")
                },
                kind: Some(typ.into()),
                subject: s.get("subject").and_then(Value::as_str).map(str::to_string),
                topic: s.get("topic").and_then(Value::as_str).map(str::to_string),
                quote: s.get("quote").and_then(Value::as_str).map(str::to_string),
                source_url: source_url.map(str::to_string),
                source_ref: Some(origin_ref.to_string()),
                vault: vault.map(str::to_string),
                origin: Some(origin.into()),
                value: if fk.is_some() {
                    s.get("value").and_then(Value::as_str).map(str::to_string)
                } else {
                    None
                },
                fact_key: fk,
                qualifiers: s.get("qualifiers").cloned().filter(Value::is_object),
                phenomenon_at: s
                    .get("phenomenon_at")
                    .and_then(Value::as_str)
                    .filter(|p| tting_task_manager_vault::okf::is_iso_tz(p))
                    .map(str::to_string),
                relations: None,
            })
        })
        .collect()
}

/// 보낸 출력(`state='sent' AND facts_at IS NULL`, 메일 · tting-task-manager 피드백 제외) 에서 사실을 뽑아 후보로 넣고 `facts_at` 을 찍는다.
pub async fn extract_output_facts(
    app: &Store,
    kg: Option<&Indexes>,
    cfg: &Config,
    tbox: &TBox,
    judge: &Judge,
    system: &str,
    max_outputs: i64,
    now: DateTime<Utc>,
) -> AppResult<usize> {
    type OutputRow = (String, String, String, Value, Option<String>, Option<Value>);
    let rows: Vec<OutputRow> = app
        .read(move |c| {
            let mut st = c
                .prepare_cached(
                    "SELECT id, target, kind, payload, account, result FROM outputs
                      WHERE state = 'sent' AND target NOT IN ('mail', 'tting') AND facts_at IS NULL ORDER BY sent_at NULLS FIRST, created_at LIMIT ?1",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map([max_outputs], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get::<_, Json<Value>>(3)?.0,
                        r.get(4)?,
                        r.get::<_, Option<Json<Value>>>(5)?.map(|j| j.0),
                    ))
                })
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
    let schema = schema::extract(tbox);
    let mut n = 0;
    for (id, target, kind, payload, account, result) in rows {
        let vault = account
            .as_deref()
            .and_then(|a| cfg.accounts.get(a))
            .and_then(|a| a.vault.clone());
        let url = result
            .as_ref()
            .and_then(|r| r.get("url").and_then(Value::as_str).map(str::to_string));
        let input = clip(
            &tting_task_manager_scrub::scrub(&format!(
                "[{target}/{kind}]\n{}",
                serde_json::to_string_pretty(&payload)?
            )),
            MAX_INPUT_CHARS,
        );
        let out = match judge.judge(system, &input, &schema).await {
            Ok(v) => v,
            // 모델이 없으면 다음 틱에 다시
            Err(e @ AppError::Unavailable(_)) => return Err(e),
            Err(e) => {
                tracing::warn!(output = id, error = %e, "output fact extraction failed, skipping");
                json!({"statements": []})
            }
        };
        for a in to_remember(
            tbox,
            &out,
            "output",
            &format!("output:{id}"),
            vault.as_deref(),
            url.as_deref(),
        ) {
            match remember(app, kg, cfg, tbox, &a, now).await {
                Ok(_) => n += 1,
                Err(e) => tracing::debug!(error = %e, "candidate insert skipped"),
            }
        }
        app.write(move |tx| {
            tx.execute(
                "UPDATE outputs SET facts_at = ?2 WHERE id = ?1",
                params![id, Ms::now()],
            )
            .map_err(db_err)
        })
        .await?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::repo_tbox;

    #[test]
    fn filters_model_output() {
        let tb = repo_tbox();
        let out = json!({"statements": [
            {"quote": "q", "reasoning": "r", "type": "fact", "title": "검색 모드", "fact_key": "ai-tting:search.mode", "value": "hybrid", "phenomenon_at": "2026-12-01T10:00:00+09:00"},
            {"quote": "q", "reasoning": "r", "type": "fact", "title": "잘못된 키", "fact_key": "Bad Key", "value": "x"},
            {"quote": "q", "reasoning": "r", "type": "nonsense", "title": "x"},
            {"quote": "q", "reasoning": "r", "type": "decision", "title": "  "}
        ]});
        let v = to_remember(&tb, &out, "output", "output:1", Some("work"), None);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].fact_key.as_deref(), Some("ai-tting:search.mode"));
        assert!(v[1].fact_key.is_none() && v[1].value.is_none());
        assert_eq!(
            schema::extract(&tb)["properties"]["statements"]["maxItems"],
            20
        );
    }
}
