//! 보강 결과를 Vault 파일로 — 사람 문서 · 작업 일화 · 회의 요지 · 주제 요약.
//!
//! 쓰기는 내용이 바뀔 때만 한다 (머리말 시각은 원문 시각을 써서 멱등).
//! 번들(user · knowledge) 안 파일은 OKF 개념 파일 규격을 지키고, 쓴 뒤 목차를 다시 만든다.

use std::collections::{BTreeMap, BTreeSet};

use chrono::Utc;
use serde_json::{Value, json};
use tting_task_manager_base::hash::urn_id;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_store::items::Item;
use tting_task_manager_store::query;
use tting_task_manager_vault::kst_iso;
use tting_task_manager_vault::okf::CLOSED_STATES;
use tting_task_manager_vault::write::{slugify, upsert_json};

use crate::env::EnrichEnv;
use crate::stages::StageReport;

/// 파일 이름용 키 (영숫자 · `.` · `-` · `_`).
pub fn file_key(s: &str) -> String {
    let k: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let k = k.trim_matches(['-', '.']).to_string();
    if k.is_empty() { "item".into() } else { k }
}

fn vault_of(env: &EnrichEnv, account: Option<&str>) -> Option<String> {
    account
        .and_then(|a| env.config.accounts.get(a))
        .and_then(|a| a.vault.clone())
        .filter(|v| env.config.vaults.contains_key(v))
        .or_else(|| env.config.default_vault().map(str::to_string))
}

fn put(
    env: &EnrichEnv,
    rep: &mut StageReport,
    vault: &str,
    rel: &str,
    front: &Value,
    body: &str,
    counter: &str,
) -> AppResult<bool> {
    let changed = upsert_json(&env.paths.vault_root(), vault, rel, front, body)?;
    if changed {
        rep.bump(counter, 1);
    }
    Ok(changed)
}

fn work_key(it: &Item) -> String {
    if it.kind == "issue" {
        file_key(&it.source_id)
    } else {
        file_key(&format!("ask-{}", it.id.to_lowercase()))
    }
}

fn is_open(it: &Item) -> bool {
    !it.status
        .as_deref()
        .is_some_and(|s| CLOSED_STATES.contains(&s))
}

/// `episodic/task/{handle}/{key}.md` — 맡겨진 작업 하나.
pub async fn task_docs(
    env: &EnrichEnv,
    rep: &mut StageReport,
) -> AppResult<Vec<(String, String, Item)>> {
    let mut out = Vec::new();
    for (it, person) in query::assigned_to_roster(&env.store, 2000).await? {
        let Some(vault) = vault_of(env, it.account.as_deref()) else {
            continue;
        };
        let handle = file_key(&person);
        let key = work_key(&it);
        let rel = format!("episodic/task/{handle}/{key}.md");
        let typ = if it.kind == "issue" {
            "issue"
        } else {
            "work_item"
        };
        let title = it.title.clone().unwrap_or_else(|| key.clone());
        let summary = it.meta_str("summary").map(|s| clip_line(s, 200));
        let front = json!({
            "type": typ,
            "id": format!("task-{key}"),
            "urn_id": urn_id(typ, &it.id),
            "title": clip_line(&title, 160),
            "description": summary,
            "status": "stable",
            "state": it.status.clone().unwrap_or_else(|| "open".into()),
            "person": person,
            "qualifiers": {"repo": it.meta_str("repo")},
            "time": {"phenomenon_at": it.created_at.map(kst_iso), "result_at": it.updated_at.or(it.created_at).map(kst_iso)},
            "sources": it.url.as_ref().map(|u| vec![json!({"resource": u, "title": key})]),
            "generated": {"by": tting_task_manager_vault::generated_by(), "at": it.updated_at.or(it.created_at).or(Some(Utc::now())).map(kst_iso)},
        });
        let mut body = format!("# {}\n\n", clip_line(&title, 160));
        if let Some(s) = &summary {
            body.push_str(&format!("{s}\n\n"));
        }
        if let Some(u) = &it.url {
            body.push_str(&format!("원문: [↗]({u})\n"));
        }
        put(env, rep, &vault, &rel, &front, &body, "task_files")?;
        out.push((vault, person, it));
    }
    Ok(out)
}

