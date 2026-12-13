//! CLDR 기수 복수 규칙 (7개 언어의 정수 · 소수). 정본은 CLDR `plurals.xml`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl PluralCategory {
    pub fn name(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::Two => "two",
            Self::Few => "few",
            Self::Many => "many",
            Self::Other => "other",
        }
    }
}

/// `n` 의 복수 범주. 숫자는 십진 표기 그대로 본다(`1.0` 은 소수 자릿수가 있는 수).
pub fn plural_category(lang: &str, n: f64) -> PluralCategory {
    use PluralCategory::*;
    let abs = n.abs();
    let is_int = abs.fract() == 0.0;
    let i = abs.trunc() as u64;
    let primary = lang.split('-').next().unwrap_or(lang);
    match primary {
        "ja" | "zh" | "ko" => Other,
        // en: one → i = 1 and v = 0
        "en" => {
            if is_int && i == 1 {
                One
            } else {
                Other
            }
        }
        // es: one → n = 1; many → e = 0 and i != 0 and i % 1000000 = 0 and v = 0
        "es" => {
            if abs == 1.0 {
                One
            } else if is_int && i != 0 && i.is_multiple_of(1_000_000) {
                Many
            } else {
                Other
            }
        }
        // fr: one → i = 0,1; many → e = 0 and i != 0 and i % 1000000 = 0 and v = 0
        "fr" => {
            if i <= 1 {
                One
            } else if is_int && i.is_multiple_of(1_000_000) {
                Many
            } else {
                Other
            }
        }
        // pt (브라질): one → i = 0..1; many → e = 0 and i != 0 and i % 1000000 = 0 and v = 0
        "pt" => {
            if i <= 1 {
                One
            } else if is_int && i.is_multiple_of(1_000_000) {
                Many
            } else {
                Other
            }
        }
        _ => {
            if is_int && i == 1 {
                One
            } else {
                Other
            }
        }
    }
}

/// 그 언어가 가질 수 있는 범주 (검사기가 복수형 빠짐을 본다).
pub fn categories(lang: &str) -> &'static [&'static str] {
    match lang.split('-').next().unwrap_or(lang) {
        "ja" | "zh" | "ko" => &["other"],
        "en" => &["one", "other"],
        _ => &["one", "many", "other"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cldr_samples() {
        assert_eq!(plural_category("en", 1.0), PluralCategory::One);
        assert_eq!(plural_category("en", 0.0), PluralCategory::Other);
        assert_eq!(plural_category("fr", 0.0), PluralCategory::One);
        assert_eq!(plural_category("fr", 1.5), PluralCategory::One);
        assert_eq!(plural_category("pt-BR", 0.0), PluralCategory::One);
        assert_eq!(plural_category("es", 0.0), PluralCategory::Other);
        assert_eq!(plural_category("es", 1_000_000.0), PluralCategory::Many);
        assert_eq!(plural_category("ko", 1.0), PluralCategory::Other);
        assert_eq!(categories("zh-Hans"), &["other"]);
    }
}
