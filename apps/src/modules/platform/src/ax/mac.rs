use std::ffi::c_void;
use std::process::Command;
use std::ptr::{NonNull, null};
use std::time::Duration;

use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
    AXUIElement, AXValue, AXValueType, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect,
    CGSize,
};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo,
    CGWindowListOption, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
};
use tting_task_manager_base::{AppError, AppResult};

use super::{Key, Node, Pane};

/// 답하지 않는 앱을 기다리는 시간.
const TIMEOUT_SECS: f32 = 3.0;
/// 열린 메뉴가 뜨는 창 높이 (`NSPopUpMenuWindowLevel`).
const MENU_LAYER: i32 = 101;
/// 메뉴 창 안쪽에서 첫 항목이 있는 자리.
const MENU_INSET: f64 = 14.0;

const KEY_GAP: Duration = Duration::from_millis(50);

const TREE: [&str; 10] = [
    "AXRole",
    "AXIdentifier",
    "AXTitle",
    "AXDescription",
    "AXHelp",
    "AXValue",
    "AXEnabled",
    "AXPosition",
    "AXSize",
    "AXChildren",
];

pub fn trusted() -> bool {
    // SAFETY: 이 프로세스의 허락 상태를 읽기만 한다.
    unsafe { AXIsProcessTrusted() }
}

/// 허락이 없으면 OS 의 안내 창을 띄우고, 시스템 설정 목록에 이 앱을 올린다.
fn ask() {
    // SAFETY: 상수 키와 CFBoolean 값으로 된 사전이다.
    unsafe {
        let opts =
            CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(opts.as_opaque()));
    }
}

pub fn pid_of(bundle: &str) -> Option<i32> {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle))
        .iter()
        .map(|a| a.processIdentifier())
        .find(|p| *p > 0)
}

/// 이 앱이 깔려 있는가.
pub fn installed(bundle: &str) -> bool {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))
        .is_some()
}

fn open(args: &[&str]) -> AppResult<()> {
    let out = Command::new("/usr/bin/open").args(args).output();
    match out.map_err(AppError::internal)? {
        o if o.status.success() => Ok(()),
        o => Err(AppError::unavailable(
            String::from_utf8_lossy(&o.stderr).trim().to_string(),
        )),
    }
}

/// 앱을 켜고 앞으로 가져온다.
pub fn launch(bundle: &str) -> AppResult<()> {
    open(&["-b", bundle])
}

/// 링크를 맡은 앱에 넘긴다. 앞에 있는 앱은 그대로 두라고 하지만, 받은 앱이 스스로 앞으로 나올 수 있다.
pub fn open_behind(url: &str) -> AppResult<()> {
    open(&["-g", url])
}

/// 앞에 있는 앱의 번들 id. `NSWorkspace` 는 이벤트를 돌리지 않는 서버에서 옛 값을 준다.
pub fn front() -> Option<String> {
    let ask = |args: &[&str]| {
        let out = Command::new("/usr/bin/lsappinfo")
            .args(args)
            .output()
            .ok()?;
        String::from_utf8(out.stdout).ok()
    };
    let app = ask(&["front"])?;
    // `"CFBundleIdentifier"="com.apple.finder"`
    let id = ask(&["info", "-only", "bundleid", app.trim()])?;
    let id = id.trim().rsplit_once('=')?.1.trim_matches('"');
    (!id.is_empty()).then(|| id.to_string())
}

/// 전체 디스크 접근 허락이 있는가. 허락 없이는 못 여는 파일을 열어 본다. 이 파일은 묻는 창을 띄우지 않는다.
pub fn full_disk() -> bool {
    let guarded = "Library/Application Support/com.apple.TCC/TCC.db";
    std::fs::File::open(crate::user_home().join(guarded)).is_ok()
}

/// 이 앱에 준 허락만 지운다. ad-hoc 서명이라 업데이트 뒤에는 켜진 채로 듣지 않는 항목이 남는데, 지워야 다시 켤 수 있다.
fn forget(pane: Pane) {
    let service = match pane {
        Pane::Accessibility => "Accessibility",
        Pane::FullDisk => "SystemPolicyAllFiles",
    };
    // 지울 항목이 없으면 실패로 끝난다
    let _ = Command::new("/usr/bin/tccutil")
        .args(["reset", service, crate::APP_ID])
        .output();
}

/// 허락을 켜는 화면을 연다. 아직 허락이 없을 때만 부른다.
pub fn request(pane: Pane) -> AppResult<()> {
    forget(pane);
    let anchor = match pane {
        Pane::Accessibility => {
            ask();
            "Privacy_Accessibility"
        }
        Pane::FullDisk => "Privacy_AllFiles",
    };
    open(&[&format!(
        "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?{anchor}"
    )])
}

