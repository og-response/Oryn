use anyhow::{anyhow, bail, Context, Result};
use regex::Regex;
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, UNIX_EPOCH};
use suppaftp::list::{File, ListParser};
use suppaftp::rustls::{ClientConfig, RootCertStore};
use suppaftp::types::FileType;
use suppaftp::{FtpError, FtpResult, RustlsConnector, RustlsFtpStream, Status};

use super::error::{ConnectError, LoginFailure};
use super::line::{Failure, Line};
use super::profile::{Protocol, RemoteProfile};
use super::session::{leads_out, Listing, RemoteStat};
use super::tcp;

#[cfg(feature = "test-support")]
pub mod test_support;

const MAX_LIST_LINES: usize = 200_000;
const MAX_LIST_BYTES: u64 = 64 << 20;
const MIN_BYTES_PER_WINDOW: u64 = 4096;

pub(super) fn list_limits() -> (usize, u64) {
    #[cfg(feature = "test-support")]
    if let Some(limits) = test_support::list_limits() {
        return limits;
    }
    (MAX_LIST_LINES, MAX_LIST_BYTES)
}

fn data_socket(addr: SocketAddr, timeout: Duration) -> FtpResult<TcpStream> {
    tcp::open(addr, timeout).map_err(FtpError::ConnectionError)
}

/// The socket timeout only bounds one read or write, so a server that sends a byte now and then
/// would hold a transfer forever. Each timeout window must move some bytes, or the transfer stops.
pub struct Paced<S> {
    inner: S,
    window: Duration,
    started: Instant,
    moved: u64,
}

impl<S> Paced<S> {
    pub fn new(inner: S) -> Self {
        Self {
            inner,
            window: tcp::io_timeout(),
            started: Instant::now(),
            moved: 0,
        }
    }

    pub fn into_inner(self) -> S {
        self.inner
    }

    fn count(&mut self, n: usize) -> std::io::Result<usize> {
        self.moved += n as u64;
        if n > 0 && self.started.elapsed() >= self.window {
            if self.moved < MIN_BYTES_PER_WINDOW {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!(
                        "The server moved under {MIN_BYTES_PER_WINDOW} bytes in {} s, so Oryn stopped the transfer",
                        self.window.as_secs_f32()
                    ),
                ));
            }
            self.started = Instant::now();
            self.moved = 0;
        }
        Ok(n)
    }
}

impl<S: Read> Read for Paced<S> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count(n)
    }
}

