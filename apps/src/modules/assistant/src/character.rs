//! 캐릭터 만들기: persona 와 넣은 이미지 · 동영상으로 다섯 모습을 정한다. 모델이 사용자의 파일을 그대로 쓰거나 SVG 로 그린다.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use chrono::Utc;
use regex::Regex;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_model::{JsonModel, ModelCall};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skills::slots;

use crate::library::{self, Character, Look, MOODS, Manifest, Source};
use crate::schema;

const SKILL: &str = "assistant/character-make";
const TIMEOUT: Duration = Duration::from_secs(600);
const SVG_BYTES: usize = 200_000;

/// 그림 밖의 것을 부르거나 코드를 돌리는 SVG 는 받지 않는다.
static UNSAFE_SVG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<\s*(script|foreignobject|iframe|embed|object|image|use\s[^>]*href\s*=\s*["'][^#])|\son[a-z]+\s*=|javascript:|@import|url\(\s*["']?[^#"')\s]|href\s*=\s*["'][^#]"#).unwrap()
});

/// 모델이 준 SVG 에서 그림 하나만 남긴다. 받을 수 없으면 None
pub(crate) fn clean_svg(raw: &str) -> Option<String> {
    let from = raw.find("<svg")?;
    let to = raw.rfind("</svg>")? + "</svg>".len();
    let svg = raw.get(from..to)?.trim();
    (svg.len() <= SVG_BYTES && !UNSAFE_SVG.is_match(svg)).then(|| svg.to_string())
}

/// 모델이 Read 로 열 그림: 이미지는 그 파일, 동영상은 뽑아 둔 한 장면.
fn picture(dir: &Path, s: &Source) -> Option<String> {
    let p = if s.is_image() {
        library::source_file(dir, s)
    } else if s.is_video() && s.poster > 0 {
        library::poster_file(dir, &s.id)
    } else {
        return None;
    };
    Some(p.to_string_lossy().into_owned())
}

fn input(ctx: &Ctx, dir: &Path, m: &Manifest) -> String {
    let a = ctx.config().assistant;
    let files: Vec<Value> = m
        .sources
        .iter()
        .map(|s| {
            json!({
                "id": s.id, "name": s.name,
                "kind": if s.is_video() { "video" } else { "image" },
                "path": picture(dir, s),
            })
        })
        .collect();
    json!({
        "name": a.name, "personality_and_tone": a.persona, "look": a.look, "files": files,
    })
    .to_string()
}

/// 모델의 답에서 쓸 수 있는 모습만 고른다. 그린 그림은 `(모습, svg)` 로 따로 돌려준다.
fn pick(answer: &Value, m: &Manifest) -> (BTreeMap<String, Look>, Vec<(&'static str, String)>) {
    let mut moods = BTreeMap::new();
    let mut drawn = Vec::new();
    for mood in MOODS {
        let one = &answer["moods"][mood];
        let source = one["source"]
            .as_str()
            .filter(|id| m.sources.iter().any(|s| s.id == *id));
        if let Some(id) = source {
            moods.insert(mood.to_string(), Look::Source { source: id.into() });
        } else if let Some(svg) = one["svg"].as_str().and_then(clean_svg) {
            moods.insert(mood.to_string(), Look::Svg);
            drawn.push((mood, svg));
        }
    }
    (moods, drawn)
}

pub(crate) async fn make(ctx: &Ctx, model: &dyn JsonModel, dir: &Path) -> AppResult<()> {
    let before = library::load(dir).await?;
    let system = ctx.skills.get().render(SKILL, "system", &slots! {})?;
    let out = model
        .run(ModelCall {
            model: &ctx.config().models.conversation,
            system: &system,
            input: &input(ctx, dir, &before),
            schema: &schema::character(),
            timeout: TIMEOUT,
            language: "",
        })
        .await?;
    // 모델이 그리는 동안 파일을 더하거나 뺐을 수 있다
    let mut m = library::load(dir).await?;
    let (moods, drawn) = pick(&out.value, &m);
    if !moods.contains_key(MOODS[0]) {
        return Err(AppError::unavailable(
            "the model returned no usable character",
        ));
    }
    for (mood, svg) in drawn {
        let path = library::mood_file(dir, mood);
        if let Some(d) = path.parent() {
            tokio::fs::create_dir_all(d)
                .await
                .map_err(AppError::internal)?;
        }
        tokio::fs::write(&path, svg)
            .await
            .map_err(AppError::internal)?;
    }
    m.character = Some(Character {
        made_at: Utc::now(),
        moods,
    });
    library::save(dir, &m).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><defs><linearGradient id="g"><stop offset="0" stop-color="#f60"/></linearGradient></defs><circle cx="48" cy="48" r="40" fill="url(#g)"><animate attributeName="r" values="40;38;40" dur="2s" repeatCount="indefinite"/></circle></svg>"##;

    #[test]
    fn a_plain_picture_is_kept_and_text_around_it_is_dropped() {
        assert_eq!(
            clean_svg(&format!("Here it is:\n{OK}\nDone.")).as_deref(),
            Some(OK)
        );
    }

    #[test]
    fn pictures_that_run_code_or_reach_outside_are_refused() {
        for bad in [
            r#"<svg><script>alert(1)</script></svg>"#,
            r#"<svg onload="x()"><rect/></svg>"#,
            r#"<svg><a href="https://example.com"><rect/></a></svg>"#,
            r#"<svg><image href="data:image/png;base64,AA"/></svg>"#,
            r#"<svg><rect fill="url(https://example.com/a.svg#x)"/></svg>"#,
            r#"<svg><foreignObject><div/></foreignObject></svg>"#,
            r#"<svg><style>@import url(x.css);</style></svg>"#,
            "<svg><rect/>",
            "no picture",
        ] {
            assert_eq!(clean_svg(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_mood_uses_my_file_only_when_that_file_exists() {
        let m = Manifest {
            sources: vec![Source {
                id: "F1".into(),
                name: "a.png".into(),
                mime: "image/png".into(),
                size: 1,
                poster: 0,
            }],
            character: None,
        };
        let answer = json!({"moods": {
            "idle": {"source": "F1", "svg": null},
            "called": {"source": "GONE", "svg": OK},
            "listen": {"source": null, "svg": "<svg><script/></svg>"},
            "think": {"source": null, "svg": null},
            "speak": {"source": null, "svg": OK},
        }});
        let (moods, drawn) = pick(&answer, &m);
        assert_eq!(
            moods.get("idle"),
            Some(&Look::Source {
                source: "F1".into()
            })
        );
        assert_eq!(moods.get("called"), Some(&Look::Svg));
        assert_eq!(moods.get("speak"), Some(&Look::Svg));
        assert!(!moods.contains_key("listen") && !moods.contains_key("think"));
        assert_eq!(
            drawn.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            ["called", "speak"]
        );
    }
}
