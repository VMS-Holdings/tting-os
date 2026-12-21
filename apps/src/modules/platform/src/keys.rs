//! 다른 앱을 쓰는 중에도 지금 눌린 키를 읽는다 (바탕화면의 AI 비서). 키를 가로채지 않고 상태만 읽어서 권한이 필요 없다.
//! macOS 는 입력 모니터링 · 손쉬운 사용 권한 없이 읽히는 것을 재 보았다 (TNG-5522).

/// AI 비서를 부르는 키(Ctrl)가 눌린 모양
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldKeys {
    Up,
    Alone,
    /// 부르는 키와 함께 다른 키나 마우스 단추가 눌려 있다
    Mixed,
}

impl HoldKeys {
    fn of(hold: bool, others: bool) -> Self {
        match (hold, others) {
            (false, _) => Self::Up,
            (true, false) => Self::Alone,
            (true, true) => Self::Mixed,
        }
    }
}

/// 지금 읽을 수 없으면(Linux Wayland 처럼 X 서버가 없는 곳) `Up` 이다.
pub fn hold_keys() -> HoldKeys {
    imp::read()
}

/// Esc 가 눌려 있는가. 비서가 나와 있는 동안 다른 앱에서 누른 Esc 로도 닫는다.
pub fn escape_down() -> bool {
    imp::escape()
}

#[cfg(target_os = "macos")]
mod imp {
    use super::HoldKeys;

