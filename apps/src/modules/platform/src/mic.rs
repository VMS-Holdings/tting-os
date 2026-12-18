//! 마이크를 써도 되는지. macOS 는 앱마다 사용자가 허락하고, 허락이 없으면 마이크가 열려도 침묵만 온다.

/// 아직 묻지 않았으면 OS 의 허락 창을 띄우고 사용자가 고를 때까지 기다린다.
#[cfg(target_os = "macos")]
pub fn mic_allowed() -> bool {
    match access() {
        Access::Granted => true,
        Access::Denied => false,
        Access::NotAsked => ask(),
    }
}

/// Windows · Linux 는 마이크를 열 때 OS 가 알아서 막거나 연다.
#[cfg(not(target_os = "macos"))]
pub fn mic_allowed() -> bool {
    true
}

#[cfg(target_os = "macos")]
#[derive(Debug, PartialEq)]
enum Access {
    Granted,
    Denied,
    NotAsked,
}

#[cfg(target_os = "macos")]
fn access() -> Access {
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    // SAFETY: AVFoundation 이 내는 상수이고, 상태를 읽기만 한다.
    let status = unsafe {
        let Some(audio) = AVMediaTypeAudio else {
            return Access::Denied;
        };
        AVCaptureDevice::authorizationStatusForMediaType(audio)
    };
    match status {
        AVAuthorizationStatus::Authorized => Access::Granted,
        AVAuthorizationStatus::NotDetermined => Access::NotAsked,
        _ => Access::Denied,
    }
}

#[cfg(target_os = "macos")]
fn ask() -> bool {
    use objc2_av_foundation::{AVCaptureDevice, AVMediaTypeAudio};
    let (tx, rx) = std::sync::mpsc::channel();
    let answered = block2::RcBlock::new(move |granted: objc2::runtime::Bool| {
        let _ = tx.send(granted.as_bool());
    });
    // SAFETY: 블록은 답이 올 때까지 AVFoundation 이 들고 있고, 어느 스레드에서 불려도 되는 것만 쓴다.
    unsafe {
        let Some(audio) = AVMediaTypeAudio else {
            return false;
        };
        AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered);
    }
    rx.recv().unwrap_or(false)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// 허락 창은 띄우지 않는다. 상태를 읽는 호출이 이 OS 에서 되는지만 본다.
    #[test]
    fn the_os_tells_whether_the_microphone_is_allowed() {
        let a = access();
        assert!([Access::Granted, Access::Denied, Access::NotAsked].contains(&a));
    }
}
