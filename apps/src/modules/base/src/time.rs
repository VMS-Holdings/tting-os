use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Asia::Seoul;

/// 오늘 (Asia/Seoul). Vault `dt=` 파티션 · 할 일 due · 대화 date 는 모두 KST 날짜다.
pub fn today_kst() -> NaiveDate {
    Utc::now().with_timezone(&Seoul).date_naive()
}

pub fn kst_date(t: DateTime<Utc>) -> NaiveDate {
    t.with_timezone(&Seoul).date_naive()
}

/// `YYYY-MM-DD HH:mm` (KST) 표시용.
pub fn kst_display(t: DateTime<Utc>) -> String {
    t.with_timezone(&Seoul).format("%Y-%m-%d %H:%M").to_string()
}