/// 키를 그 프로세스에만 보낸다. 앞에 있는 앱에는 가지 않는다.
pub fn press(pid: i32, key: Key) {
    // 사용자가 누르고 있는 수식 키가 섞이지 않게 늘 정해 보낸다
    let (code, flags) = match key {
        Key::Return => (36, CGEventFlags::empty()),
        Key::SelectAll => (0, CGEventFlags::MaskCommand),
        Key::Delete => (51, CGEventFlags::empty()),
    };
    for down in [true, false] {
        if let Some(e) = CGEvent::new_keyboard_event(None, code, down) {
            CGEvent::set_flags(Some(&e), flags);
            CGEvent::post_to_pid(pid, Some(&e));
        }
        std::thread::sleep(KEY_GAP);
    }
}

/// 살아 있는 화면 요소.
#[derive(Clone)]
pub struct Element(CFRetained<AXUIElement>);

impl Element {
    pub fn app(pid: i32) -> Self {
        // SAFETY: 없는 pid 여도 만들어지고, 읽을 때 오류가 난다.
        let e = unsafe { AXUIElement::new_application(pid) };
        // SAFETY: 방금 만든 요소다.
        unsafe { e.set_messaging_timeout(TIMEOUT_SECS) };
        Self(e)
    }

    fn copy(&self, name: &'static str) -> Option<CFRetained<CFType>> {
        let mut out: *const CFType = null();
        // SAFETY: 성공하면 우리가 풀어 줄 값 하나가 `out` 에 담긴다.
        unsafe {
            let e = self
                .0
                .copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut out));
            if e != AXError::Success {
                return None;
            }
            NonNull::new(out.cast_mut()).map(|p| CFRetained::from_raw(p))
        }
    }

    pub fn text(&self, name: &'static str) -> Option<String> {
        self.copy(name).as_deref().and_then(string)
    }

    /// 참 · 거짓 값 (`AXEnabled` · `AXFrontmost`).
    pub fn flag(&self, name: &'static str) -> bool {
        self.copy(name).as_deref().is_some_and(is_true)
    }

    /// 요소 목록 (`AXWindows` · `AXRows` · `AXChildren`).
    pub fn list(&self, name: &'static str) -> Vec<Element> {
        let Some(v) = self.copy(name) else {
            return vec![];
        };
        elements(&v)
    }

    pub fn one(&self, name: &'static str) -> Option<Element> {
        self.copy(name)?.downcast::<AXUIElement>().ok().map(Self)
    }

    /// 이 요소와 아래 `depth` 단계.
    pub fn tree(&self, depth: usize) -> Node {
        let (mut n, kids) = self.node();
        if depth > 0 {
            n.children = kids.iter().map(|k| k.tree(depth - 1)).collect();
        }
        n
    }

    /// 한 번의 조회로 값과 자식을 함께 받는다. 방 목록이 길어 조회 수가 곧 걸리는 시간이다.
    fn node(&self) -> (Node, Vec<Element>) {
        let names = TREE.map(CFString::from_static_str);
        let names = CFArray::from_retained_objects(&names);
        let mut out: *const CFArray = null();
        // SAFETY: 이름 배열은 CFString 만 담고, 성공하면 같은 길이의 값 배열을 우리가 넘겨받는다.
        let values = unsafe {
            let e = self.0.copy_multiple_attribute_values(
                names.as_opaque(),
                AXCopyMultipleAttributeOptions::empty(),
                NonNull::from(&mut out),
            );
            let got = NonNull::new(out.cast_mut()).filter(|_| e == AXError::Success);
            match got {
                Some(p) => CFRetained::cast_unchecked::<CFArray<CFType>>(CFRetained::from_raw(p)),
                None => return (Node::default(), vec![]),
            }
        };
        let at = |i: usize| values.get(i);
        let text = |i: usize| at(i).as_deref().and_then(string).filter(|s| !s.is_empty());
        let mut p = CGPoint::default();
        let mut s = CGSize::default();
        if let Some(v) = at(7) {
            unpack(&v, AXValueType::CGPoint, &mut p);
        }
        if let Some(v) = at(8) {
            unpack(&v, AXValueType::CGSize, &mut s);
        }
        let kids = at(9).as_deref().map(elements).unwrap_or_default();
        let node = Node {
            role: text(0).unwrap_or_default(),
            id: text(1),
            title: text(2),
            desc: text(3),
            help: text(4),
            value: text(5),
            enabled: at(6).as_deref().is_some_and(is_true),
            x: p.x,
            y: p.y,
            w: s.width,
            h: s.height,
            children: vec![],
        };
        (node, kids)
    }

    pub fn press(&self, action: &'static str) -> AppResult<()> {
        // SAFETY: 동작 이름은 CFString 이다.
        let e = unsafe { self.0.perform_action(&CFString::from_static_str(action)) };
        ok(e, action)
    }

    pub fn put(&self, name: &'static str, value: &str) -> AppResult<()> {
        // SAFETY: 글 칸에 글을 넣는다.
        let e = unsafe {
            self.0
                .set_attribute_value(&CFString::from_static_str(name), &CFString::from_str(value))
        };
        ok(e, name)
    }

    /// 켜고 끄는 값을 켠다 (`AXMain` · `AXFocused`).
    pub fn turn_on(&self, name: &'static str) -> AppResult<()> {
        // SAFETY: 켜고 끄는 값에 CFBoolean 을 넣는다.
        let e = unsafe {
            self.0
                .set_attribute_value(&CFString::from_static_str(name), CFBoolean::new(true))
        };
        ok(e, name)
    }

    /// 화면의 같은 요소인가.
    pub fn is(&self, other: &Element) -> bool {
        let (a, b): (&CFType, &CFType) = (&self.0, &other.0);
        a == b
    }

    /// 이 앱 요소가 지금 띄운 메뉴. 메뉴가 떠 있는 동안 앱은 다른 조회에 답하지 않아 화면 자리로 찾는다.
    pub fn open_menu(&self, pid: i32) -> Option<Element> {
        let b = menu_bounds(pid)?;
        let mut out: *const AXUIElement = null();
        // SAFETY: 성공하면 그 자리의 요소 하나를 우리가 넘겨받는다.
        let hit = unsafe {
            let e = self.0.copy_element_at_position(
                (b.origin.x + b.size.width / 2.0) as f32,
                (b.origin.y + MENU_INSET) as f32,
                NonNull::from(&mut out),
            );
            let got = NonNull::new(out.cast_mut()).filter(|_| e == AXError::Success);
            Element(CFRetained::from_raw(got?))
        };
        let mut cur = Some(hit);
        while let Some(e) = cur {
            if e.text("AXRole").as_deref() == Some("AXMenu") {
                return Some(e);
            }
            cur = e.one("AXParent");
        }
        None
    }
}