impl<S: Write> Write for Paced<S> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.count(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

pub fn connect(profile: &RemoteProfile) -> Result<(RustlsFtpStream, Line), ConnectError> {
    let addr = format!("{}:{}", profile.host, profile.port);
    let timeout = tcp::io_timeout();
    let control = tcp::connect(&profile.host, profile.port)?;
    let line = Line::new(&control).context("Failed to keep the connection")?;
    let mut stream = RustlsFtpStream::connect_with_stream(control)
        .with_context(|| format!("{addr} did not answer as an FTP server"))?
        .passive_stream_builder(move |data| data_socket(data, timeout));
    stream.set_passive_nat_workaround(true);
    if profile.protocol == Protocol::Ftps {
        stream = stream
            .into_secure(RustlsConnector::from(tls_config()?), &profile.host)
            .map_err(|e| tls_error(&profile.host, e))?;
    }
    let password = profile.password.as_deref().unwrap_or_default();
    stream
        .login(profile.username.as_str(), password)
        .map_err(|e| login_error(password, e))?;
    stream
        .transfer_type(FileType::Binary)
        .context("The server does not send files as they are")?;
    Ok((stream, line))
}

fn tls_error(host: &str, error: FtpError) -> ConnectError {
    let failed = format!("Could not open a secure connection to {host}: {error}.");
    let untrusted = match &error {
        FtpError::ConnectionError(e) => e.get_ref().is_some_and(|inner| {
            matches!(
                inner.downcast_ref(),
                Some(suppaftp::rustls::Error::InvalidCertificate(_))
            )
        }),
        _ => false,
    };
    if untrusted {
        return ConnectError::UntrustedServer(format!("{failed} The server certificate is not trusted or does not match the host name. The password was not sent."));
    }
    anyhow!("{failed} The server may not offer FTPS. The password was not sent.").into()
}

/// The words of the server are shown, but not when they repeat the password.
fn login_error(password: &str, error: FtpError) -> ConnectError {
    let mut said = error.to_string();
    if !password.is_empty() && said.contains(password) {
        said = "The server refused it".into();
    }
    let text = format!("FTP login failed. Check the user name and password: {said}");
    match error {
        FtpError::UnexpectedResponse(reply) if reply.status == Status::NotLoggedIn => {
            ConnectError::Login {
                why: match password {
                    "" => LoginFailure::PasswordNeeded,
                    _ => LoginFailure::PasswordRefused,
                },
                takes_password: true,
                text,
            }
        }
        _ => anyhow!(text).into(),
    }
}

fn tls_config() -> Result<Arc<ClientConfig>> {
    #[allow(unused_mut)]
    let mut roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[cfg(feature = "test-support")]
    test_support::add_trusted(&mut roots);
    let provider = Arc::new(suppaftp::rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// As in ssh2, only Windows paths turn `\` into `/`. Elsewhere it is part of a name.
#[cfg(windows)]
pub fn text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(not(windows))]
pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn safe_name(name: &str) -> bool {
    !leads_out(name, cfg!(windows)) && !name.contains(['\\', '\r', '\n'])
}

/// The mark after the rights says that a file has more of them, such as an access list.
static MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([-ld][-rwxsStT]{9})[+.@](\s)").unwrap());
static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([-ld])[-rwxsStT]{9}\s+\d+\s+\S+\s+\S+\s+(\d+)\s+(\d{4})-(\d\d)-(\d\d) (\d\d):(\d\d) (.+)$",
    )
    .unwrap()
});

fn parse(line: &str) -> Option<File> {
    let line = MARK.replace(line, "$1$2");
    ListParser::parse_posix(&line)
        .or_else(|_| ListParser::parse_dos(&line))
        .ok()
        .or_else(|| parse_iso_date(&line))
}

/// `suppaftp` knows such a date only in a line of `MLSD`, so this makes one.
fn parse_iso_date(line: &str) -> Option<File> {
    let (_, [kind, size, year, month, day, hour, minute, name]) =
        ISO_DATE.captures(line)?.extract();
    let (kind, name) = match kind {
        "d" => ("dir", name),
        "l" => ("link", name.split(" -> ").next()?),
        _ => ("file", name),
    };
    let date = format!("{year}{month}{day}{hour}{minute}00");
    ListParser::parse_mlsd(&format!("type={kind};size={size};modify={date}; {name}")).ok()
}

fn entry(dir: &Path, line: &str) -> Option<(PathBuf, RemoteStat)> {
    let file = parse(line)?;
    let name = file.name();
    let unclear = file.is_symlink() && line.matches(" -> ").count() > 1;
    if unclear || !safe_name(name) {
        return None;
    }
    let is_dir = file.is_directory();
    let link = file.is_symlink();
    let stat = RemoteStat {
        is_dir,
        link,
        size: (!is_dir && !link).then_some(file.size() as u64),
        mtime: file
            .modified()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs()),
    };
    Some((dir.join(file.name()), stat))
}

pub(super) fn too_long(dir: &Path, max_lines: usize) -> anyhow::Error {
    anyhow!(
        "The listing of {} has over {max_lines} lines, so Oryn stopped reading it",
        text(dir)
    )
}

fn list_lines(stream: &mut RustlsFtpStream, dir: &Path) -> Result<Vec<String>> {
    let (max_lines, max_bytes) = list_limits();
    let command = format!("LIST {}", text(dir));
    let (_, mut data) =
        stream.custom_data_command(command, &[Status::AboutToSend, Status::AlreadyOpen])?;
    let mut raw = Vec::new();
    Paced::new(&mut data)
        .take(max_bytes + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > max_bytes {
        bail!(
            "The server sent a listing of {} over {} MiB, so Oryn stopped reading it",
            text(dir),
            max_bytes >> 20
        );
    }
    data.finish()?;
    let lines: Vec<String> = String::from_utf8_lossy(&raw)
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with("total "))
        .map(str::to_string)
        .collect();
    if lines.len() > max_lines {
        return Err(too_long(dir, max_lines));
    }
    Ok(lines)
}

