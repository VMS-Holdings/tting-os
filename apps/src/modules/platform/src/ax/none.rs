use tting_task_manager_base::{AppError, AppResult};

use super::{Key, Node, Pane};

fn unsupported() -> AppError {
    AppError::unavailable("not supported on this OS")
}

/// 프로세스를 찾지 못해(`pid_of`) 만들어지지 않는다.
#[derive(Clone)]
pub struct Element;

impl Element {
    pub fn app(_pid: i32) -> Self {
        Self
    }
    pub fn text(&self, _name: &'static str) -> Option<String> {
        None
    }
    pub fn flag(&self, _name: &'static str) -> bool {
        false
    }
    pub fn list(&self, _name: &'static str) -> Vec<Element> {
        Vec::new()
    }
    pub fn one(&self, _name: &'static str) -> Option<Element> {
        None
    }
    pub fn tree(&self, _depth: usize) -> Node {
        Node::default()
    }
    pub fn press(&self, _action: &'static str) -> AppResult<()> {
        Err(unsupported())
    }
    pub fn put(&self, _name: &'static str, _value: &str) -> AppResult<()> {
        Err(unsupported())
    }
    pub fn turn_on(&self, _name: &'static str) -> AppResult<()> {
        Err(unsupported())
    }
    pub fn is(&self, _other: &Element) -> bool {
        false
    }
    pub fn open_menu(&self, _pid: i32) -> Option<Element> {
        None
    }
}

pub fn press(_pid: i32, _key: Key) {}

pub fn trusted() -> bool {
    false
}

pub fn pid_of(_bundle: &str) -> Option<i32> {
    None
}

pub fn installed(_bundle: &str) -> bool {
    false
}

pub fn launch(_bundle: &str) -> AppResult<()> {
    Err(unsupported())
}

pub fn open_behind(_url: &str) -> AppResult<()> {
    Err(unsupported())
}

pub fn front() -> Option<String> {
    None
}

/// 이 허락은 macOS 에만 있다.
pub fn full_disk() -> bool {
    true
}

pub fn request(_pane: Pane) -> AppResult<()> {
    Err(unsupported())
}