fn ok(e: AXError, what: &str) -> AppResult<()> {
    if e == AXError::Success {
        return Ok(());
    }
    Err(AppError::unavailable(format!(
        "{what}: accessibility error {}",
        e.0
    )))
}

fn elements(v: &CFType) -> Vec<Element> {
    let Some(a) = v.downcast_ref::<CFArray>() else {
        return vec![];
    };
    // SAFETY: CFArray 는 CF 객체만 담는다. 요소가 아닌 것은 아래에서 거른다.
    let a = unsafe { a.cast_unchecked::<CFType>() };
    a.iter()
        .filter_map(|e| e.downcast::<AXUIElement>().ok().map(Element))
        .collect()
}

fn string(v: &CFType) -> Option<String> {
    v.downcast_ref::<CFString>().map(ToString::to_string)
}

fn is_true(v: &CFType) -> bool {
    v.downcast_ref::<CFBoolean>()
        .is_some_and(CFBoolean::as_bool)
}

fn unpack<T>(v: &CFType, kind: AXValueType, out: &mut T) {
    if let Some(v) = v.downcast_ref::<AXValue>() {
        // SAFETY: `kind` 와 `T` 가 같은 C 구조체다. 종류가 다르면 아무것도 쓰지 않는다.
        unsafe { v.value(kind, NonNull::from(out).cast::<c_void>()) };
    }
}

fn menu_bounds(pid: i32) -> Option<CGRect> {
    let all = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0)?;
    // SAFETY: 창 목록은 문자열 키 사전의 배열이다.
    let all = unsafe { all.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    // SAFETY: CoreGraphics 가 내는 상수 키다.
    let (owner, layer, bounds) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds) };
    all.iter().find_map(|w| {
        let num = |k: &CFString| w.get(k)?.downcast_ref::<CFNumber>()?.as_i32();
        if num(owner) != Some(pid) || num(layer) != Some(MENU_LAYER) {
            return None;
        }
        let b = w.get(bounds)?;
        let mut r = CGRect::default();
        // SAFETY: `kCGWindowBounds` 의 값은 CGRect 를 담은 사전이다.
        let got = unsafe {
            CGRectMakeWithDictionaryRepresentation(b.downcast_ref::<CFDictionary>(), &mut r)
        };
        got.then_some(r)
    })
}
