//! Linux Landlock. 규칙 묶음은 부모에서 만들고, 자식은 exec 직전에 `restrict_self` 만 부른다(fork 뒤에는 할당하지 않는다).
//! 커널 문서: https://docs.kernel.org/userspace-api/landlock.html

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::path::PathBuf;

use super::Sandbox;

pub(super) const EXECUTE: u64 = 1;
pub(super) const WRITE_FILE: u64 = 1 << 1;
pub(super) const READ_FILE: u64 = 1 << 2;
pub(super) const READ_DIR: u64 = 1 << 3;
const ABI1_ALL: u64 = (1 << 13) - 1;
const REFER: u64 = 1 << 13;
const TRUNCATE: u64 = 1 << 14;
const IOCTL_DEV: u64 = 1 << 15;
/// 파일(폴더가 아닌 것)에 줄 수 있는 권한.
pub(super) const FILE_RIGHTS: u64 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE | IOCTL_DEV;
pub(super) const NET_BIND_TCP: u64 = 1;
pub(super) const NET_CONNECT_TCP: u64 = 1 << 1;

const SYSTEM_READ: [&str; 6] = ["/usr", "/lib", "/lib64", "/bin", "/etc", "/dev"];

pub(super) fn handled_fs(abi: u32) -> u64 {
    let mut v = ABI1_ALL;
    if abi >= 2 {
        v |= REFER;
    }
    if abi >= 3 {
        v |= TRUNCATE;
    }
    if abi >= 5 {
        v |= IOCTL_DEV;
    }
    v
}

/// 네트워크를 막을 때 다루는 권한. ABI 4 전 커널은 TCP 를 거를 수 없다.
pub(super) fn handled_net(abi: u32, sb: &Sandbox) -> u64 {
    if sb.network || abi < 4 {
        0
    } else {
        NET_BIND_TCP | NET_CONNECT_TCP
    }
}

/// (경로, 허용 권한). 파일 경로면 적용할 때 [`FILE_RIGHTS`] 로 줄인다.
pub(super) fn rules(sb: &Sandbox, abi: u32) -> Vec<(PathBuf, u64)> {
    let read = READ_FILE | READ_DIR;
    let mut v: Vec<(PathBuf, u64)> = SYSTEM_READ
        .iter()
        .map(|p| (PathBuf::from(p), read | EXECUTE))
        .collect();
    v.push((PathBuf::from("/dev/null"), read | WRITE_FILE));
    v.extend(sb.exec.iter().map(|p| (p.clone(), read | EXECUTE)));
    v.extend(sb.read.iter().map(|p| (p.clone(), read)));
    v.extend(sb.write.iter().map(|p| (p.clone(), handled_fs(abi))));
    v
}

/// 커널의 Landlock ABI 판. 없으면 0.
pub(super) fn abi() -> u32 {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: 버전 질의는 포인터를 읽지 않는다.
        let v = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<u8>(),
                0usize,
                1 as libc::c_uint,
            )
        };
        v.max(0) as u32
    }
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}

#[cfg(target_os = "linux")]
pub(super) fn apply_on_exec(
    cmd: &mut std::process::Command,
    sb: &Sandbox,
) -> tting_task_manager_base::AppResult<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    use tting_task_manager_base::AppError;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
        handled_access_net: u64,
    }
    #[repr(C, packed)]
    struct PathBeneath {
        allowed_access: u64,
        parent_fd: i32,
    }
    const RULE_PATH_BENEATH: libc::c_int = 1;

    let abi = abi();
    if abi == 0 {
        tracing::warn!(sandbox = %sb.name, "landlock is not available, running without a sandbox");
        return Ok(());
    }
    let attr = RulesetAttr {
        handled_access_fs: handled_fs(abi),
        handled_access_net: handled_net(abi, sb),
    };
    // SAFETY: attr 는 살아 있는 구조체, 크기를 함께 넘긴다.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attr as *const RulesetAttr,
            std::mem::size_of::<RulesetAttr>(),
            0u32,
        )
    };
    if fd < 0 {
        return Err(AppError::internal(std::io::Error::last_os_error()));
    }
    // SAFETY: 방금 커널이 준 fd 이고 O_CLOEXEC 로 열려 있다.
    let ruleset = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    for (path, access) in rules(sb, abi) {
        let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
            continue;
        };
        // SAFETY: c 는 NUL 로 끝나는 경로.
        let raw = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if raw < 0 {
            continue;
        }
        // SAFETY: 위에서 연 fd.
        let parent = unsafe { OwnedFd::from_raw_fd(raw) };
        let access = if path.is_dir() {
            access
        } else {
            access & FILE_RIGHTS
        };
        let rule = PathBeneath {
            allowed_access: access & handled_fs(abi),
            parent_fd: parent.as_raw_fd(),
        };
        // SAFETY: rule 은 살아 있고 ruleset 은 열린 fd.
        let r = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                ruleset.as_raw_fd(),
                RULE_PATH_BENEATH,
                &rule as *const PathBeneath,
                0u32,
            )
        };
        if r < 0 {
            return Err(AppError::internal(format!(
                "landlock rule {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            )));
        }
    }
    let ruleset = std::sync::Arc::new(ruleset);
    // SAFETY: fork 뒤 자식에서는 시스템 호출 두 개만 부른다(할당 없음).
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::syscall(libc::SYS_landlock_restrict_self, ruleset.as_raw_fd(), 0u32) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rights_grow_with_abi_and_network_is_only_handled_when_closed() {
        assert_eq!(handled_fs(1), ABI1_ALL);
        assert_eq!(
            handled_fs(5) & (REFER | TRUNCATE | IOCTL_DEV),
            REFER | TRUNCATE | IOCTL_DEV
        );
        let closed = Sandbox::default();
        assert_eq!(handled_net(4, &closed), NET_BIND_TCP | NET_CONNECT_TCP);
        assert_eq!(handled_net(3, &closed), 0);
        let open = Sandbox {
            network: true,
            ..Default::default()
        };
        assert_eq!(handled_net(6, &open), 0);
    }

    #[test]
    fn only_write_paths_get_write_rights() {
        let sb = Sandbox {
            exec: vec![PathBuf::from("/b")],
            read: vec![PathBuf::from("/r")],
            write: vec![PathBuf::from("/w")],
            ..Default::default()
        };
        let r = rules(&sb, 3);
        let get = |p: &str| r.iter().find(|(x, _)| x == &PathBuf::from(p)).unwrap().1;
        assert_eq!(get("/b") & WRITE_FILE, 0);
        assert_ne!(get("/b") & EXECUTE, 0);
        assert_eq!(get("/r") & (WRITE_FILE | EXECUTE), 0);
        assert_eq!(get("/w"), handled_fs(3));
        assert!(
            !r.iter()
                .any(|(p, _)| p.starts_with("/home") || p == &PathBuf::from("/proc"))
        );
    }
}
