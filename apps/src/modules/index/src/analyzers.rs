//! 언어별 분석기와 한중일 2-gram 분석기.

use std::collections::HashSet;
use std::sync::OnceLock;

use std::borrow::Cow;

use lindera::LinderaResult;
use lindera::analysis::token_filter::japanese_stop_tags::JapaneseStopTagsTokenFilter;
use lindera::analysis::token_filter::korean_decompound::{
    KoreanDecompoundMode, KoreanDecompoundTokenFilter,
};
use lindera::analysis::token_filter::korean_stop_tags::KoreanStopTagsTokenFilter;
use lindera::analysis::token_filter::{BoxTokenFilter, TokenFilter};
use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use lindera::token::Token as LToken;
use lindera_tantivy::tokenizer::LinderaTokenizer;
use tantivy::tokenizer::{
    Language, LowerCaser, RemoveLongFilter, SimpleTokenizer, Stemmer, TextAnalyzer, Token,
    TokenStream, Tokenizer, TokenizerManager,
};
use tting_task_manager_base::{AppError, AppResult};

/// 색인할 때 고르는 언어 필드. 검색은 모두에 한꺼번에 던진다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lang {
    Ko,
    Ja,
    Zh,
    En,
    Es,
    Fr,
    Pt,
}

pub(crate) const LANGS: [Lang; 7] = [
    Lang::Ko,
    Lang::Ja,
    Lang::Zh,
    Lang::En,
    Lang::Es,
    Lang::Fr,
    Lang::Pt,
];

pub(crate) const CJK2: &str = "cjk2";

/// 분석기 설정이 바뀌면 이 문자열을 바꾼다. manifest 에 들어가 색인을 다시 만들게 한다.
pub(crate) const ANALYZERS: &str = "ko=ko-dic+decompound(mixed)+stop,ja=ipadic+baseform(mixed)+stop,zh=jieba,en|es|fr|pt=simple+stem,cjk2=bigram;lower;v2";

const KO_STOP_TAGS: &[&str] = &[
    "JKS", "JKC", "JKG", "JKO", "JKB", "JKV", "JKQ", "JX", "JC", "EP", "EF", "EC", "ETN", "ETM",
    "SF", "SE", "SSO", "SSC", "SC", "SY", "XSV", "XSA", "XSN",
];
const JA_STOP_TAGS: &[&str] = &[
    "接続詞",
    "助詞",
    "助詞,格助詞",
    "助詞,格助詞,一般",
    "助詞,格助詞,引用",
    "助詞,格助詞,連語",
    "助詞,係助詞",
    "助詞,副助詞",
    "助詞,間投助詞",
    "助詞,並立助詞",
    "助詞,終助詞",
    "助詞,副助詞／並立助詞／終助詞",
    "助詞,連体化",
    "助詞,副詞化",
    "助詞,特殊",
    "助動詞",
    "記号",
    "記号,一般",
    "記号,読点",
    "記号,句点",
    "記号,空白",
    "記号,括弧開",
    "記号,括弧閉",
];
const MAX_TOKEN_LEN: usize = 40;

impl Lang {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Lang::Ko => "ko",
            Lang::Ja => "ja",
            Lang::Zh => "zh",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Pt => "pt",
        }
    }

    /// 글자로 고르고, 라틴 글자만 있으면 앱 언어 힌트(`es` · `fr` · `pt-BR` …)를 따른다.
    pub(crate) fn detect(text: &str, hint: Option<&str>) -> Lang {
        let (mut hangul, mut kana, mut han) = (false, false, false);
        for c in text.chars() {
            match script(c) {
                Script::Hangul => hangul = true,
                Script::Kana => kana = true,
                Script::Han => han = true,
                Script::Other => {}
            }
        }
        let hint = hint.map(|h| h.split(['-', '_']).next().unwrap_or(h).to_ascii_lowercase());
        let hint = hint.as_deref();
        if hangul {
            Lang::Ko
        } else if kana || (han && hint == Some("ja")) {
            Lang::Ja
        } else if han {
            Lang::Zh
        } else {
            match hint {
                Some("es") => Lang::Es,
                Some("fr") => Lang::Fr,
                Some("pt") => Lang::Pt,
                _ => Lang::En,
            }
        }
    }
}

#[derive(PartialEq)]
enum Script {
    Hangul,
    Kana,
    Han,
    Other,
}

fn script(c: char) -> Script {
    match c as u32 {
        0xAC00..=0xD7A3 | 0x1100..=0x11FF | 0x3130..=0x318F => Script::Hangul,
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => Script::Kana,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F => Script::Han,
        _ => Script::Other,
    }
}