/// `user/{handle}/profile.md` (없을 때 한 번) + 옆 문서 `user/{handle}/work.md` (맡은 일).
pub fn person_docs(
    env: &EnrichEnv,
    rep: &mut StageReport,
    work: &[(String, String, Item)],
) -> AppResult<BTreeSet<String>> {
    let mut touched = BTreeSet::new();
    let Some(vault) = env.config.default_vault().map(str::to_string) else {
        return Ok(touched);
    };
    let root = env.paths.vault_root();
    for p in &env.config.people {
        let handle = file_key(&p.handle);
        let name = p.name.clone().unwrap_or_else(|| p.handle.clone());
        let profile = format!("user/{handle}/profile.md");
        if !root.join(&vault).join(&profile).exists() {
            let now = tting_task_manager_vault::now_kst();
            let front = json!({
                "type": "person",
                "id": format!("person-{handle}"),
                "urn_id": urn_id("person", &p.handle),
                "title": name,
                "status": "stable",
                "generated": {"by": tting_task_manager_vault::generated_by(), "at": now},
            });
            // 다른 소스 계정은 적지 않는다
            let body = format!(
                "# {name}\n\n- handle: `{}`{}\n",
                p.handle,
                if p.me {
                    "\n- 나 (이 앱의 사용자)"
                } else {
                    ""
                }
            );
            put(env, rep, &vault, &profile, &front, &body, "person_files")?;
            tting_task_manager_vault::okf::append_log(
                &root.join(&vault).join("user/log.md"),
                &now[..10],
                &format!(
                    "- 추가 [{}](./{handle}/profile.md)",
                    name.replace(['[', ']'], "")
                ),
            )
            .map_err(AppError::internal)?;
            touched.insert(vault.clone());
        }
        // 맡은 일 (같은 vault 의 열린 작업만)
        let mine: Vec<&Item> = work
            .iter()
            .filter(|(v, h, it)| v == &vault && h == &p.handle && is_open(it))
            .map(|(_, _, it)| it)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let last = mine
            .iter()
            .filter_map(|i| i.updated_at.or(i.created_at))
            .max();
        let mut lines: Vec<String> = mine
            .iter()
            .map(|it| {
                let key = work_key(it);
                format!(
                    "- [{}](../../episodic/task/{handle}/{key}.md) · {}",
                    clip_line(it.title.as_deref().unwrap_or(&key), 100).replace(['[', ']'], ""),
                    it.status.as_deref().unwrap_or("open")
                )
            })
            .collect();
        lines.sort();
        let front = json!({
            "type": "analysis",
            "id": format!("person-work-{handle}"),
            "urn_id": urn_id("analysis", &format!("person-work:{}", p.handle)),
            "title": format!("{name} 맡은 일"),
            "description": format!("열린 일 {}건", mine.len()),
            "status": "stable",
            "relations": [{"rel": "about", "to": "./profile.md"}],
            "time": {"result_at": last.map(kst_iso)},
            "generated": {"by": tting_task_manager_vault::generated_by(), "at": last.or(Some(Utc::now())).map(kst_iso)},
        });
        let body = format!("# {name} 맡은 일\n\n{}\n", lines.join("\n"));
        if put(
            env,
            rep,
            &vault,
            &format!("user/{handle}/work.md"),
            &front,
            &body,
            "person_files",
        )? {
            touched.insert(vault.clone());
        }
    }
    Ok(touched)
}

