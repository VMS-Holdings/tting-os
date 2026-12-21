//! 최근에 나를 언급한 Figma 댓글. 볼 파일은 [`figma_files`] 가 찾는다.

use std::time::{Duration, Instant};

use futures::future::join_all;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_figma::{self as figma, Api, Comment as Said, Place, thread_of};

use super::{Comment, Known, Reader, Work, called_since, figma_files};

const TITLE_CHARS: usize = 120;
const LANES: usize = 4;
/// 이만큼 읽고 남은 파일은 다음 회차에 읽는다.
const ROUND: Duration = Duration::from_secs(90);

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
    let started = Instant::now();
    let mut out = Vec::new();
    let mut answered = false;
    let mut unread = Vec::new();
    let mut failed: Option<AppError> = None;
    let watched = figma_files::files(r).await;
    for files in watched.chunks(LANES) {
        let busy = failed.as_ref().is_some_and(figma::is_busy);
        if busy || started.elapsed() > ROUND {
            unread.extend(files.iter().cloned());
            continue;
        }
        let asks = files.iter().map(|file| figma::comments(&api, file));
        for (file, all) in files.iter().zip(join_all(asks).await) {
            let open = match &all {
                Ok(_) => Some(true),
                Err(AppError::NotFound(_)) => Some(false),
                Err(_) => None,
            };
            answered |= open.is_some();
            figma_files::tried(&r.acc.name, file, open);
            match all {
                Ok(all) => out.extend(threads(r, file, &all, &me)),
                // 지워졌거나 볼 수 없는 파일
                Err(AppError::NotFound(_)) => {}
                // 토큰이 문제면 다른 파일도 같다
                Err(e @ AppError::Forbidden(_)) if e.key().is_some() => return Err(e),
                Err(e) => {
                    tracing::debug!(error = %e, "figma comments not read");
                    unread.push(file.clone());
                    // 한도에 걸린 것이 멈출 까닭이라 다른 오류로 덮지 않는다
                    if !failed.as_ref().is_some_and(figma::is_busy) {
                        failed = Some(e);
                    }
                }
            }
        }
    }
    if let Some(e) = failed.filter(|_| !answered) {
        return Err(e);
    }
    figma_files::set_watched(&r.acc.name, &watched);
    // 못 읽은 파일의 할 일은 그대로 둔다. 답에 없으면 원본에서 지워진 것이 된다
    let of_unread = |k: &&Known| {
        let file = k.id.split_once(':').map(|(f, _)| f);
        unread.iter().any(|u| Some(u.as_str()) == file)
    };
    let still = r.known.iter().filter(of_unread);
    out.extend(still.map(|k| Work::still(k, "todo", "open")));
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
        // 못 읽고 지나간 회차가 있어, 읽은 때가 아니라 마지막으로 본 댓글 뒤의 것을 받는다
        if let Some(k) = r.known.iter().find(|k| k.id == w.id) {
            let since = k.updated_at.unwrap_or(k.seen_at);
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