struct Lindera {
    ko: LinderaTokenizer,
    ja: LinderaTokenizer,
    zh: LinderaTokenizer,
}

fn lindera(uri: &str, filters: Vec<BoxTokenFilter>) -> Result<LinderaTokenizer, String> {
    let dict = load_dictionary(uri).map_err(|e| format!("{uri}: {e}"))?;
    let mut t = LinderaTokenizer::from_segmenter(Segmenter::new(Mode::Normal, dict, None));
    for f in filters {
        t.append_token_filter(f);
    }
    Ok(t)
}

/// 활용형 옆에 원형(`食べた` → `食べる`)을 같은 자리에 하나 더 둔다. 겉모양도 남겨 그대로 찾는 검색도 맞는다.
#[derive(Clone)]
struct JapaneseBaseFormAlso;

impl TokenFilter for JapaneseBaseFormAlso {
    fn name(&self) -> &'static str {
        "japanese_base_form_also"
    }

    fn apply(&self, tokens: &mut Vec<LToken<'_>>) -> LinderaResult<()> {
        let source = std::mem::take(tokens);
        for mut t in source {
            let base = (!t.word_id.is_unknown())
                .then(|| t.get("base_form").map(str::to_string))
                .flatten()
                .filter(|b| b != "*" && b.as_str() != t.surface.as_ref());
            match base {
                Some(b) => {
                    let mut extra = t.clone();
                    extra.surface = Cow::Owned(b);
                    tokens.push(t);
                    tokens.push(extra);
                }
                None => tokens.push(t),
            }
        }
        Ok(())
    }
}

fn tags(list: &[&str]) -> HashSet<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// 사전 폴더: 앱 묶음 `<자원>/lindera/<이름>` → 개발 `apps/.cache/lindera-dicts/<이름>` (`scripts/lindera/fetch.sh`).
fn dictionary_dir(name: &str) -> Result<String, String> {
    let home = tting_task_manager_config::Paths::from_env().apps_home;
    [
        home.join("lindera"),
        home.join(".cache").join("lindera-dicts"),
    ]
    .into_iter()
    .map(|d| d.join(name))
    .find(|d| d.join("metadata.json").is_file())
    .map(|d| d.to_string_lossy().into_owned())
    .ok_or_else(|| {
        format!(
            "{name} not found under {} (run scripts/lindera/fetch.sh)",
            home.display()
        )
    })
}

/// 사전 셋은 크고 읽는 데 시간이 들어 프로세스에서 한 번만 연다.
fn dictionaries() -> AppResult<&'static Lindera> {
    static CELL: OnceLock<Result<Lindera, String>> = OnceLock::new();
    CELL.get_or_init(|| {
        Ok(Lindera {
            // 활용형 · 복합어를 형태소로 나눠 겉모양과 함께 둔다: `줄였다` · `줄인다` 가 원형 `줄이` 로 서로 찾힌다.
            ko: lindera(
                &dictionary_dir("lindera-ko-dic")?,
                vec![
                    KoreanDecompoundTokenFilter::new(
                        KoreanDecompoundMode::Mixed,
                        KoreanDecompoundTokenFilter::default_types(),
                    )
                    .into(),
                    KoreanStopTagsTokenFilter::new(tags(KO_STOP_TAGS)).into(),
                ],
            )?,
            ja: lindera(
                &dictionary_dir("lindera-ipadic")?,
                vec![
                    JapaneseBaseFormAlso.into(),
                    JapaneseStopTagsTokenFilter::new(tags(JA_STOP_TAGS)).into(),
                ],
            )?,
            zh: lindera(&dictionary_dir("lindera-jieba")?, Vec::new())?,
        })
    })
    .as_ref()
    .map_err(|e| AppError::internal(format!("lindera dictionary: {e}")))
}

fn stemmed(lang: Language) -> TextAnalyzer {
    TextAnalyzer::builder(SimpleTokenizer::default())
        .filter(RemoveLongFilter::limit(MAX_TOKEN_LEN))
        .filter(LowerCaser)
        .filter(Stemmer::new(lang))
        .build()
}

fn lowered<T: Tokenizer>(t: T) -> TextAnalyzer {
    TextAnalyzer::builder(t).filter(LowerCaser).build()
}