pub fn list(stream: &mut RustlsFtpStream, dir: &Path) -> Result<Listing> {
    let lines = list_lines(stream, dir)?;
    if !lines.is_empty() && lines.iter().all(|line| parse(line).is_none()) {
        bail!(
            "Oryn could not read the server's listing of {}: {:?}",
            text(dir),
            lines[0]
        );
    }
    let mut listing = Listing::default();
    for line in &lines {
        match (entry(dir, line), parse(line)) {
            (Some(found), _) => listing.entries.push(found),
            (None, Some(file)) if matches!(file.name(), "." | "..") => {}
            (None, Some(file)) => listing.left_out.push(file.name().into()),
            (None, None) => listing.left_out.push(line.clone()),
        }
    }
    Ok(listing)
}

fn find(stream: &mut RustlsFtpStream, dir: &Path, name: &OsStr) -> Result<Option<RemoteStat>> {
    let entries = list(stream, dir)?.entries.into_iter();
    let mut named = entries.filter(|(found, _)| found.file_name() == Some(name));
    Ok(named.next().map(|(_, stat)| stat))
}

pub fn stat(stream: &mut RustlsFtpStream, path: &Path, follow: bool) -> Result<RemoteStat> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Ok(RemoteStat {
            is_dir: true,
            ..RemoteStat::default()
        });
    };
    let found = find(stream, dir, name)?
        .ok_or_else(|| anyhow!("No such file on the server: {}", text(path)))?;
    if follow && found.link {
        return Ok(RemoteStat {
            is_dir: opens_as_folder(stream, path)?,
            ..RemoteStat::default()
        });
    }
    Ok(found)
}

/// FTP cannot ask where a link points, so this enters it and goes back to the folder it was in,
/// which later relative paths depend on.
fn opens_as_folder(stream: &mut RustlsFtpStream, path: &Path) -> Result<bool> {
    let back = stream.pwd()?;
    match stream.cwd(text(path)) {
        Ok(()) => {
            stream.cwd(back)?;
            Ok(true)
        }
        Err(e) if e.leaves_an_answer_due() => Err(e.into()),
        Err(_) => Ok(false),
    }
}

