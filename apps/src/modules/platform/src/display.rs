//! 창을 그리는 디스플레이 서버. Linux Wayland(GNOME) 는 앱이 창을 맨 위에 두거나 자리를 정하지 못하게 해서
//! Wayland 세션에서도 XWayland(X11)로 띄운다.

use std::ffi::OsString;

const GDK_BACKEND: &str = "GDK_BACKEND";

/// Wayland 세션이면 GTK 가 X11(XWayland)로 창을 열게 `GDK_BACKEND=x11` 을 넣는다. Linux 만, 다른 OS 는 아무 일도 하지 않는다.
/// 사용자가 `GDK_BACKEND` 를 정해 두었거나 XWayland 가 없으면(`DISPLAY` 없음) 건드리지 않는다.
/// GTK 가 시작되기 전, 스레드를 띄우기 전에 `main` 첫 줄에서 부른다.
pub fn prefer_x11_on_wayland() {
    if cfg!(target_os = "linux") && wants_x11_backend(|k| std::env::var_os(k)) {
        // SAFETY: main 첫 줄에서 다른 스레드가 없을 때만 부른다.
        unsafe { std::env::set_var(GDK_BACKEND, "x11") };
    }
}

/// `GDK_BACKEND=x11` 을 넣어야 하는가. 환경 변수를 읽는 함수를 받아 OS 와 상관없이 시험한다.
fn wants_x11_backend(env: impl Fn(&str) -> Option<OsString>) -> bool {
    let set = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    if env(GDK_BACKEND).is_some() {
        return false;
    }
    let wayland = set("WAYLAND_DISPLAY")
        || env("XDG_SESSION_TYPE").is_some_and(|v| v.eq_ignore_ascii_case("wayland"));
    wayland && set("DISPLAY")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let vars: Vec<(String, OsString)> = vars
            .iter()
            .map(|(k, v)| ((*k).to_string(), OsString::from(v)))
            .collect();
        move |k| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
    }

    #[test]
    fn wayland_session_with_xwayland_uses_x11() {
        assert!(wants_x11_backend(with(&[
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("DISPLAY", ":0"),
        ])));
        assert!(wants_x11_backend(with(&[
            ("XDG_SESSION_TYPE", "wayland"),
            ("DISPLAY", ":1"),
        ])));
    }

    #[test]
    fn user_choice_is_kept() {
        assert!(!wants_x11_backend(with(&[
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("DISPLAY", ":0"),
            ("GDK_BACKEND", "wayland"),
        ])));
        assert!(!wants_x11_backend(with(&[
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("DISPLAY", ":0"),
            ("GDK_BACKEND", ""),
        ])));
    }

    #[test]
    fn x11_session_or_no_xwayland_is_left_alone() {
        assert!(!wants_x11_backend(with(&[
            ("XDG_SESSION_TYPE", "x11"),
            ("DISPLAY", ":0"),
        ])));
        assert!(!wants_x11_backend(with(&[(
            "WAYLAND_DISPLAY",
            "wayland-0"
        )])));
        assert!(!wants_x11_backend(with(&[])));
    }
}
