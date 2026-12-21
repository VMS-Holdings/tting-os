//! `/mcp/figma` 의 읽는 도구. 댓글 쓰기는 outputs 가 낸다.

use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Local, Utc};
use serde_json::{Value, json};
use tting_task_manager_accounts::figma::{PROVIDER, handle};
use tting_task_manager_accounts::{CtxTokens, names, store};
use tting_task_manager_base::time::since;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_mcp::{
    Http, ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, integer, limit_arg,
    list_limit, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::api::Api;
use crate::comments::{Comment, comments, thread_of};
use crate::export::{self, FORMATS};
use crate::link::{Place, node_id, place, place_of};
use crate::node::{Names, fitting, outline};

/// AI CLI 설정에 적히는 서버 이름.
pub const MCP_NAME: &str = "tting-task-manager-figma";
pub const MCP_PATH: &str = "/mcp/figma";
/// 읽기만 하는 도구
pub const READ_TOOLS: [&str; 4] = [
    "get_figma_file",
    "get_figma_nodes",
    "export_figma_images",
    "get_figma_comments",
];
/// 한 번에 읽거나 그릴 노드
const NODES_MAX: usize = 20;
/// 답에 싣는 노드. 넘으면 얕게 보인다.
const SHOWN_MAX: usize = 250;
const DEPTH_DEFAULT: i64 = 4;
const DEPTH_MAX: i64 = 10;
/// 페이지 → 섹션 → 화면
const OVERVIEW_DEPTH: &str = "3";
/// 목록에 보이는 것. 캔버스에 흩어진 글 · 도형은 뺀다.
const LISTED: [&str; 5] = ["SECTION", "FRAME", "COMPONENT", "COMPONENT_SET", "INSTANCE"];

/// Figma 를 연결했는가. 대화 세션은 연결했을 때만 이 서버를 싣는다.
pub fn connected(cfg: &Config) -> bool {
    names::connected(cfg, PROVIDER)
}

pub fn account(cfg: &Config, name: Option<&str>) -> AppResult<String> {
    names::of_source(cfg, PROVIDER, name)
}

/// 도구 호출 한 번이 쓰는 연결.
struct Opened {
    http: Arc<dyn Http>,
    tokens: CtxTokens,
    account: String,
    /// 댓글에서 나를 부르는 이름
    me: Option<String>,
    cache: PathBuf,
}

fn open(ctx: Arc<Ctx>, args: &Value) -> AppResult<Opened> {
    let cfg = ctx.config();
    let account = account(&cfg, str_arg(args, "account"))?;
    let who = cfg.connection_of(&account);
    let label = who.and_then(|(_, c)| store::identity_of(c.identity.as_ref()).1);
    Ok(Opened {
        me: label.map(|l| handle(&l).to_string()),
        account,
        http: tting_task_manager_accounts::http(),
        cache: ctx.paths.cache_dir(),
        tokens: CtxTokens(ctx),
    })
}

impl Opened {
    fn api(&self) -> Api<'_> {
        Api {
            http: self.http.as_ref(),
            tokens: &self.tokens,
            account: &self.account,
        }
    }
}

fn place_in(a: &Value) -> AppResult<Place> {
    place(require_str(a, "file")?)
}

/// `nodes` 또는 링크의 노드.
fn nodes_of(a: &Value, p: &Place) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = a["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|n| {
            place_of(n)
                .and_then(|p| p.node)
                .unwrap_or_else(|| node_id(n))
        })
        .filter(|n| !n.is_empty())
        .collect();
    if out.is_empty() {
        out.extend(p.node.clone());
    }
    out.dedup();
    if out.is_empty() || out.len() > NODES_MAX {
        return Err(AppError::invalid(format!(
            "give 1 to {NODES_MAX} node ids in nodes, or a link that has node-id"
        )));
    }
    Ok(out)
}