/// `episodic/meeting/{date}_{slug}.md` — 회의록 요지.
pub async fn meeting_docs(env: &EnrichEnv, rep: &mut StageReport) -> AppResult<()> {
    let docs = query::kind_with_meta(&env.store, "doc", "digest", 1000).await?;
    for d in docs {
        let Some(vault) = vault_of(env, d.account.as_deref()) else {
            continue;
        };
        let at = d.created_at.or(d.updated_at);
        let date = at
            .map(|t| tting_task_manager_vault::kst_iso(t)[..10].to_string())
            .unwrap_or_else(|| tting_task_manager_base::time::today_kst().to_string());
        let title = d.title.clone().unwrap_or_else(|| "회의".into());
        let mut slug = slugify(&title);
        if slug.is_empty() {
            slug = file_key(&d.source_id);
        }
        let dg = &d.meta["digest"];
        let summary = dg
            .get("summary")
            .and_then(Value::as_str)
            .map(|s| clip_line(s, 200));
        let strs = |k: &str| -> Vec<String> {
            dg.get(k)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|x| {
                    x.as_str().map(str::to_string).or_else(|| {
                        x.get("text").and_then(Value::as_str).map(|t| {
                            match x.get("owner").and_then(Value::as_str) {
                                Some(o) => format!("{t} (@{o})"),
                                None => t.to_string(),
                            }
                        })
                    })
                })
                .map(|s| clip_line(&s, 300))
                .collect()
        };
        let decisions = strs("decisions");
        let actions = strs("action_items");
        let front = json!({
            "type": "episode",
            "id": format!("meeting-{date}-{slug}"),
            "urn_id": urn_id("episode", &d.id),
            "title": clip_line(&title, 160),
            "description": summary,
            "status": "stable",
            "time": {"phenomenon_at": at.map(kst_iso), "result_at": dg.get("digest_at").and_then(Value::as_str).map(str::to_string).or_else(|| d.meta.get("digest_at").and_then(Value::as_str).map(str::to_string)).or(d.updated_at.or(at).map(kst_iso))},
            "sources": d.url.as_ref().map(|u| vec![json!({"resource": u})]),
            "generated": {"by": tting_task_manager_vault::generated_by(), "at": d.updated_at.or(at).or(Some(Utc::now())).map(kst_iso)},
        });
        let mut body = format!("# {}\n\n", clip_line(&title, 160));
        if let Some(s) = &summary {
            body.push_str(&format!("{s}\n"));
        }
        if !decisions.is_empty() {
            body.push_str(&format!(
                "\n## 결정\n\n{}\n",
                decisions
                    .iter()
                    .map(|x| format!("- {x}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        if !actions.is_empty() {
            body.push_str(&format!(
                "\n## 할 일\n\n{}\n",
                actions
                    .iter()
                    .map(|x| format!("- {x}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        put(
            env,
            rep,
            &vault,
            &format!("episodic/meeting/{date}_{slug}.md"),
            &front,
            &body,
            "meeting_files",
        )?;
    }
    Ok(())
}

/// `knowledge/{topic}/summary.md` — 주제 목차(index.md) 옆 요약 문서 (근거 검증된 주장만).
pub async fn topic_docs(
    env: &EnrichEnv,
    rep: &mut StageReport,
) -> AppResult<BTreeMap<String, Vec<(String, String)>>> {
    let mut touched: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let Some(vault) = env.config.default_vault().map(str::to_string) else {
        return Ok(touched);
    };
    let topics = query::kind_with_meta(&env.store, "topic", "summary", 500).await?;
    for t in topics {
        let slug = t
            .meta_str("slug")
            .map(slugify)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| slugify(t.title.as_deref().unwrap_or("topic")));
        if slug.is_empty() || slug == "policy" {
            continue;
        }
        let title = t.title.clone().unwrap_or_else(|| slug.clone());
        let summary = t
            .meta_str("summary")
            .map(|s| clip_line(s, 200))
            .unwrap_or_default();
        let claims: Vec<Value> = t
            .meta
            .get("claims")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut urls: Vec<String> = claims
            .iter()
            .filter_map(|c| c.get("url").and_then(Value::as_str).map(str::to_string))
            .collect();
        urls.sort();
        urls.dedup();
        let at = t.meta_str("grounded_at").map(str::to_string);
        let front = json!({
            "type": "analysis",
            "id": format!("topic-summary-{slug}"),
            "urn_id": urn_id("analysis", &format!("topic:{slug}")),
            "title": format!("{title} 요약"),
            "description": if summary.is_empty() { None } else { Some(summary.clone()) },
            "status": "stable",
            "qualifiers": {"scope": slug},
            "time": {"result_at": &at},
            "sources": urls.iter().map(|u| json!({"resource": u})).collect::<Vec<_>>(),
            "generated": {"by": tting_task_manager_vault::generated_by(), "at": at.or_else(|| t.updated_at.map(kst_iso)).unwrap_or_else(tting_task_manager_vault::now_kst)},
        });
        let mut body = format!("# {title} 요약\n\n{summary}\n");
        if !claims.is_empty() {
            body.push_str("\n## 근거 있는 주장\n\n");
            for c in &claims {
                let text = c
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|s| clip_line(s, 300))
                    .unwrap_or_default();
                match c.get("url").and_then(Value::as_str) {
                    Some(u) => body.push_str(&format!("- {text} [↗]({u})\n")),
                    None => body.push_str(&format!("- {text}\n")),
                }
            }
        }
        if put(
            env,
            rep,
            &vault,
            &format!("knowledge/{slug}/summary.md"),
            &front,
            &body,
            "topic_files",
        )? {
            touched
                .entry(vault.clone())
                .or_default()
                .push((slug, title));
        }
    }
    Ok(touched)
}

/// 번들 목차 · index.json 다시 만들기 (+ 새 topic 설명).
fn reindex(env: &EnrichEnv, vault: &str, topics: &[(String, String)]) -> AppResult<()> {
    let root = env.paths.vault_root();
    let title = env.config.vaults.get(vault).and_then(|v| v.title.clone());
    tting_task_manager_vault::reindex(&root, vault, title.as_deref())?;
    if topics.is_empty() {
        return Ok(());
    }
    let p = root.join(vault).join("index.json");
    let mut v: Value = std::fs::read_to_string(&p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}));
    let mut changed = false;
    if let Some(m) = v.get_mut("topics").and_then(Value::as_object_mut) {
        for (slug, title) in topics {
            if m.get(slug)
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            {
                m.insert(slug.clone(), json!(title));
                changed = true;
            }
        }
    }
    if changed {
        tting_task_manager_vault::index_json::write_json(&p, &v).map_err(AppError::internal)?;
    }
    Ok(())
}

/// 단계 `layers`: 작업 → 사람 → 회의 → 주제 순으로 쓰고, 번들 목차를 갱신한다.
pub async fn layers(env: &EnrichEnv, rep: &mut StageReport) -> AppResult<()> {
    if env.config.default_vault().is_none() {
        rep.note = Some("기본 vault 없음 — 건너뜀".into());
        return Ok(());
    }
    let work = task_docs(env, rep).await?;
    let mut touched: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for v in person_docs(env, rep, &work)? {
        touched.entry(v).or_default();
    }
    meeting_docs(env, rep).await?;
    for (v, t) in topic_docs(env, rep).await? {
        touched.entry(v).or_default().extend(t);
    }
    for (v, t) in touched {
        reindex(env, &v, &t)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_keys() {
        assert_eq!(file_key("ADSDATA-830"), "ADSDATA-830");
        assert_eq!(file_key("owner/repo#12"), "owner-repo-12");
        assert_eq!(file_key("///"), "item");
    }
}
