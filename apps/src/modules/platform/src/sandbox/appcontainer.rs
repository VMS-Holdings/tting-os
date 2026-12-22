//! Windows AppContainer. 허용 폴더에 AppContainer SID 의 ACL 을 더하고, 네트워크를 열 때만 `internetClient` 능력을 준다.
//! AppContainer 는 루프백도 막는다. 플러그인은 호스트와 표준 입출력으로만 이야기하므로 루프백 예외를 두지 않는다.
//! https://learn.microsoft.com/windows/win32/secauthz/implementing-an-appcontainer

#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use std::ffi::OsStr;

/// CreateProcessW 명령줄 한 칸. 규칙: https://learn.microsoft.com/cpp/c-language/parsing-c-command-line-arguments
pub(super) fn quote_arg(arg: &OsStr) -> String {
    let s = arg.to_string_lossy();
    if !s.is_empty() && !s.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return s.into_owned();
    }
    let mut out = String::from('"');
    let mut slashes = 0usize;
    for c in s.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

#[cfg(target_os = "windows")]
pub(super) fn launch(
    program: &std::path::Path,
    args: &[std::ffi::OsString],
    sb: &super::Sandbox,
) -> i32 {
    match imp::launch(program, args, sb) {
        Ok(code) => code as i32,
        Err(e) => {
            eprintln!("tting-task-manager sandbox: {e}");
            125
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_SUCCESS, GENERIC_ALL, GENERIC_EXECUTE, GENERIC_READ, HANDLE, HLOCAL,
        LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW,
        SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID,
        TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::Isolation::{
        CreateAppContainerProfile, DeleteAppContainerProfile,
        DeriveAppContainerSidFromAppContainerName,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, FreeSid, PSID, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES,
        SUB_CONTAINERS_AND_OBJECTS_INHERIT,
    };
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateMutexW, CreateProcessW, DeleteProcThreadAttributeList,
        EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
        InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ReleaseMutex,
        STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
    };

    use super::super::Sandbox;
    use super::quote_arg;

    const ALREADY_EXISTS: i32 = 0x800700B7_u32 as i32;
    const INTERNET_CLIENT_SID: &str = "S-1-15-3-1";
    const SE_GROUP_ENABLED: u32 = 0x4;

    pub(super) fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    /// 차례([`Turn`])를 지키지 않는 예전 판의 프로세스와 같은 프로필을 동시에 처음 만들 때 프로필 만들기 · 그 안에서
    /// 프로세스 띄우기를 다시 해 보는 횟수. 한쪽이 만드는 도중이면 다른 쪽은 경로 없음(0x80070003) 같은 오류를 받는다. 50ms 부터 두 배씩 쉰다.
    const CREATE_TRIES: u32 = 6;
    const TURN_WITHIN_MS: u32 = 30_000;

    /// 프로필 하나를 만드는 차례. 여러 프로세스가 같은 프로필을 한꺼번에 처음 만들면 Windows 가 그 프로필을 망가진 채로
    /// 남기기도 하고, 그 뒤로는 만들기가 늘 접근 거부(0x80070005)로 끝난다.
    pub(super) struct Turn(HANDLE);

    impl Turn {
        pub(super) fn take(profile: &str) -> Self {
            let name = format!("Local\\{}.profile", profile.replace('\\', "_"));
            let name = wide(OsStr::new(&name));
            // SAFETY: 이름은 NUL 로 끝난다. 쥐던 프로세스가 죽었으면 기다림이 넘겨받고, 끝내 못 쥐면 그대로 만든다.
            unsafe {
                let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
                if !h.is_null() {
                    WaitForSingleObject(h, TURN_WITHIN_MS);
                }
                Self(h)
            }
        }
    }

    impl Drop for Turn {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: 이 값만 쥔 핸들이다. 쥐지 못한 차례를 놓는 것은 실패할 뿐이다.
                unsafe {
                    ReleaseMutex(self.0);
                    CloseHandle(self.0);
                }
            }
        }
    }

    pub(super) fn container_sid(name: &str) -> Result<PSID, String> {
        let n = wide(OsStr::new(name));
        let _turn = Turn::take(name);
        create_profile(&n).or_else(|_| {
            // SAFETY: 이름은 NUL 로 끝난다. 차례 없이 만들던 판이 망가뜨린 프로필은 지워야 다시 만들어진다.
            unsafe { DeleteAppContainerProfile(n.as_ptr()) };
            create_profile(&n)
        })
    }

    fn create_profile(n: &[u16]) -> Result<PSID, String> {
        let mut last = 0;
        for attempt in 0..CREATE_TRIES {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(25 << attempt));
            }
            let mut sid: PSID = std::ptr::null_mut();
            // SAFETY: 이름은 NUL 로 끝나고 sid 는 출력 칸이다.
            let hr = unsafe {
                CreateAppContainerProfile(
                    n.as_ptr(),
                    n.as_ptr(),
                    n.as_ptr(),
                    std::ptr::null(),
                    0,
                    &mut sid,
                )
            };
            if hr == 0 {
                return Ok(sid);
            }
            if hr == ALREADY_EXISTS {
                // SAFETY: 위와 같다.
                let hr = unsafe { DeriveAppContainerSidFromAppContainerName(n.as_ptr(), &mut sid) };
                if hr != 0 {
                    return Err(format!("derive appcontainer sid: {hr:#x}"));
                }
                return Ok(sid);
            }
            last = hr;
        }
        Err(format!("create appcontainer profile: {last:#x}"))
    }

    fn grant(path: &Path, sid: PSID, access: u32) -> Result<(), String> {
        let p = wide(path.as_os_str());
        let mut old: *mut ACL = std::ptr::null_mut();
        let mut sd = std::ptr::null_mut();
        // SAFETY: 경로는 NUL 로 끝나고, 출력 칸만 넘긴다.
        let r = unsafe {
            GetNamedSecurityInfoW(
                p.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut old,
                std::ptr::null_mut(),
                &mut sd,
            )
        };
        if r != ERROR_SUCCESS {
            return Err(format!("read acl {}: {r}", path.display()));
        }
        let ea = EXPLICIT_ACCESS_W {
            grfAccessPermissions: access,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: 0,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: sid as *mut u16,
            },
        };
        let mut new: *mut ACL = std::ptr::null_mut();
        // SAFETY: ea 는 살아 있고 old 는 위에서 받은 DACL.
        let r = unsafe { SetEntriesInAclW(1, &ea, old, &mut new) };
        let out = if r == ERROR_SUCCESS {
            // SAFETY: new 는 SetEntriesInAclW 가 만든 DACL.
            let r = unsafe {
                SetNamedSecurityInfoW(
                    p.as_ptr() as *mut u16,
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    new,
                    std::ptr::null(),
                )
            };
            if r == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("write acl {}: {r}", path.display()))
            }
        } else {
            Err(format!("build acl {}: {r}", path.display()))
        };
        // SAFETY: 두 값 모두 LocalAlloc 으로 받은 것이다.
        unsafe {
            LocalFree(new as HLOCAL);
            LocalFree(sd as HLOCAL);
        }
        out
    }

    pub(super) fn launch(
        program: &Path,
        args: &[std::ffi::OsString],
        sb: &Sandbox,
    ) -> Result<u32, String> {
        let sid = container_sid(&sb.name)?;
        for p in sb.exec.iter().chain(&sb.read) {
            if p.exists() {
                grant(p, sid, GENERIC_READ | GENERIC_EXECUTE)?;
            }
        }
        for p in &sb.write {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            grant(p, sid, GENERIC_ALL)?;
        }
        let mut caps: Vec<SID_AND_ATTRIBUTES> = Vec::new();
        let mut net_sid: PSID = std::ptr::null_mut();
        if sb.network {
            let s = wide(OsStr::new(INTERNET_CLIENT_SID));
            // SAFETY: 문자열은 NUL 로 끝난다.
            if unsafe { ConvertStringSidToSidW(s.as_ptr(), &mut net_sid) } == 0 {
                return Err("internetClient sid".into());
            }
            caps.push(SID_AND_ATTRIBUTES {
                Sid: net_sid,
                Attributes: SE_GROUP_ENABLED,
            });
        }
        let sc = SECURITY_CAPABILITIES {
            AppContainerSid: sid,
            Capabilities: if caps.is_empty() {
                std::ptr::null_mut()
            } else {
                caps.as_mut_ptr()
            },
            CapabilityCount: caps.len() as u32,
            Reserved: 0,
        };
        let mut size = 0usize;
        // SAFETY: 크기만 묻는 호출.
        unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size) };
        let mut buf = vec![0u8; size];
        let list = buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        // SAFETY: buf 는 요구한 크기다. sc 는 CreateProcessW 가 끝날 때까지 살아 있다.
        let ok = unsafe {
            InitializeProcThreadAttributeList(list, 1, 0, &mut size) != 0
                && UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                    &sc as *const SECURITY_CAPABILITIES as *const _,
                    std::mem::size_of::<SECURITY_CAPABILITIES>(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                ) != 0
        };
        if !ok {
            return Err(format!(
                "attribute list: {}",
                std::io::Error::last_os_error()
            ));
        }
        let mut line: Vec<String> = vec![quote_arg(program.as_os_str())];
        line.extend(args.iter().map(|a| quote_arg(a)));
        let line = line.join(" ");
        // SAFETY: 아래 구조체는 모두 0 으로 시작해도 되는 C 구조체다.
        let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        // SAFETY: 표준 핸들 조회.
        unsafe {
            si.StartupInfo.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
            si.StartupInfo.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
            si.StartupInfo.hStdError = GetStdHandle(STD_ERROR_HANDLE);
        }
        si.lpAttributeList = list;
        // SAFETY: 위와 같다.
        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        // 프로필을 다른 프로세스가 만드는 도중이면(이미 있다는 답만 받은 경우) 그 등록이 덜 끝나 실패한다.
        // 띄울 파일이 있으면 잠깐 쉬고 다시 띄운다.
        let mut attempt = 0;
        let (created, err) = loop {
            let mut cmdline = wide(OsStr::new(&line));
            // SAFETY: cmdline 은 쓸 수 있는 NUL 끝 버퍼, si · pi 는 살아 있다.
            let created = unsafe {
                CreateProcessW(
                    std::ptr::null(),
                    cmdline.as_mut_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW,
                    std::ptr::null(),
                    std::ptr::null(),
                    &si.StartupInfo,
                    &mut pi,
                )
            };
            let err = std::io::Error::last_os_error();
            attempt += 1;
            // 등록이 덜 끝났을 때의 오류는 파일 없음(2) · 경로 없음(3) · 장치 오류(31) 등 한 가지가 아니다.
            if created != 0 || !program.exists() || attempt >= CREATE_TRIES {
                break (created, err);
            }
            std::thread::sleep(std::time::Duration::from_millis(25 << attempt));
        };
        // SAFETY: 만든 자원을 돌려준다.
        unsafe {
            DeleteProcThreadAttributeList(list);
            if !net_sid.is_null() {
                LocalFree(net_sid as HLOCAL);
            }
            FreeSid(sid);
        }
        if created == 0 {
            return Err(format!("create process: {err}"));
        }
        let mut code = 1u32;
        // SAFETY: pi 의 핸들은 CreateProcessW 가 준 것이다.
        unsafe {
            WaitForSingleObject(pi.hProcess, INFINITE);
            GetExitCodeProcess(pi.hProcess, &mut code);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_like_the_c_runtime() {
        assert_eq!(quote_arg(OsStr::new("plain")), "plain");
        assert_eq!(quote_arg(OsStr::new("")), "\"\"");
        assert_eq!(
            quote_arg(OsStr::new(r"C:\Program Files\x")),
            r#""C:\Program Files\x""#
        );
        assert_eq!(quote_arg(OsStr::new(r#"a"b"#)), r#""a\"b""#);
        assert_eq!(quote_arg(OsStr::new(r"dir with\ ")), r#""dir with\ ""#);
        assert_eq!(quote_arg(OsStr::new(r"end\ x\")), r#""end\ x\\""#);
    }

    /// 같은 이름의 프로필을 여러 곳에서 동시에 처음 만들고 곧바로 그 안에서 프로세스를 띄워도 모두 뜬다.
    /// 만드는 도중이면 프로필 만들기가 경로 없음(0x80070003) 등으로, 프로세스 만들기가 파일 없음(os error 2)으로
    /// 실패하던 경합이다(Windows CI 의 플러그인 시험).
    #[cfg(target_os = "windows")]
    #[test]
    fn many_first_launches_into_one_new_profile_all_start() {
        use std::sync::{Arc, Barrier};
        use windows_sys::Win32::Security::Isolation::DeleteAppContainerProfile;

        let cmd = std::path::PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"))
            .join("System32")
            .join("cmd.exe");
        for round in 0..10 {
            let name = format!(
                "tting-task-manager.test.race.{}.{round}",
                std::process::id()
            );
            let start = Arc::new(Barrier::new(16));
            let threads: Vec<_> = (0..16)
                .map(|_| {
                    let start = start.clone();
                    let cmd = cmd.clone();
                    let sb = super::super::Sandbox {
                        name: name.clone(),
                        ..Default::default()
                    };
                    std::thread::spawn(move || {
                        start.wait();
                        imp::launch(&cmd, &["/c".into(), "exit".into(), "7".into()], &sb)
                    })
                })
                .collect();
            for t in threads {
                assert_eq!(t.join().unwrap(), Ok(7));
            }
            let wide_name = imp::wide(OsStr::new(&name));
            // SAFETY: 이름은 NUL 로 끝난다.
            unsafe { DeleteAppContainerProfile(wide_name.as_ptr()) };
        }
    }

    /// 같은 프로필의 차례는 스레드 · 프로세스를 가리지 않고 한 번에 하나만 쥔다.
    #[cfg(target_os = "windows")]
    #[test]
    fn one_holds_the_turn_at_a_time() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let name = format!("tting-task-manager.test.turn.{}", std::process::id());
        let inside = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..20 {
                        let _turn = imp::Turn::take(&name);
                        assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0);
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        inside.fetch_sub(1, Ordering::SeqCst);
                    }
                });
            }
        });
    }
}
