//! 손쉬운 사용(Accessibility)으로 다른 앱의 화면을 읽고 누른다. 앞에 있는 앱을 바꾸지 않는다.
//! macOS 만 된다. 다른 OS 에서는 늘 허락이 없는 것으로 답한다.

use serde::{Deserialize, Serialize};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{
    Element, front, full_disk, installed, launch, open_behind, pid_of, press, request, trusted,
};
#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(not(target_os = "macos"))]
pub use none::{
    Element, front, full_disk, installed, launch, open_behind, pid_of, press, request, trusted,
};

/// 이 OS 에서 다른 앱의 화면을 읽을 수 있는가.
pub const SUPPORTED: bool = cfg!(target_os = "macos");

/// 시스템 설정의 허락 화면.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Accessibility,
    FullDisk,
}

/// 다른 앱에 보내는 키.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Return,
    SelectAll,
    Delete,
}

/// 화면 요소 하나를 떠낸 것. 자리는 화면 좌표다.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub enabled: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

impl Node {
    /// 자신과 아래의 모든 요소 (위에서 아래로).
    pub fn walk(&self) -> impl Iterator<Item = &Node> {
        let mut stack = vec![self];
        std::iter::from_fn(move || {
            let n = stack.pop()?;
            stack.extend(n.children.iter().rev());
            Some(n)
        })
    }

    pub fn find(&self, role: &str) -> Option<&Node> {
        self.walk().find(|n| n.role == role)
    }
}