pub(crate) fn register(m: &TokenizerManager) -> AppResult<()> {
    let d = dictionaries()?;
    m.register(Lang::Ko.code(), lowered(d.ko.clone()));
    m.register(Lang::Ja.code(), lowered(d.ja.clone()));
    m.register(Lang::Zh.code(), lowered(d.zh.clone()));
    m.register(Lang::En.code(), stemmed(Language::English));
    m.register(Lang::Es.code(), stemmed(Language::Spanish));
    m.register(Lang::Fr.code(), stemmed(Language::French));
    m.register(Lang::Pt.code(), stemmed(Language::Portuguese));
    m.register(CJK2, TextAnalyzer::from(Cjk2Tokenizer::default()));
    Ok(())
}

/// 한중일 글자가 이어진 구간마다 두 글자씩 겹쳐 자른다. 한 글자 구간은 그 글자 하나.
#[derive(Clone, Default)]
pub(crate) struct Cjk2Tokenizer {
    token: Token,
}

pub(crate) struct Cjk2Stream<'a> {
    grams: std::vec::IntoIter<(usize, usize)>,
    text: &'a str,
    token: &'a mut Token,
    position: usize,
}

fn bigrams(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut run: Vec<(usize, usize)> = Vec::new();
    let flush = |run: &mut Vec<(usize, usize)>, out: &mut Vec<(usize, usize)>| {
        match run.len() {
            0 => {}
            1 => out.push(run[0]),
            _ => out.extend(run.windows(2).map(|w| (w[0].0, w[1].1))),
        }
        run.clear();
    };
    for (i, c) in text.char_indices() {
        if script(c) == Script::Other {
            flush(&mut run, &mut out);
        } else {
            run.push((i, i + c.len_utf8()));
        }
    }
    flush(&mut run, &mut out);
    out
}

impl Tokenizer for Cjk2Tokenizer {
    type TokenStream<'a> = Cjk2Stream<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> Cjk2Stream<'a> {
        self.token.reset();
        Cjk2Stream {
            grams: bigrams(text).into_iter(),
            text,
            token: &mut self.token,
            position: 0,
        }
    }
}

impl TokenStream for Cjk2Stream<'_> {
    fn advance(&mut self) -> bool {
        let Some((from, to)) = self.grams.next() else {
            return false;
        };
        self.token.text.clear();
        self.token.text.push_str(&self.text[from..to]);
        self.token.offset_from = from;
        self.token.offset_to = to;
        self.token.position = self.position;
        self.position += 1;
        true
    }

    fn token(&self) -> &Token {
        self.token
    }

    fn token_mut(&mut self) -> &mut Token {
        self.token
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grams(s: &str) -> Vec<&str> {
        bigrams(s).into_iter().map(|(a, b)| &s[a..b]).collect()
    }

    #[test]
    fn bigram_only_cjk_runs() {
        assert_eq!(grams("엔비디아 GPU"), vec!["엔비", "비디", "디아"]);
        assert_eq!(grams("東京 a 駅"), vec!["東京", "駅"]);
        assert!(grams("hello world").is_empty());
    }

    #[test]
    fn detects_language_by_script_then_hint() {
        assert_eq!(Lang::detect("검색 엔진 Tantivy", None), Lang::Ko);
        assert_eq!(Lang::detect("東京の空港", None), Lang::Ja);
        assert_eq!(Lang::detect("東京国際空港", Some("ja")), Lang::Ja);
        assert_eq!(Lang::detect("北京大学", None), Lang::Zh);
        assert_eq!(Lang::detect("búsqueda rápida", Some("es")), Lang::Es);
        assert_eq!(Lang::detect("busca", Some("pt-BR")), Lang::Pt);
        assert_eq!(Lang::detect("search", None), Lang::En);
    }

    fn terms(lang: Lang, text: &str) -> Vec<String> {
        let m = TokenizerManager::default();
        register(&m).unwrap();
        let mut a = m.get(lang.code()).unwrap();
        let mut s = a.token_stream(text);
        let mut out = Vec::new();
        while s.advance() {
            out.push(s.token().text.clone());
        }
        out
    }

    #[test]
    fn inflected_forms_share_the_base_form() {
        let past = terms(Lang::Ko, "예산을 줄였다");
        let now = terms(Lang::Ko, "예산을 줄인다");
        assert!(
            past.iter().any(|t| now.contains(t) && t != "예산"),
            "{past:?} / {now:?}"
        );
        let ja_past = terms(Lang::Ja, "ご飯を食べた");
        assert!(ja_past.contains(&"食べる".to_string()), "{ja_past:?}");
        assert!(terms(Lang::Ja, "ご飯を食べる").contains(&"食べる".to_string()));
    }
}
