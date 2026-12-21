use tting_task_manager_base::{AppError, AppResult};

use super::{Node, Pane};

pub enum Element {}

impl Element {
    pub fn app(_pid: i32) -> Self {
        unreachable!("no process is found on this OS")
    }
    pub fn text(&self, _name: &'static str) -> Option<String> {
        match *self {}
    }
    pub fn enabled(&self) -> bool {
        match *self {}
    }
    pub fn list(&self, _name: &'static str) -> Vec<Element> {
        match *self {}
    }
    pub fn one(&self, _name: &'static str) -> Option<Element> {
        match *self {}
    }
    pub fn tree(&self, _depth: usize) -> Node {
        match *self {}
    }
    pub fn press(&self, _action: &'static str) -> AppResult<()> {
        match *self {}
    }
    pub fn put(&self, _name: &'static str, _value: &str) -> AppResult<()> {
        match *self {}
    }
    pub fn turn_on(&self, _name: &'static str) -> AppResult<()> {
        match *self {}
    }
    pub fn is(&self, _other: &Element) -> bool {
        match *self {}
    }
    pub fn open_menu(&self, _pid: i32) -> Option<Element> {
        match *self {}
    }
}

pub fn press_return(_pid: i32) {}

pub fn trusted() -> bool {
    false
}

pub fn ask() -> bool {
    false
}

pub fn pid_of(_bundle: &str) -> Option<i32> {
    None
}

pub fn launch(_bundle: &str) -> AppResult<()> {
    Err(AppError::unavailable("not supported on this OS"))
}

pub fn open_pane(_pane: Pane) -> AppResult<()> {
    Err(AppError::unavailable("not supported on this OS"))
}
