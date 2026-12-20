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

#[cfg(target_os = "macos")]
pub fn front_app() -> Option<i32> {
    let app = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(app.processIdentifier()).filter(|pid| *pid > 0 && *pid as u32 != std::process::id())
}

#[cfg(not(target_os = "macos"))]
pub fn front_app() -> Option<i32> {
    None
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
