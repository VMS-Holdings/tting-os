//! 최근에 나를 언급한 Figma 댓글.

use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_figma::{self as figma, Api, Comment as Said, Place, thread_of};

use super::{Comment, Reader, Work, called_since};

const TITLE_CHARS: usize = 120;

struct Me {
    id: String,
    handle: String,
}

fn mentions(message: &str, me: &Me) -> bool {
    message.contains(&format!("@{}", me.handle)) || message.contains(&me.id)
}

pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let (Some(id), Some(label)) = (r.identity("id"), r.identity("label")) else {
        return Err(AppError::unavailable("Figma: unknown user, reconnect"));
    };
    let me = Me {
        id,
        handle: figma::handle(&label).into(),
    };
    let api = Api {
        http: r.http,
        tokens: r.tokens,
        account: &r.acc.name,
    };
    let mut out = Vec::new();
    for file in r.links().iter().filter_map(|l| figma::place_of(l)) {
        let all = match figma::comments(&api, &file.file).await {
            Ok(all) => all,
            // 지워졌거나 더는 볼 수 없는 파일
            Err(AppError::NotFound(_)) => continue,
            Err(e) => return Err(e),
        };
        out.extend(threads(r, &file.file, &all, &me));
    }
    Ok(out)
}

/// 댓글 묶음마다 하나. 풀렸거나 오래된 묶음은 이미 할 일로 만든 것만 낸다.
fn threads(r: &Reader<'_>, file: &str, all: &[Said], me: &Me) -> Vec<Work> {
    let mut out = Vec::new();
    for root in all.iter().filter(|c| c.parent.is_none()) {
        let thread = thread_of(all, root);
        let by_other = |c: &&&Said| c.by_id != me.id && mentions(&c.text, me);
        let Some(call) = thread.iter().find(by_other) else {
            continue;
        };
        let key = format!("{file}:{}", root.id);
        let old = root.resolved || call.at < Some(called_since());
        if old && !r.known.iter().any(|k| k.id == key) {
            continue;
        }
        let mut w = Work {
            title: clip(&call.text.replace('\n', " "), TITLE_CHARS),
            body: Some(call.text.clone()),
            url: Some(Place::url(file, root.node.as_deref(), Some(&root.id))),
            status: if root.resolved { "done" } else { "todo" }.into(),
            source_status: if root.resolved { "resolved" } else { "open" }.into(),
            judge: true,
            from: Some(call.by.clone()).filter(|b| !b.is_empty()),
            created_at: call.at,
            updated_at: thread.iter().filter_map(|c| c.at).max(),
            id: key,
            ..Default::default()
        };
        if let Some(since) = r.comments_since(&w) {
            let row = |c: &&Said| {
                Some(Comment {
                    id: c.id.clone(),
                    author: Some(c.by.clone()).filter(|b| !b.is_empty()),
                    body: c.text.clone(),
                    at: c.at?,
                })
            };
            let new = thread.iter().filter_map(row);
            w.comments = new.filter(|c| c.at > since).collect();
        }
        out.push(w);
    }
    out
}
