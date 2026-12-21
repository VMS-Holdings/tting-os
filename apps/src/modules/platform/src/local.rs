//! 같은 컴퓨터의 같은 사용자만 붙는 통로. Unix 는 유닉스 소켓, Windows 는 이름 있는 파이프.

use std::io;
use std::path::Path;

use tokio::io::{AsyncRead, AsyncWrite};

trait Duplex: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Duplex for T {}

pub struct LocalStream(Box<dyn Duplex>);

impl LocalStream {
    /// 이미 이어진 통로 (한 프로세스 안에서 쓰는 메모리 통로).
    pub fn new(s: impl AsyncRead + AsyncWrite + Send + Unpin + 'static) -> Self {
        Self(Box::new(s))
    }

    pub fn split(
        self,
    ) -> (
        impl AsyncRead + Send + Unpin + 'static,
        impl AsyncWrite + Send + Unpin + 'static,
    ) {
        tokio::io::split(self.0)
    }
}

#[cfg(unix)]
mod os {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::path::PathBuf;

    use tokio::net::{UnixListener, UnixStream};

    use super::*;

    /// 소켓 경로의 한도는 macOS 104 · Linux 108 바이트다 (끝의 NUL 포함).
    const PATH_MAX: usize = 100;

    fn my_uid() -> u32 {
        // SAFETY: 언제나 성공하는 읽기다.
        unsafe { libc::geteuid() }
    }

    fn private_dir(dir: &Path) -> io::Result<()> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        let m = std::fs::symlink_metadata(dir)?;
        if !m.is_dir() || m.uid() != my_uid() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} belongs to someone else", dir.display()),
            ));
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
    }

    /// 폴더가 깊어 한도를 넘으면 `/tmp` 아래 내 폴더에 둔다.
    pub(super) fn endpoint(dir: &Path, id: &str) -> io::Result<String> {
        let near = dir.join("host.sock");
        let path = if near.as_os_str().len() <= PATH_MAX {
            near
        } else {
            PathBuf::from(format!("/tmp/tting-task-manager-{}", my_uid()))
                .join(format!("{id}.sock"))
        };
        private_dir(path.parent().unwrap_or(dir))?;
        Ok(path.to_string_lossy().into_owned())
    }

    fn check_peer(s: &UnixStream) -> io::Result<()> {
        if s.peer_cred()?.uid() == my_uid() {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "another user's process",
        ))
    }

    pub struct Listener {
        inner: UnixListener,
        path: String,
    }

    impl Listener {
        pub(super) fn bind(endpoint: &str) -> io::Result<Self> {
            let _ = std::fs::remove_file(endpoint);
            let inner = UnixListener::bind(endpoint)?;
            std::fs::set_permissions(endpoint, std::fs::Permissions::from_mode(0o600))?;
            Ok(Self {
                inner,
                path: endpoint.into(),
            })
        }

        pub(super) async fn accept(&mut self) -> io::Result<LocalStream> {
            loop {
                let (s, _) = self.inner.accept().await?;
                if check_peer(&s).is_ok() {
                    return Ok(LocalStream::new(s));
                }
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    pub(super) async fn connect(endpoint: &str) -> io::Result<LocalStream> {
        let s = UnixStream::connect(endpoint).await?;
        check_peer(&s)?;
        Ok(LocalStream::new(s))
    }
}

/// 파이프의 기본 권한은 만든 사용자 · 관리자 · 시스템에게만 쓰기를 준다. 다른 사용자는 양쪽으로 열지 못하고,
/// 읽기로만 열어도 말을 걸 수 없어 아무것도 받지 못한다.
#[cfg(windows)]
mod os {
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeServer, PipeMode, ServerOptions,
    };

    use super::*;

    const ERROR_PIPE_BUSY: i32 = 231;

    pub(super) fn endpoint(_dir: &Path, id: &str) -> io::Result<String> {
        Ok(format!(r"\\.\pipe\tting-task-manager-{id}"))
    }

    fn make(endpoint: &str, first: bool) -> io::Result<NamedPipeServer> {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .pipe_mode(PipeMode::Byte)
            .create(endpoint)
    }

    pub struct Listener {
        next: NamedPipeServer,
        endpoint: String,
    }

    impl Listener {
        pub(super) fn bind(endpoint: &str) -> io::Result<Self> {
            Ok(Self {
                next: make(endpoint, true)?,
                endpoint: endpoint.into(),
            })
        }

        pub(super) async fn accept(&mut self) -> io::Result<LocalStream> {
            self.next.connect().await?;
            let next = make(&self.endpoint, false)?;
            Ok(LocalStream::new(std::mem::replace(&mut self.next, next)))
        }
    }

    pub(super) async fn connect(endpoint: &str) -> io::Result<LocalStream> {
        for _ in 0..100 {
            match ClientOptions::new().open(endpoint) {
                Ok(c) => return Ok(LocalStream::new(c)),
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "the pipe is busy"))
    }
}

pub struct LocalListener(os::Listener);

impl LocalListener {
    pub fn bind(endpoint: &str) -> io::Result<Self> {
        os::Listener::bind(endpoint).map(Self)
    }

    /// 다음 손님. 다른 사용자의 프로세스는 돌려보낸다.
    pub async fn accept(&mut self) -> io::Result<LocalStream> {
        self.0.accept().await
    }
}

/// `dir` 을 쓰는 통로의 주소. `id` 는 겹치지 않는 값이어야 한다.
pub fn local_endpoint(dir: &Path, id: &str) -> io::Result<String> {
    os::endpoint(dir, id)
}

pub async fn connect_local(endpoint: &str) -> io::Result<LocalStream> {
    os::connect(endpoint).await
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    use super::*;

    async fn talk(dir: &Path, id: &str) -> String {
        let endpoint = local_endpoint(dir, id).unwrap();
        let mut l = LocalListener::bind(&endpoint).unwrap();
        let server = tokio::spawn(async move {
            let (r, mut w) = l.accept().await.unwrap().split();
            let mut line = String::new();
            BufReader::new(r).read_line(&mut line).await.unwrap();
            w.write_all(line.to_uppercase().as_bytes()).await.unwrap();
            w.flush().await.unwrap();
            // 받는 쪽이 다 읽을 때까지 연다
            let _ = l.accept().await;
        });
        let (r, mut w) = connect_local(&endpoint).await.unwrap().split();
        w.write_all(b"hello\n").await.unwrap();
        w.flush().await.unwrap();
        let mut line = String::new();
        BufReader::new(r).read_line(&mut line).await.unwrap();
        server.abort();
        line
    }

    #[tokio::test]
    async fn both_ends_talk_even_from_a_deep_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let id = format!("t{}", std::process::id());
        assert_eq!(talk(&tmp.path().join("a"), &id).await, "HELLO\n");
        let deep = tmp.path().join("d".repeat(90));
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(talk(&deep, &format!("{id}-deep")).await, "HELLO\n");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn only_the_owner_can_reach_the_socket() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("h");
        let endpoint = local_endpoint(&dir, &format!("p{}", std::process::id())).unwrap();
        let _l = LocalListener::bind(&endpoint).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(Path::new(&endpoint)), 0o600);
        assert_eq!(mode(Path::new(&endpoint).parent().unwrap()), 0o700);
    }
}
