//! 잠깐 앞에 나오는 창(빠른 대화): 닫을 때 쓰던 앱으로 돌아가고, 창 단추는 감춘다.
//! Windows · Linux 는 창을 숨기면 OS 가 알아서 돌아간다.

/// 창 단추가 없는 창에 OS 창틀을 쓸지. macOS 는 창틀이 있어야 모서리가 둥글고, 단추는 `hide_window_buttons` 로 감춘다.
pub const FRAME_WITHOUT_BUTTONS: bool = cfg!(target_os = "macos");

/// # Safety
/// `ns_window` 는 살아 있는 `NSWindow` 여야 하고 메인 스레드에서 불러야 한다.
#[cfg(target_os = "macos")]
pub unsafe fn hide_window_buttons(ns_window: *mut std::ffi::c_void) {
    use objc2_app_kit::{NSWindow, NSWindowButton};
    let Some(w) = (unsafe { ns_window.cast::<NSWindow>().as_ref() }) else {
        return;
    };
    for b in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(b) = w.standardWindowButton(b) {
            b.setHidden(true);
        }
    }
}

/// 사람이 크기를 못 바꾸는 창(`resizable: false`)을 앱이 바꿀 수 있는가. GTK 는 그런 창의 크기 요청을 듣지 않는다.
pub const FIXED_WINDOW_RESIZES: bool = !cfg!(target_os = "linux");

/// 창의 아래를 그대로 두고 높이(포인트)만 바꾼다. 크기와 자리를 따로 바꾸면 그 사이 창이 어긋나 보인다.
///
/// # Safety
/// `ns_window` 는 살아 있는 `NSWindow` 여야 하고 메인 스레드에서 불러야 한다.
#[cfg(target_os = "macos")]
pub unsafe fn set_window_height(ns_window: *mut std::ffi::c_void, height: f64) {
    let Some(w) = (unsafe { ns_window.cast::<objc2_app_kit::NSWindow>().as_ref() }) else {
        return;
    };
    // AppKit 창의 원점은 왼쪽 아래다
    let mut frame = w.frame();
    frame.size.height = height;
    w.setFrame_display(frame, true);
}

#[cfg(target_os = "macos")]
fn front_pid() -> Option<i32> {
    let app = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(app.processIdentifier()).filter(|pid| *pid > 0)
}

/// 맨 앞에 있는 다른 앱. 이 앱이 앞이거나 알 수 없으면(macOS 가 아니면 늘) None
#[cfg(target_os = "macos")]
pub fn front_app() -> Option<i32> {
    front_pid().filter(|pid| *pid as u32 != std::process::id())
}

#[cfg(not(target_os = "macos"))]
pub fn front_app() -> Option<i32> {
    None
}

/// 이 앱이 맨 앞인가. 창이 포커스를 잃어도 앱은 앞일 수 있다(메뉴 · 대화상자 · 포커스를 받는 다른 창).
/// macOS 가 아니면 알 수 없어 늘 false 다: 창의 포커스로 판단한다.
#[cfg(target_os = "macos")]
pub fn is_front() -> bool {
    front_pid().is_some_and(|pid| pid as u32 == std::process::id())
}

#[cfg(not(target_os = "macos"))]
pub fn is_front() -> bool {
    false
}

/// 창이 화면에 조금이라도 보이는가. 숨김 · 최소화뿐 아니라 다른 Space 에 있거나 다른 창에 다 가려도 false 다.
///
/// # Safety
/// `ns_window` 는 살아 있는 `NSWindow` 여야 하고 메인 스레드에서 불러야 한다.
#[cfg(target_os = "macos")]
pub unsafe fn window_seen(ns_window: *mut std::ffi::c_void) -> bool {
    use objc2_app_kit::{NSWindow, NSWindowOcclusionState};
    unsafe { ns_window.cast::<NSWindow>().as_ref() }
        .is_some_and(|w| w.occlusionState().contains(NSWindowOcclusionState::Visible))
}

/// 메인 스레드에서 부른다. macOS 14 부터는 앞에 있는 이 앱이 차례를 넘겨야 다른 앱이 앞으로 온다(cooperative activation).
#[cfg(target_os = "macos")]
pub fn activate_app(pid: i32) {
    use objc2::runtime::NSObjectProtocol;
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication};
    let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
        return;
    };
    let me = MainThreadMarker::new().map(NSApplication::sharedApplication);
    match me {
        Some(me) if me.respondsToSelector(sel!(yieldActivationToApplication:)) => {
            me.yieldActivationToApplication(&app);
            app.activateFromApplication_options(
                &NSRunningApplication::currentApplication(),
                NSApplicationActivationOptions::empty(),
            );
        }
        _ => {
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn activate_app(_pid: i32) {}
