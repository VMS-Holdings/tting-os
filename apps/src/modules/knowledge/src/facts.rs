//! 사실 추출 (1분 루프) — 보낸 글 · 끝난 Run · 끝낸 할 일에서 판정 모델 + SPIRES 스키마 프롬프트로 후보를 뽑는다.
//!
//! 모델에게 그 글과 비슷한 확정 지식 · 지금 있는 주제 · 프로젝트를 함께 보여 줘, 같은 대상이면 같은 키를 쓰고 주제를 목록에서 고르게 한다.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::text::{clip, clip_line, quoted_in, strings_of};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::db_err;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, Ms};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_search::Bucket;
use tting_task_manager_search::fetch::QualCtx;
use tting_task_manager_search::trgm;

use crate::entities::{MENTIONS, Shown};
use crate::memory::{Judge, RememberArgs};
use crate::ontology::TBox;
use crate::schema::{self, MAX_FACTS};
use crate::{nodes, service, topics};

const MAX_INPUT_CHARS: usize = 8000;
const KNOWN_SHOWN: usize = 6;
const KNOWN_QUERY_CHARS: usize = 300;
/// 추출 프롬프트에 싣는 엔티티 사전의 크기.
const ENTITIES_SHOWN: usize = 60;
/// 이 앱의 지금 이름. 원문이 앱을 다른 이름으로 불러도 주제 · 키는 이 이름으로 모은다.
pub(crate) const APP: &str = "tting-task-manager";
/// 이미 뽑은 것과 제목이 이만큼 비슷하면 같은 것으로 본다.
const REPEAT_SIMILARITY: f64 = 0.6;

pub struct Extract<'a> {
    pub ctx: &'a Ctx,
    pub tbox: &'a TBox,
    pub judge: &'a Judge,
    pub system: &'a str,
    pub now: DateTime<Utc>,
}

/// 뽑은 것이 온 곳과, 후보마다 붙일 근거 · 관계.
#[derive(Default)]
pub(crate) struct From {
    pub origin: &'static str,
    pub origin_ref: String,
    pub vault: Option<String>,
    pub source_url: Option<String>,
    pub sources: Vec<Value>,
    pub relations: Vec<Value>,
    /// 그 일이 있었던 때. 모델이 때를 적지 않으면 이것을 쓴다.
    pub at: Option<DateTime<Utc>>,
    /// 이미 뽑아 둔 것 `(제목, fact_key)`. 겹치면 다시 만들지 않는다.
    pub already: Vec<(String, Option<String>)>,
}

/// 모델 출력 → remember 인자 (≤ 20, 잘못된 fact_key 는 버린다).
/// `said` 는 모델에게 보여 준 원문이다. 거기에 없는 인용을 단 것은 지어낸 것으로 보고 버린다.
fn to_remember(
    tbox: &TBox,
    out: &Value,
    from: &From,
    said: &str,
    shown: &Shown,
) -> Vec<RememberArgs> {
    let text = |s: &Value, k: &str| {
        s.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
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
            let title = text(s, "title")?;
            if !quoted_in(&text(s, "quote").unwrap_or_default(), said) {
                tracing::debug!(
                    source = from.origin_ref,
                    title,
                    "statement without a quote from the source dropped"
                );
                return None;
            }
            let fk = text(s, "fact_key").filter(|f| tbox.fact_key_re.is_match(f));
            let repeated = from.already.iter().any(|(t, k)| {
                (fk.is_some() && &fk == k) || trgm::similarity(t, &title) > REPEAT_SIMILARITY
            });
            if repeated {
                return None;
            }
            let same_as = text(s, "same_as");
            // 모델이 다시 쓸 지식 자신을 상위 지식으로 적기도 한다
            let mut relations: Vec<Value> = s
                .get("relations")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|r| {
                    same_as.is_none() || r.get("to").and_then(Value::as_str) != same_as.as_deref()
                })
                .cloned()
                .collect();
            relations.extend(from.relations.iter().cloned());
            // 글에 나온 엔티티는 이름만 적어 둔다: 어느 엔티티인지, 무엇에 관한 지식인지는 저장한 뒤에 가른다
            for m in crate::entity_work::mentions_of(tbox, shown, &s["entities"]) {
                relations.push(
                    json!({"rel": MENTIONS, "to": format!("{}:{}", m.typ, m.name), "what": m.what, "picked": m.picked}),
                );
            }
            Some(RememberArgs {
                text: match text(s, "body") {
                    Some(body) => format!("{title}\n{body}"),
                    None => title,
                },
                kind: Some(typ.into()),
                subject: text(s, "subject"),
                topic: text(s, "topic"),
                quote: text(s, "quote"),
                source_url: from.source_url.clone(),
                source_ref: Some(from.origin_ref.clone()),
                vault: from.vault.clone(),
                origin: Some(from.origin.into()),
                value: fk.as_ref().and_then(|_| text(s, "value")),
                fact_key: fk,
                qualifiers: s.get("qualifiers").cloned().filter(Value::is_object),
                phenomenon_at: text(s, "phenomenon_at")
                    .filter(|p| tting_task_manager_vault::okf::is_iso_tz(p))
                    .or_else(|| from.at.map(|t| t.to_rfc3339())),
                relations: Some(Value::Array(relations)),
                same_as,
                sources: Some(from.sources.clone()),
                near: None,
            })
        })
        .collect()
}