fn local(t: Option<DateTime<Utc>>) -> Option<String> {
    t.map(|t| t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
}

fn children(v: &Value) -> impl Iterator<Item = &Value> {
    v["children"].as_array().into_iter().flatten()
}

fn listed(v: &&Value) -> bool {
    v["visible"] != false && v["type"].as_str().is_some_and(|t| LISTED.contains(&t))
}

/// 페이지에 있는 화면과 섹션, 그 섹션 안의 것까지.
fn screens(page: &Value) -> Vec<Value> {
    let row = |v: &Value, section: Option<&Value>| {
        let size = |k: &str| {
            v["absoluteBoundingBox"][k]
                .as_f64()
                .map(|n| n.round() as i64)
        };
        let mut r = json!({"id": v["id"], "name": v["name"], "type": v["type"], "width": size("width"), "height": size("height")});
        if let Some(s) = section {
            r["section"] = s["name"].clone();
        }
        r
    };
    let mut out = Vec::new();
    for v in children(page).filter(listed) {
        out.push(row(v, None));
        if v["type"] == "SECTION" {
            out.extend(children(v).filter(listed).map(|c| row(c, Some(v))));
        }
    }
    out
}

pub(crate) async fn get_file(api: &Api<'_>, a: &Value) -> AppResult<ToolOutput> {
    let p = place_in(a)?;
    let path = format!("/files/{}", p.file);
    let v = api
        .content(&p.file, &path, &[("depth", OVERVIEW_DEPTH.into())])
        .await?;
    let pages: Vec<&Value> = children(&v["document"]).collect();
    let (asked, q) = (str_arg(a, "page"), str_arg(a, "q").map(str::to_lowercase));
    let named = |g: &Value| {
        let is = |k: &str, want: &str| g[k].as_str().is_some_and(|s| s.trim() == want.trim());
        asked.is_none_or(|w| is("name", w) || is("id", &node_id(w)))
    };
    let mut hits = Vec::new();
    let mut rows = Vec::new();
    for g in &pages {
        let all = screens(g);
        rows.push(json!({"id": g["id"], "name": g["name"], "screens": all.len()}));
        if !named(g) || (asked.is_none() && q.is_none() && pages.len() > 1) {
            continue;
        }
        let found = all.into_iter().filter(|s| {
            let name = s["name"].as_str().unwrap_or_default().to_lowercase();
            q.as_ref().is_none_or(|q| name.contains(q.as_str()))
        });
        hits.extend(found.map(|mut s| {
            s["page"] = g["name"].clone();
            s
        }));
    }
    if let Some(w) = asked
        && !pages.iter().any(|g| named(g))
    {
        return Err(AppError::not_found(format!(
            "no page named {w} in this file"
        )));
    }
    let total = hits.len();
    hits.truncate(list_limit(a) as usize);
    let modified = v["lastModified"].as_str();
    let modified = modified.and_then(|t| DateTime::parse_from_rfc3339(t).ok());
    Ok(ToolOutput::new(
        format!("{} pages, {} of {total} screens", pages.len(), hits.len()),
        json!({
            "file": p.file, "name": v["name"], "url": Place::url(&p.file, None, None),
            "modified": local(modified.map(|t| t.to_utc())), "pages": rows, "screens": hits, "total": total,
        }),
    ))
}

pub(crate) async fn get_nodes(api: &Api<'_>, a: &Value) -> AppResult<ToolOutput> {
    let p = place_in(a)?;
    let ids = nodes_of(a, &p)?;
    let depth = a["depth"].as_i64().unwrap_or(DEPTH_DEFAULT);
    let depth = depth.clamp(1, DEPTH_MAX) as usize;
    let path = format!("/files/{}/nodes", p.file);
    // 한 단계 더 받아, 끊은 자리에 몇 개가 더 있는지 적는다
    let ask = [("ids", ids.join(",")), ("depth", (depth + 1).to_string())];
    let v = api.content(&p.file, &path, &ask).await?;
    let max = SHOWN_MAX / ids.len();
    let items: Vec<Value> = ids
        .iter()
        .map(|id| {
            let n = &v["nodes"][id];
            if !n["document"].is_object() {
                return json!({"id": id, "error": "no such node in this file"});
            }
            let names = Names {
                components: &n["components"],
                sets: &n["componentSets"],
                styles: &n["styles"],
            };
            let fit = fitting(&n["document"], depth, max);
            let mut out = outline(&n["document"], None, fit, &names);
            out["url"] = json!(Place::url(&p.file, Some(id), None));
            out
        })
        .collect();
    Ok(ToolOutput::new(
        format!(
            "{} nodes of {}",
            items.len(),
            v["name"].as_str().unwrap_or(&p.file)
        ),
        json!({"file": p.file, "name": v["name"], "nodes": items}),
    ))
}

async fn export_images(o: &Opened, a: &Value) -> AppResult<ToolOutput> {
    let p = place_in(a)?;
    let nodes = nodes_of(a, &p)?;
    let ask = export::Ask {
        file: &p.file,
        nodes: &nodes,
        format: str_arg(a, "format").unwrap_or(FORMATS[0]),
        scale: a["scale"].as_i64().unwrap_or(2).clamp(1, 4),
    };
    let items = export::export(&o.api(), &o.cache, ask).await?;
    let done = items.iter().filter(|i| i["path"].is_string()).count();
    Ok(ToolOutput::new(
        format!("{done} of {} images saved on this computer", items.len()),
        json!({"items": items}),
    ))
}

pub(crate) async fn get_comments(
    api: &Api<'_>,
    me: Option<&str>,
    a: &Value,
) -> AppResult<ToolOutput> {
    let p = place_in(a)?;
    let all = comments(api, &p.file).await?;
    let (from, q) = (
        since(str_arg(a, "since"))?,
        str_arg(a, "q").map(str::to_lowercase),
    );
    let call = match a["to_me"] == true {
        true => Some(format!(
            "@{}",
            me.ok_or_else(|| AppError::invalid("to_me: reconnect Figma first"))?
        )),
        false => None,
    };
    let of = |c: &Comment| c.parent.clone().unwrap_or_else(|| c.id.clone());
    let one = p.comment.as_ref().map(|id| {
        let hit = all.iter().find(|c| c.id == *id);
        hit.map_or_else(|| id.clone(), of)
    });
    let mut threads: Vec<Vec<&Comment>> = all
        .iter()
        .filter(|c| c.parent.is_none())
        .map(|c| thread_of(&all, c))
        .filter(|t| {
            if let Some(id) = &one {
                return t[0].id == *id;
            }
            let any = |f: &dyn Fn(&Comment) -> bool| t.iter().any(|c| f(c));
            (a["resolved"] == true || !t[0].resolved)
                && p.node
                    .as_ref()
                    .is_none_or(|n| t[0].node.as_ref() == Some(n))
                && from.is_none_or(|f| any(&|c| c.at.is_some_and(|x| x >= f)))
                && call
                    .as_ref()
                    .is_none_or(|m| any(&|c| c.text.contains(m.as_str())))
                && q.as_ref().is_none_or(|q| {
                    any(&|c| c.text.to_lowercase().contains(q) || c.by.to_lowercase().contains(q))
                })
        })
        .collect();
    threads.sort_by_key(|t| std::cmp::Reverse(t.iter().filter_map(|c| c.at).max()));
    let total = threads.len();
    let row = |c: &Comment| json!({"id": c.id, "at": local(c.at), "from": c.by, "text": c.text});
    let items: Vec<Value> = threads
        .into_iter()
        .take(list_limit(a) as usize)
        .map(|t| {
            let mut r = row(t[0]);
            r["resolved"] = json!(t[0].resolved);
            r["node"] = json!(t[0].node);
            r["url"] = json!(Place::url(&p.file, t[0].node.as_deref(), Some(&t[0].id)));
            r["replies"] = t[1..].iter().map(|c| row(c)).collect();
            r
        })
        .collect();
    Ok(ToolOutput::new(
        format!("{} of {total} comment threads", items.len()),
        json!({"file": p.file, "items": items, "total": total}),
    ))
}

pub fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let account = || arg("account", string());
    let nodes = || arg("nodes", array_of(string()));
    reg.define_with(
        ctx,
        &skills,
        "get_figma_file",
        vec![
            req("file", string()),
            arg("page", string()),
            arg("q", string()),
            limit_arg(),
            account(),
        ],
        |c, a, _| async move { get_file(&open(c, &a)?.api(), &a).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "get_figma_nodes",
        vec![
            req("file", string()),
            nodes(),
            arg("depth", integer()),
            account(),
        ],
        |c, a, _| async move { get_nodes(&open(c, &a)?.api(), &a).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "export_figma_images",
        vec![
            req("file", string()),
            nodes(),
            arg("format", enumeration(&FORMATS)),
            arg("scale", integer()),
            account(),
        ],
        |c, a, _| async move { export_images(&open(c, &a)?, &a).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "get_figma_comments",
        vec![
            req("file", string()),
            arg("q", string()),
            arg("to_me", boolean()),
            arg("since", string()),
            arg("resolved", boolean()),
            limit_arg(),
            account(),
        ],
        |c, a, _| async move {
            let o = open(c, &a)?;
            get_comments(&o.api(), o.me.as_deref(), &a).await
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use tting_task_manager_accounts::client::Tokens;
    use tting_task_manager_mcp::fake::FakeHttp;

    use super::*;

    const KEY: &str = "AbCdEfGhIjKlMnOpQrStUv";

    #[derive(Default)]
    struct Keys {
        expired: Mutex<usize>,
    }

    #[async_trait]
    impl Tokens for Keys {
        async fn access_token(&self, _: &str, _: Option<&str>) -> AppResult<String> {
            Ok("test-token".into())
        }
        async fn renew(&self, _: &str, _: &str) -> AppResult<String> {
            panic!("개인 토큰은 갱신하지 않는다")
        }
        async fn expire(&self, _: &str, _: &str) -> AppResult<()> {
            *self.expired.lock().unwrap() += 1;
            Ok(())
        }
    }

    fn api<'a>(http: &'a FakeHttp, tokens: &'a Keys, account: &'a str) -> Api<'a> {
        Api {
            http,
            tokens,
            account,
        }
    }

    fn count(http: &FakeHttp, part: &str) -> usize {
        let calls = http.calls.lock().unwrap();
        calls.iter().filter(|c| c.contains(part)).count()
    }

    fn home() -> Value {
        let bounds = json!({"x": 0.0, "y": 0.0, "width": 375.0, "height": 812.0});
        let frame = |id: &str, name: &str| json!({"id": id, "name": name, "type": "FRAME", "absoluteBoundingBox": bounds});
        json!({"name": "Home", "version": "7", "lastModified": "2026-12-21T07:45:23Z", "document": {"children": [
            {"id": "0:1", "name": "Screens", "type": "CANVAS", "children": [
                {"id": "1:1", "name": "Sign in", "type": "SECTION", "children": [frame("1:2", "Login"), {"id": "1:3", "name": "memo", "type": "TEXT"}]},
                frame("1:4", "Feed"),
                {"id": "1:5", "name": "arrow", "type": "VECTOR"}]},
            {"id": "0:2", "name": "Old", "type": "CANVAS", "children": [frame("2:1", "Login v1")]},
        ]}})
    }

    #[tokio::test]
    async fn a_file_lists_pages_then_screens_and_is_read_again_only_after_an_edit() {
        let http = FakeHttp::default()
            .route(
                "GET",
                "/meta",
                json!({"file": {"name": "Home", "last_touched_at": "2026-12-21T07:45:23.100Z"}}),
            )
            .route("GET", &format!("/files/{KEY}?depth=3"), home());
        let keys = Keys::default();
        let api = api(&http, &keys, "file");
        let link = format!("https://www.figma.com/design/{KEY}/Home?node-id=0-1");
        let v = get_file(&api, &json!({"file": link})).await.unwrap().result;
        let sizes: Vec<_> = v["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["screens"].clone())
            .collect();
        assert_eq!(sizes, [3, 1]);
        assert_eq!(
            v["screens"],
            json!([]),
            "페이지가 여럿이면 먼저 고르게 한다"
        );
        let names = |v: &Value| -> Vec<String> {
            let all = v["screens"].as_array().unwrap();
            all.iter()
                .map(|s| s["name"].as_str().unwrap().to_string())
                .collect()
        };
        let v = get_file(&api, &json!({"file": KEY, "page": "0-1"}))
            .await
            .unwrap()
            .result;
        assert_eq!(names(&v), ["Sign in", "Login", "Feed"]);
        assert_eq!(v["screens"][1]["section"], "Sign in");
        let v = get_file(&api, &json!({"file": KEY, "q": "login"}))
            .await
            .unwrap()
            .result;
        assert_eq!(names(&v), ["Login", "Login v1"]);
        assert_eq!((count(&http, "depth=3"), count(&http, "/meta")), (1, 3));
        // 고쳐도 `version` 은 그대로일 수 있다
        let edited = json!({"file": {"last_touched_at": "2026-12-21T08:00:00.000Z"}});
        let http = FakeHttp::default().route("GET", "/meta", edited).route(
            "GET",
            &format!("/files/{KEY}?depth=3"),
            home(),
        );
        let api = self::api(&http, &keys, "file");
        get_file(&api, &json!({"file": KEY})).await.unwrap();
        assert_eq!(count(&http, "depth=3"), 1);
        let e = get_file(&api, &json!({"file": KEY, "page": "없음"}))
            .await
            .err()
            .unwrap();
        assert_eq!(e.code(), "not_found");
        let e = get_file(&api, &json!({"file": "Home"}))
            .await
            .err()
            .unwrap();
        assert_eq!(e.code(), "invalid");
    }

    #[tokio::test]
    async fn nodes_come_from_the_link_or_the_list() {
        let http = FakeHttp::default().route(
            "GET",
            "/nodes?",
            json!({"name": "Home", "version": "7", "nodes": {"1:2": {"document": {"id": "1:2", "name": "Login", "type": "FRAME"}, "components": {}, "styles": {}}, "9:9": null}}),
        );
        let keys = Keys::default();
        let api = api(&http, &keys, "nodes");
        let link = format!("https://www.figma.com/design/{KEY}/Home?node-id=1-2");
        let v = get_nodes(&api, &json!({"file": link}))
            .await
            .unwrap()
            .result;
        assert_eq!(v["nodes"][0]["name"], "Login");
        assert_eq!(
            v["nodes"][0]["url"],
            format!("https://www.figma.com/design/{KEY}?node-id=1-2")
        );
        assert_eq!(count(&http, "ids=1%3A2&depth=5"), 1);
        let v = get_nodes(
            &api,
            &json!({"file": KEY, "nodes": ["1-2", "9:9"], "depth": 1}),
        )
        .await
        .unwrap()
        .result;
        assert!(v["nodes"][1]["error"].is_string());
        let e = get_nodes(&api, &json!({"file": KEY})).await.err().unwrap();
        assert_eq!(e.code(), "invalid");
    }

    #[tokio::test]
    async fn images_are_saved_once() {
        let http = FakeHttp::default()
            .route(
                "GET",
                "/meta",
                json!({"file": {"last_touched_at": "2026-12-21T07:45:23.100Z"}}),
            )
            .route(
                "GET",
                "/images/",
                json!({"err": null, "images": {"1:2": "https://pictures.test/a.png", "9:9": null}}),
            )
            .route("GET", "pictures.test", json!("png"));
        let (keys, tmp) = (Keys::default(), tempfile::tempdir().unwrap());
        let api = api(&http, &keys, "images");
        let nodes = ["1:2".to_string(), "9:9".to_string()];
        let ask = || export::Ask {
            file: KEY,
            nodes: &nodes[..1],
            format: "png",
            scale: 2,
        };
        let all = export::Ask {
            nodes: &nodes,
            ..ask()
        };
        let out = export::export(&api, tmp.path(), all).await.unwrap();
        let path = out[0]["path"].as_str().unwrap();
        assert!(path.ends_with("1-2@2x.png"), "{path}");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "png");
        assert!(out[1]["error"].is_string());
        export::export(&api, tmp.path(), ask()).await.unwrap();
        assert_eq!(
            (count(&http, "/images/"), count(&http, "pictures.test")),
            (1, 1)
        );
    }

    #[tokio::test]
    async fn comments_are_threads_newest_first() {
        let c = |id: &str, parent: &str, by: &str, day: u32, text: &str| json!({"id": id, "parent_id": parent, "user": {"id": by, "handle": by}, "created_at": format!("2026-12-{day:02}T00:00:00Z"), "message": text, "client_meta": {"node_id": "1:2"}});
        let mut done = c("3", "", "Ada", 9, "끝난 것");
        done["resolved_at"] = json!("2026-12-10T00:00:00Z");
        let http = FakeHttp::default().route(
            "GET",
            "/comments",
            json!({"comments": [c("1", "", "Ada", 1, "여백을 줄여 주세요"), c("2", "", "Bob", 2, "색 확인"), done, c("4", "1", "Bob", 20, "@Jin 봐 주세요")]}),
        );
        let keys = Keys::default();
        let api = api(&http, &keys, "comments");
        let ask = |a: Value| {
            let (api, mut a) = (&api, a);
            if a["file"].is_null() {
                a["file"] = json!(KEY);
            }
            async move {
                let v = get_comments(api, Some("Jin"), &a).await.unwrap().result;
                let ids = v["items"].as_array().unwrap().iter();
                (
                    ids.map(|i| i["id"].as_str().unwrap().to_string())
                        .collect::<Vec<_>>(),
                    v,
                )
            }
        };
        let (ids, v) = ask(json!({})).await;
        assert_eq!(
            ids,
            ["1", "2"],
            "답글이 새로 달린 것이 앞, 해결된 것은 뺀다"
        );
        assert_eq!(v["items"][0]["replies"][0]["from"], "Bob");
        assert_eq!(
            v["items"][0]["url"],
            format!("https://www.figma.com/design/{KEY}?node-id=1-2#1")
        );
        assert_eq!(ask(json!({"to_me": true})).await.0, ["1"]);
        assert_eq!(ask(json!({"since": "2026-12-15"})).await.0, ["1"]);
        assert_eq!(
            ask(json!({"q": "bob", "resolved": true})).await.0,
            ["1", "2"]
        );
        assert_eq!(ask(json!({"resolved": true})).await.0, ["1", "3", "2"]);
        let link = format!("https://www.figma.com/design/{KEY}/Home#4");
        assert_eq!(
            ask(json!({"file": link})).await.0,
            ["1"],
            "답글 링크도 그 묶음을 연다"
        );
    }

    #[tokio::test]
    async fn refusals_say_what_to_do() {
        let ask = |answer: Value| async move {
            let http = FakeHttp::default().route("GET", "/comments", answer);
            let keys = Keys::default();
            let e = comments(&api(&http, &keys, "refused"), KEY)
                .await
                .unwrap_err();
            let expired = *keys.expired.lock().unwrap();
            (e.key().unwrap_or(e.code()).to_string(), expired)
        };
        let no = |status: u16, err: &str| json!({"__status": status, "__body": {"status": status, "err": err}});
        assert_eq!(
            ask(no(401, "Invalid token")).await,
            ("server.error.account_needs_reauth".to_string(), 1)
        );
        assert_eq!(
            ask(no(403, "Invalid scope(s)")).await,
            ("server.error.figma_scope".to_string(), 0)
        );
        assert_eq!(ask(no(404, "Not found")).await.0, "not_found");
        let busy = |kind: &str| json!({"__status": 429, "__headers": {"Retry-After": "600", "X-Figma-Rate-Limit-Type": kind}, "__body": ""});
        assert_eq!(ask(busy("high")).await.0, "server.error.figma_busy");
        assert_eq!(ask(busy("low")).await.0, "server.error.figma_busy_view");
    }
}
