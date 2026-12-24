//! 같은 대상인지를 엔티티로 가른다. 키는 `<도메인>:<대상>.<속성>` 인데 모델이 같은 것에 다른 도메인을 붙이기도 한다:
//! 도메인이 한 엔티티의 다른 이름이면 그 엔티티의 정본 이름으로 맞추고, 저장된 옛 키는 견줄 때만 푼다.
//! 엔티티가 같다는 것만으로는 같은 대상이 아니다. 속성(`<대상>.<속성>`)까지 같아야 한다.

use serde_json::Value;
use tting_task_manager_base::AppResult;
use tting_task_manager_index::Indexes;

use crate::entities::{self, norm};
use crate::nodes;
use crate::ontology::TBox;

struct Named {
    urn: String,
    names: Vec<String>,
    /// 키의 도메인으로 쓰는 정본 이름. 영문 · 숫자로 적을 수 있는 이름이 없으면 없다.
    domain: Option<String>,
}

/// 엔티티의 이름들 (색인에서 읽는다).
pub(crate) struct Names(Vec<Named>);

/// 견줄 진술 하나: 그 키와, 그 진술이 관한 엔티티(`about` 의 urn).
pub(crate) struct Target<'a> {
    pub key: &'a str,
    pub about: Vec<&'a str>,
}

/// 키의 도메인으로 쓸 수 있는 꼴 (소문자 영문 · 숫자 · `-`).
fn slug(name: &str) -> Option<String> {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    let named = !out.is_empty() && name.chars().all(|c| !c.is_alphabetic() || c.is_ascii());
    named.then_some(out)
}

pub(crate) fn split(key: &str) -> Option<(&str, &str)> {
    key.split_once(':')
}

/// 머리말의 `about` 관계가 가리키는 urn.
pub(crate) fn about_of(frontmatter: &Value) -> Vec<&str> {
    frontmatter["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["rel"] == "about")
        .filter_map(|r| r["to"].as_str())
        .collect()
}

impl Names {
    pub(crate) fn load(kg: &Indexes, tbox: &TBox) -> AppResult<Self> {
        let mut out = Vec::new();
        for n in nodes::of_kind(&kg.graph, "concept")? {
            let is_entity = n
                .typ
                .as_deref()
                .is_some_and(|t| t != "person" && entities::is_type(tbox, t));
            let (Some(urn), Some(title), true) = (n.urn_id.clone(), n.title.clone(), is_entity)
            else {
                continue;
            };
            if n.is_deprecated() {
                continue;
            }
            let aliases = n.frontmatter["aliases"].as_array().into_iter().flatten();
            let names: Vec<String> = std::iter::once(title)
                .chain(aliases.filter_map(|a| a.as_str().map(str::to_string)))
                .collect();
            out.push(Named {
                urn,
                domain: names.iter().find_map(|n| slug(n)),
                names: names.iter().map(|n| norm(n)).collect(),
            });
        }
        Ok(Self(out))
    }

    fn of_domain(&self, domain: &str) -> Option<&Named> {
        let want = norm(domain);
        self.0.iter().find(|e| e.names.contains(&want))
    }

    /// 도메인이 엔티티의 다른 이름이면 그 엔티티의 정본 이름으로 바꾼 키.
    pub(crate) fn canonical(&self, key: &str) -> String {
        let Some((domain, rest)) = split(key) else {
            return key.to_string();
        };
        match self.of_domain(domain).and_then(|e| e.domain.as_deref()) {
            Some(d) => format!("{d}:{rest}"),
            None => key.to_string(),
        }
    }

    /// 두 진술이 같은 대상을 말하는가: 속성이 같고, 도메인이 같은 엔티티를 가리키거나
    /// 한쪽의 도메인이 가리키는 엔티티에 다른 쪽이 관한 것일 때. 그 밖에는 같다고 보지 않는다.
    pub(crate) fn same_target(&self, a: &Target<'_>, b: &Target<'_>) -> bool {
        let (Some((da, ra)), Some((db, rb))) = (split(a.key), split(b.key)) else {
            return false;
        };
        if ra != rb {
            return false;
        }
        let about = |domain: &str, other: &Target<'_>| {
            self.of_domain(domain)
                .is_some_and(|e| other.about.contains(&e.urn.as_str()))
        };
        self.canonical(a.key) == self.canonical(b.key) || about(da, b) || about(db, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        let e = |urn: &str, names: &[&str]| Named {
            urn: urn.into(),
            domain: names.iter().find_map(|n| slug(n)),
            names: names.iter().map(|n| norm(n)).collect(),
        };
        Names(vec![
            e(
                "unv:project:aaaaaaaaaaaa",
                &["ads-billing", "광고 정산", "Ad Billing"],
            ),
            e(
                "unv:system:bbbbbbbbbbbb",
                &["리포트 내보내기", "Report exporter"],
            ),
            e("unv:glossary:cccccccccccc", &["일 마감"]),
        ])
    }

    #[test]
    fn a_domain_that_is_another_name_of_an_entity_becomes_its_canonical_name() {
        let n = names();
        assert_eq!(slug("Report exporter").as_deref(), Some("report-exporter"));
        assert_eq!(slug("리포트 내보내기"), None);
        assert_eq!(
            n.canonical("ad-billing:daily-close.day"),
            "ads-billing:daily-close.day"
        );
        assert_eq!(
            n.canonical("report-exporter:file.format"),
            "report-exporter:file.format"
        );
        assert_eq!(
            n.canonical("ops:deploy.day"),
            "ops:deploy.day",
            "엔티티가 아닌 도메인은 그대로"
        );
        assert_eq!(n.canonical("no-colon"), "no-colon");
    }

    #[test]
    fn the_same_entity_is_the_same_target_only_with_the_same_attribute() {
        let n = names();
        let t = |key: &'static str, about: &[&'static str]| Target {
            key,
            about: about.to_vec(),
        };
        let project = "unv:project:aaaaaaaaaaaa";
        assert!(n.same_target(
            &t("ad-billing:daily-close.day", &[]),
            &t("ads-billing:daily-close.day", &[])
        ));
        assert!(
            n.same_target(
                &t("billing:daily-close.day", &[project]),
                &t("ads-billing:daily-close.day", &[])
            ),
            "도메인이 달라도 그 엔티티에 관한 것이면 같은 대상이다"
        );
        assert!(
            !n.same_target(
                &t("billing:daily-close.day", &[project]),
                &t("ads-billing:daily-close.hour", &[])
            ),
            "엔티티가 같아도 속성이 다르면 다른 대상이다"
        );
        assert!(
            !n.same_target(
                &t("ios:login.method", &[project]),
                &t("android:login.method", &[project])
            ),
            "둘 다 같은 엔티티에 관한 것이라는 것만으로는 잇지 않는다"
        );
        assert!(!n.same_target(&t("ops:deploy.day", &[]), &t("infra:deploy.day", &[])));
    }
}