/// FTP has no rename that refuses to replace, so the target is checked first. A file created
/// at the target between the check and the rename is replaced.
pub fn rename(stream: &mut RustlsFtpStream, from: &Path, to: &Path, replace: bool) -> Result<()> {
    if let (false, Some(dir), Some(name)) = (replace, to.parent(), to.file_name()) {
        if find(stream, dir, name)?.is_some() {
            bail!("{} already exists on the server", text(to));
        }
    }
    Ok(stream.rename(text(from), text(to))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_server_names_are_refused() {
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "../up",
            "a\\b",
            "nul\0name",
            "a\r\nDELE b",
        ] {
            assert!(!safe_name(bad), "{bad:?}");
        }
        for good in ["a", "a..b", ".hidden", "with space.txt", "ünï"] {
            assert!(safe_name(good), "{good:?}");
        }
    }

    #[test]
    fn list_lines_become_entries() {
        let dir = Path::new("/srv");
        let (path, stat) = entry(
            dir,
            "-rw-r--r-- 1 owner group 12 Nov 22 2025 hello world.txt",
        )
        .unwrap();
        assert_eq!(text(&path), "/srv/hello world.txt");
        assert!(!stat.is_dir && !stat.link);
        assert_eq!(stat.size, Some(12));
        assert!(stat.mtime.is_some());
        let (path, stat) = entry(dir, "drwxr-xr-x 1 owner group 4096 Nov 22 2025 docs").unwrap();
        assert_eq!(path.file_name().unwrap(), "docs");
        assert!(stat.is_dir);
        assert_eq!(stat.size, None);
        let (path, link) = entry(
            dir,
            "lrwxrwxrwx 1 owner group 11 Nov 22 2025 www -> public_html",
        )
        .unwrap();
        assert_eq!(text(&path), "/srv/www");
        assert!(link.link && !link.is_dir);
        assert_eq!(link.size, None);
        let (_, dos) = entry(dir, "04-08-14  03:09PM  403 readme.txt").unwrap();
        assert_eq!(dos.size, Some(403));
    }

    #[test]
    fn marks_after_the_rights_and_iso_dates_are_read() {
        let dir = Path::new("/srv");
        let read = |line| {
            let (path, stat) = entry(dir, line).unwrap();
            (text(&path), stat.is_dir, stat.link, stat.size)
        };
        let file = |name: &str| (format!("/srv/{name}"), false, false, Some(5));
        assert_eq!(
            read("-rw-r--r--+  1 me staff 5 Nov 22 2025 acl"),
            file("acl")
        );
        assert_eq!(
            read("-rw-r--r--@ 1 me staff 5 2024-01-02 10:30 a b -> c"),
            file("a b -> c")
        );
        assert_eq!(
            read("drwxr-xr-x. 2 me staff 5 Nov 22 2025 docs"),
            ("/srv/docs".into(), true, false, None)
        );
        assert_eq!(
            read("drwxr-xr-x 2 me staff 5 2024-01-02 10:30 docs"),
            ("/srv/docs".into(), true, false, None)
        );
        assert_eq!(
            read("lrwxrwxrwx 1 me staff 5 2024-01-02 10:30 www -> public"),
            ("/srv/www".into(), false, true, None)
        );
        let (_, stat) = entry(dir, "-rw-r--r-- 1 me staff 5 2024-01-02 10:30 iso").unwrap();
        assert_eq!(stat.mtime, Some(1_704_191_400));
        for bad in [
            "-rw-r--r-- 1 me staff 5 2024-13-02 10:30 no month",
            "-rw-r--r-- 1 me staff 5 2024-01-02 10:30 a\\b",
            "drwxr-xr-x 1 me staff 5 2024-01-02 10:30 ..",
            "lrwxrwxrwx 1 me staff 5 2024-01-02 10:30 a -> b -> c",
            "-rw-r--r-- 1 me Domain Users 5 2024-01-02 10:30 group",
        ] {
            assert!(entry(dir, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn list_lines_that_do_not_parse_or_escape_are_dropped() {
        let dir = Path::new("/srv");
        assert!(entry(dir, "total 12").is_none());
        assert!(entry(dir, "drwxr-xr-x 1 owner group 4096 Nov 22 2025 ..").is_none());
        assert!(entry(dir, "-rw-r--r-- 1 owner group 1 Nov 22 2025 a\\b").is_none());
        assert!(entry(dir, "lrwxrwxrwx 1 owner group 1 Nov 22 2025 a -> b -> c").is_none());
        let (path, _) = entry(dir, "-rw-r--r-- 1 owner group 1 Nov 22 2025 a -> b").unwrap();
        assert_eq!(path.file_name().unwrap(), "a -> b");
    }

    fn paced<S>(inner: S) -> Paced<S> {
        Paced {
            window: Duration::ZERO,
            ..Paced::new(inner)
        }
    }

    #[test]
    fn a_window_that_moves_enough_bytes_starts_the_next_one() {
        let mut reader = paced(&[1u8; 8192][..]);
        let mut buf = [0u8; 8192];
        assert_eq!(reader.read(&mut buf).unwrap(), 8192);
        assert_eq!(reader.moved, 0);
        assert_eq!(reader.read(&mut buf).unwrap(), 0);

        let mut writer = paced(Vec::new());
        writer.write_all(&[2u8; 4096]).unwrap();
        writer.flush().unwrap();
        let err = writer.write(b"x").unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert_eq!(writer.into_inner().len(), 4097);
    }

    #[cfg(windows)]
    #[test]
    fn windows_separators_become_slashes() {
        assert_eq!(text(Path::new("/srv\\docs")), "/srv/docs");
    }

    #[cfg(not(windows))]
    #[test]
    fn a_backslash_stays_part_of_a_name() {
        assert_eq!(
            text(Path::new("/uploads/..\\victim.txt")),
            "/uploads/..\\victim.txt"
        );
    }
}
