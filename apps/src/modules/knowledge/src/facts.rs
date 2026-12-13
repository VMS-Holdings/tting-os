//! 출력 사실 추출 (1분 루프) · 완료 Run 수확 — 판정 모델 + SPIRES 스키마 프롬프트.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Config;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

use crate::memory::{Judge, RememberArgs, remember};
use crate::ontology::TBox;

const MAX_FACTS: usize = 20;
const MAX_INPUT_CHARS: usize = 8000;

fn extract_schema(tbox: &TBox) -> Value {
    let types: Vec<&String> = tbox.class_order.iter().collect();
    json!({
        "type": "object",
        "properties": {
            "statements": {
                "type": "array",
                "maxItems": MAX_FACTS,
                "items": {
                    "type": "object",
                    "properties": {
                        "quote": {"type": "string"},
                        "reasoning": {"type": "string"},
                        "type": {"type": "string", "enum": types},
                        "title": {"type": "string"},
                        "body": {"type": "string"},
                        "fact_key": {"type": "string"},
                        "value": {"type": "string"},
                        "topic": {"type": "string"},
                        "subject": {"type": "string"},
                        "qualifiers": {"type": "object"},
                        "phenomenon_at": {"type": "string"}
                    },
                    "required": ["quote", "reasoning", "type", "title"]
                }
            }
        },
        "required": ["statements"]
    })
}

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
                    .filter(|p| tting_os_vault::okf::is_iso_tz(p))
                    .map(str::to_string),
                relations: None,
            })
        })
        .collect()
}

/// 보낸 출력(`state='sent' AND facts_at IS NULL`) 에서 사실을 뽑아 후보로 넣고 `facts_at` 을 찍는다.
pub async fn extract_output_facts(
    app: &PgPool,
    kg: Option<&PgPool>,
    cfg: &Config,
    tbox: &TBox,
    judge: &dyn Judge,
    system: &str,
    max_outputs: i64,
    now: DateTime<Utc>,
) -> AppResult<usize> {
    let rows: Vec<(String, String, String, Value, Option<String>, Option<Value>)> = sqlx::query_as(
        "SELECT id, target, kind, payload, account, result FROM outputs WHERE state = 'sent' AND facts_at IS NULL ORDER BY sent_at NULLS FIRST, created_at LIMIT $1",
    )
    .bind(max_outputs)
    .fetch_all(app)
    .await
    .map_err(db_err)?;
    let schema = extract_schema(tbox);
    let mut n = 0;
    for (id, target, kind, payload, account, result) in rows {
        let vault = account
            .as_deref()
            .and_then(|a| cfg.accounts.get(a))
            .and_then(|a| a.vault.clone());
        let url = result
            .as_ref()
            .and_then(|r| r.get("url").and_then(Value::as_str).map(str::to_string));
        let input: String = tting_os_scrub::scrub(&format!(
            "[{target}/{kind}]\n{}",
            serde_json::to_string_pretty(&payload).unwrap_or_default()
        ))
        .chars()
        .take(MAX_INPUT_CHARS)
        .collect();
        let out = match judge.judge(system, &input, &schema).await {
            Ok(v) => v,
            // 모델이 없으면 다음 틱에 다시
            Err(e @ AppError::Unavailable(_)) => return Err(e),
            Err(e) => {
                tracing::warn!(output = id, error = %e, "출력 사실 추출 실패 — 건너뜀");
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
                Err(e) => tracing::debug!(error = %e, "후보 넣기 실패"),
            }
        }
        sqlx::query("UPDATE outputs SET facts_at = now() WHERE id = $1")
            .bind(&id)
            .execute(app)
            .await
            .map_err(db_err)?;
    }
    Ok(n)
}

/// 완료 Run 요약에서 후보 기억 수확 (`kg reaccumulate --promote-runs`).
pub async fn promote_runs(
    app: &PgPool,
    kg: Option<&PgPool>,
    cfg: &Config,
    tbox: &TBox,
    judge: &dyn Judge,
    system: &str,
    now: DateTime<Utc>,
) -> AppResult<usize> {
    let rows: Vec<(String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT r.id, r.summary, r.note, r.pr_url FROM runs r WHERE r.state = 'done' AND r.summary IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM knowledge_candidates c WHERE c.origin = 'run' AND c.origin_ref = 'run:' || r.id)
         ORDER BY r.id DESC LIMIT 20",
    )
    .fetch_all(app)
    .await
    .unwrap_or_default();
    let schema = extract_schema(tbox);
    let mut n = 0;
    for (id, summary, note, pr) in rows {
        let input: String = tting_os_scrub::scrub(&format!(
            "[run 요청]\n{}\n\n[run 결과]\n{}",
            note.unwrap_or_default(),
            summary.unwrap_or_default()
        ))
        .chars()
        .take(MAX_INPUT_CHARS)
        .collect();
        let out = judge.judge(system, &input, &schema).await?;
        for a in to_remember(tbox, &out, "run", &format!("run:{id}"), None, pr.as_deref()) {
            if remember(app, kg, cfg, tbox, &a, now).await.is_ok() {
                n += 1;
            }
        }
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
            extract_schema(&tb)["properties"]["statements"]["maxItems"],
            20
        );
    }
}
