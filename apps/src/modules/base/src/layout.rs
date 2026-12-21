//! 화면이 나눈 칸의 배치(JSON). 서버는 뜻을 읽지 않고 크기만 본다.

use serde_json::Value;

use crate::{AppError, AppResult};

const MAX_BYTES: usize = 32 * 1024;

pub fn check(layout: &Value) -> AppResult<()> {
    if layout.is_object() && layout.to_string().len() <= MAX_BYTES {
        return Ok(());
    }
    Err(AppError::invalid("a layout must be a small object"))
}