impl Extract<'_> {
    async fn known(&self, query: &str) -> Vec<Value> {
        let req = service::SearchReq {
            q: clip_line(query, KNOWN_QUERY_CHARS),
            limit: KNOWN_SHOWN * 2,
            semantic: true,
            audience: "personal".into(),
            include_app: false,
            ctx: QualCtx::default(),
            surface: "extract",
            rerank: Some(false),
            quiet: true,
        };
        let Ok(found) = service::hybrid_search(self.ctx, &req).await else {
            return Vec::new();
        };
        let keys: Vec<String> = found
            .items
            .iter()
            .filter(|s| s.candidate.bucket == Bucket::Knowledge)
            .map(|s| s.candidate.id.clone())
            .collect();
        let Ok(idx) = service::index(self.ctx) else {
            return Vec::new();
        };
        let rows = nodes::get_many(&idx.graph, &keys).unwrap_or_default();
        keys.iter()
            .filter_map(|k| rows.iter().find(|n| &n.key == k))
            .filter(|n| {
                !n.is_deprecated() && n.typ.as_deref().is_some_and(|t| self.tbox.is_claim(t))
            })
            .take(KNOWN_SHOWN)
            .map(|n| {
                json!({
                    "urn_id": n.urn_id, "type": n.typ, "title": n.title, "now": n.description,
                    "fact_key": n.fact_key, "value": n.frontmatter.get("value"), "qualifiers": n.qualifiers,
                    "topic": crate::queries::topic_of(n.path.as_deref()),
                })
            })
            .collect()
    }

    /// 제목 · 본문이 원문 언어로 나온 항목을 앱 언어로 한 번 옮겨 쓰게 한다. 그래도 아니면 그대로 둔다.
    async fn in_app_language(&self, mut out: Value) -> Value {
        use tting_task_manager_model::retell;
        let language = &self.judge.language;
        let mut slots: Vec<(usize, &str)> = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        for (i, s) in out["statements"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let said = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default();
            if !retell::needed(language, &[said("title"), said("body")]) {
                continue;
            }
            for k in ["title", "body"]
                .into_iter()
                .filter(|k| !said(k).is_empty())
            {
                slots.push((i, k));
                texts.push(said(k).to_string());
            }
        }
        if texts.is_empty() {
            return out;
        }
        let asked = match service::retell_system(self.ctx) {
            Ok(system) => {
                self.judge
                    .judge(&system, &retell::request(language, &texts), &retell::SCHEMA)
                    .await
            }
            Err(e) => Err(e),
        };
        match asked {
            Ok(v) => {
                for ((i, k), t) in slots.into_iter().zip(retell::replies(&v, texts.len())) {
                    if let Some(t) = t {
                        out["statements"][i][k] = json!(t);
                    }
                }
            }
            Err(e) => tracing::debug!(error = %e, "retelling extracted knowledge skipped"),
        }
        out
    }

    /// 모델에게 함께 보여 주는 것: 사람 · 프로젝트 · 지금 있는 주제 · 엔티티 사전 · 비슷한 확정 지식.
    async fn context(&self, vault: &str, query: &str, shown: &Shown) -> Value {
        let cfg = self.ctx.config();
        json!({
            "entities": shown.json(),
            "today": tting_task_manager_base::time::today_kst().to_string(),
            "me": cfg.me().map(|p| p.handle.clone()),
            "people": cfg.people.iter().map(|p| json!({"handle": p.handle, "name": p.name})).collect::<Vec<_>>(),
            "projects": topics::project_names(&cfg),
            "topics": topics::existing(&self.ctx.paths.vault_root(), vault),
            "app": APP,
            "known": self.known(query).await,
        })
    }

    pub(crate) async fn run(
        &self,
        source: Value,
        query: &str,
        from: &From,
    ) -> AppResult<Vec<String>> {
        let cfg = self.ctx.config();
        let vault = from
            .vault
            .clone()
            .or_else(|| cfg.default_vault().map(str::to_string))
            .unwrap_or_default();
        // 결과 언어는 지침에도 있지만, 입력 끝에 한 번 더 적어야 원문의 언어를 따라가지 않는다
        let said = tting_task_manager_scrub::scrub(&strings_of(&source));
        let shown = crate::entity_work::dictionary(self.ctx, self.tbox)
            .await
            .shown(&[&said], ENTITIES_SHOWN);
        let input = json!({"context": self.context(&vault, query, &shown).await, "source": source, "write_in": self.ctx.lang_label()});
        let input = clip(
            &tting_task_manager_scrub::scrub(&input.to_string()),
            MAX_INPUT_CHARS * 2,
        );
        let schema = schema::extract(self.tbox, &self.ctx.lang_label());
        let out = match self.judge.judge(self.system, &input, &schema).await {
            Ok(v) => v,
            // 모델이 없으면 다음 틱에 다시
            Err(e @ AppError::Unavailable(_)) => return Err(e),
            Err(e) => {
                tracing::warn!(source = from.origin_ref, error = %e, "fact extraction failed, skipping");
                json!({"statements": []})
            }
        };
        let out = self.in_app_language(out).await;
        let app = self.ctx.app_sqlite()?;
        let idx = service::index(self.ctx).ok();
        let mut ids = Vec::new();
        for a in to_remember(self.tbox, &out, from, &said, &shown) {
            let a = service::with_vector(self.ctx, &a).await;
            match crate::memory::remember(app, idx.as_deref(), &cfg, self.tbox, &a, self.now).await
            {
                Ok(r) => ids.push(r.id),
                Err(e) => tracing::debug!(error = %e, "candidate insert skipped"),
            }
        }
        Ok(ids)
    }
}