    const COMBINED_SESSION: i32 = 0;
    const CONTROL: u64 = 0x0004_0000;
    /// Shift · Option · ⌘
    const OTHER_MODIFIERS: u64 = 0x0002_0000 | 0x0008_0000 | 0x0010_0000;
    /// ⌘ · Shift · Option · Control · Caps Lock · Fn (왼쪽 · 오른쪽)
    const MODIFIER_KEYS: [u16; 10] = [0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F];

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceFlagsState(state: i32) -> u64;
        fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }

    pub(super) fn escape() -> bool {
        // SAFETY: 키 하나의 상태를 읽기만 한다.
        unsafe { CGEventSourceKeyState(COMBINED_SESSION, 0x35) }
    }

    pub(super) fn read() -> HoldKeys {
        // SAFETY: 이벤트 상태를 읽기만 하는 CoreGraphics 함수다.
        unsafe {
            let flags = CGEventSourceFlagsState(COMBINED_SESSION);
            let key = (0u16..0x80)
                .filter(|k| !MODIFIER_KEYS.contains(k))
                .any(|k| CGEventSourceKeyState(COMBINED_SESSION, k));
            let button = (0..3).any(|b| CGEventSourceButtonState(COMBINED_SESSION, b));
            HoldKeys::of(
                flags & CONTROL != 0,
                flags & OTHER_MODIFIERS != 0 || key || button,
            )
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::HoldKeys;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    const CONTROL: [i32; 3] = [0x11, 0xA2, 0xA3];
    /// 토글 상태만 바뀌는 키(Caps · Num · Scroll Lock)와 Ctrl 은 「다른 키」로 치지 않는다
    const IGNORED: [i32; 6] = [0x11, 0xA2, 0xA3, 0x14, 0x90, 0x91];

    fn down(vk: i32) -> bool {
        // SAFETY: 키 하나의 상태를 읽기만 한다.
        (unsafe { GetAsyncKeyState(vk) } as u16) & 0x8000 != 0
    }

    pub(super) fn escape() -> bool {
        down(0x1B)
    }

    pub(super) fn read() -> HoldKeys {
        let hold = CONTROL.iter().any(|&k| down(k));
        let others = (0x01..0xFF).filter(|k| !IGNORED.contains(k)).any(down);
        HoldKeys::of(hold, others)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    //! libX11 을 실행 중에 연다(빌드에 X11 개발 파일이 필요 없게). X 서버가 없으면 늘 `Up`.
    use super::HoldKeys;
    use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
    use std::sync::OnceLock;

    type OpenDisplay = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type QueryKeymap = unsafe extern "C" fn(*mut c_void, *mut c_char) -> c_int;
    type KeysymToKeycode = unsafe extern "C" fn(*mut c_void, c_ulong) -> u8;

    const CONTROL: [c_ulong; 2] = [0xffe3, 0xffe4];
    const ESCAPE: c_ulong = 0xff1b;
    /// Caps Lock · Num Lock 은 켜 둔 채 쓰므로 「다른 키」로 치지 않는다
    const TOGGLES: [c_ulong; 2] = [0xffe5, 0xff7f];

    struct X {
        display: *mut c_void,
        query: QueryKeymap,
        control: Vec<u8>,
        ignored: Vec<u8>,
        escape: Vec<u8>,
    }
    // SAFETY: 바탕화면 비서의 읽기 스레드 하나만 이 연결을 쓴다.
    unsafe impl Send for X {}
    unsafe impl Sync for X {}

    fn open() -> Option<X> {
        // SAFETY: 이름이 정해진 공유 라이브러리를 열고 알려진 함수 이름만 찾는다.
        unsafe {
            let lib = libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if lib.is_null() {
                return None;
            }
            let sym = |name: &CStr| {
                let p = libc::dlsym(lib, name.as_ptr());
                (!p.is_null()).then_some(p)
            };
            let open: OpenDisplay = std::mem::transmute(sym(c"XOpenDisplay")?);
            let query: QueryKeymap = std::mem::transmute(sym(c"XQueryKeymap")?);
            let code: KeysymToKeycode = std::mem::transmute(sym(c"XKeysymToKeycode")?);
            let display = open(std::ptr::null());
            if display.is_null() {
                return None;
            }
            let codes = |syms: &[c_ulong]| {
                syms.iter()
                    .map(|&s| code(display, s))
                    .filter(|&c| c != 0)
                    .collect::<Vec<_>>()
            };
            let control = codes(&CONTROL);
            let mut ignored = codes(&TOGGLES);
            ignored.extend(&control);
            Some(X {
                display,
                query,
                control,
                ignored,
                escape: codes(&[ESCAPE]),
            })
        }
    }

    fn x() -> Option<&'static X> {
        static X: OnceLock<Option<X>> = OnceLock::new();
        X.get_or_init(|| {
            let x = open();
            if x.is_none() {
                tracing::info!("no X display: the desktop assistant hold key is not read");
            }
            x
        })
        .as_ref()
    }

    fn keymap(x: &X) -> [u8; 32] {
        let mut map = [0u8; 32];
        // SAFETY: 32바이트 칸을 넘겨 열린 연결의 키 지도를 받는다.
        unsafe { (x.query)(x.display, map.as_mut_ptr().cast()) };
        map
    }

    fn on(map: &[u8; 32], code: u8) -> bool {
        map[usize::from(code / 8)] & (1 << (code % 8)) != 0
    }

    pub(super) fn escape() -> bool {
        let Some(x) = x() else { return false };
        let map = keymap(x);
        x.escape.iter().any(|&c| on(&map, c))
    }

    pub(super) fn read() -> HoldKeys {
        let Some(x) = x() else { return HoldKeys::Up };
        let map = keymap(x);
        let hold = x.control.iter().any(|&c| on(&map, c));
        let others = (8..=255u8)
            .filter(|c| !x.ignored.contains(c))
            .any(|c| on(&map, c));
        HoldKeys::of(hold, others)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    pub(super) fn read() -> super::HoldKeys {
        super::HoldKeys::Up
    }

    pub(super) fn escape() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::HoldKeys;

    #[test]
    fn only_the_hold_key_by_itself_is_alone() {
        assert_eq!(HoldKeys::of(false, false), HoldKeys::Up);
        assert_eq!(HoldKeys::of(false, true), HoldKeys::Up);
        assert_eq!(HoldKeys::of(true, false), HoldKeys::Alone);
        assert_eq!(HoldKeys::of(true, true), HoldKeys::Mixed);
    }

    #[test]
    fn reading_now_does_not_fail() {
        // CI 에는 눌린 키가 없다. 권한 없이 부를 수 있는지만 본다.
        let _ = super::hold_keys();
        let _ = super::escape_down();
    }
}