/// 보낸 출력(`state='sent' AND facts_at IS NULL`, 메일 · tting-task-manager 피드백 제외) 에서 사실을 뽑아 후보로 넣고 `facts_at` 을 찍는다.
pub async fn extract_output_facts(x: &Extract<'_>, max_outputs: i64) -> AppResult<usize> {
    type OutputRow = (
        String,
        String,
        String,
        Value,
        Option<String>,
        Option<Value>,
        Option<DateTime<Utc>>,
    );
    let app = x.ctx.app_sqlite()?;
    let cfg = x.ctx.config();
    let rows: Vec<OutputRow> = app
        .read(move |c| {
            let mut st = c
                .prepare_cached(
                    "SELECT id, target, kind, payload, account, result, sent_at FROM outputs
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
                        r.get::<_, Option<Ms>>(6)?.map(|m| m.0),
                    ))
                })
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
    let mut n = 0;
    for (id, target, kind, payload, account, result, sent_at) in rows {
        let from = From {
            origin: "output",
            origin_ref: format!("output:{id}"),
            vault: account
                .as_deref()
                .and_then(|a| cfg.accounts.get(a))
                .and_then(|a| a.vault.clone()),
            source_url: result
                .as_ref()
                .and_then(|r| r.get("url").and_then(Value::as_str).map(str::to_string)),
            at: sent_at,
            ..Default::default()
        };
        let text = clip(&serde_json::to_string_pretty(&payload)?, MAX_INPUT_CHARS);
        let source = json!({"kind": "sent", "to": target, "what": kind, "text": text});
        n += x.run(source, &text, &from).await?.len();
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
            {"quote": "q", "reasoning": "r", "type": "fact", "title": "검색 모드", "body": "검색은 hybrid 로 한다", "fact_key": "ai-tting:search.mode", "value": "hybrid",
             "phenomenon_at": "2026-12-01T10:00:00+09:00", "topic": "ai-tting", "same_as": "unv:fact:0123456789ab",
             "relations": [{"rel": "decided_by", "to": "alex"}, {"rel": "about", "to": "unv:fact:0123456789ab"}],
             "entities": [{"type": "system", "name": "Search API", "what": "검색 서버"}, {"type": "weather", "name": "rain"}, {"id": "e7"}]},
            {"quote": "q", "reasoning": "r", "type": "fact", "title": "잘못된 키", "fact_key": "Bad Key", "value": "x"},
            {"quote": "q", "reasoning": "r", "type": "nonsense", "title": "x"},
            {"quote": "q", "reasoning": "r", "type": "decision", "title": "  "},
            {"quote": "q", "reasoning": "r", "type": "decision", "title": "이미 뽑은 결정"},
            {"quote": "q", "reasoning": "r", "type": "fact", "title": "다른 말", "fact_key": "ads:batch.close", "value": "D+2"},
            {"quote": "원문에 없는 말", "reasoning": "r", "type": "rule", "title": "지어낸 규칙"},
            {"quote": "", "reasoning": "r", "type": "rule", "title": "인용 없는 규칙"}
        ]});
        let from = From {
            origin: "run",
            origin_ref: "run:R1".into(),
            vault: Some("work".into()),
            relations: vec![json!({"rel": "produced_by", "to": "run:R1"})],
            at: "2026-12-20T01:00:00Z".parse().ok(),
            already: vec![
                ("이미 뽑은 결정".into(), None),
                ("청구 마감".into(), Some("ads:batch.close".into())),
            ],
            ..Default::default()
        };
        let v = to_remember(&tb, &out, &from, "q 라고 적힌 원문", &Shown::default());
        assert_eq!(
            v.len(),
            2,
            "겹치는 것 둘, 원문에 없는 인용을 단 것과 인용이 없는 것은 뺀다"
        );
        assert_eq!(v[0].text, "검색 모드\n검색은 hybrid 로 한다");
        assert_eq!(v[0].fact_key.as_deref(), Some("ai-tting:search.mode"));
        assert_eq!(v[0].same_as.as_deref(), Some("unv:fact:0123456789ab"));
        assert_eq!(
            v[0].relations,
            Some(
                json!([{"rel": "decided_by", "to": "alex"}, {"rel": "produced_by", "to": "run:R1"},
                       {"rel": "mentions", "to": "system:Search API", "what": "검색 서버", "picked": null}])
            )
        );
        assert_eq!(
            v[0].phenomenon_at.as_deref(),
            Some("2026-12-01T10:00:00+09:00")
        );
        assert!(v[1].fact_key.is_none() && v[1].value.is_none());
        assert_eq!(
            v[1].phenomenon_at.as_deref(),
            Some("2026-12-20T01:00:00+00:00"),
            "때를 모르면 그 일의 때"
        );
        let s = schema::extract(&tb, "Korean");
        assert_eq!(s["properties"]["statements"]["maxItems"], 20);
        let item = &s["properties"]["statements"]["items"]["properties"];
        assert!(
            item["body"]["description"]
                .as_str()
                .unwrap()
                .contains("in Korean")
        );
        assert!(item["quote"].get("description").is_none());
        assert!(
            item["relations"]["items"]["properties"]["rel"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("decided_by"))
        );
    }
}
