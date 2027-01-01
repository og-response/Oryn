use std::io::{Error, ErrorKind};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use oryn_words::{later, translated};
use ssh2::ErrorCode;
use suppaftp::FtpError;

const GONE: &str = later!(
    "The server did not answer in time, so Oryn closed the connection. Connect to it again."
);
const SSH_SOCKET_GONE: ErrorCode = ErrorCode::Session(-13);
const SSH_TIMED_OUT: ErrorCode = ErrorCode::Session(-9);
const SSH_WOULD_BLOCK: ErrorCode = ErrorCode::Session(-37);

pub trait Failure: Sized {
    fn leaves_an_answer_due(&self) -> bool;
    fn gone() -> Self;
}

impl Failure for Error {
    fn leaves_an_answer_due(&self) -> bool {
        matches!(self.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock)
    }

    fn gone() -> Self {
        Error::new(ErrorKind::NotConnected, translated(GONE))
    }
}

impl Failure for ssh2::Error {
    fn leaves_an_answer_due(&self) -> bool {
        matches!(self.code(), SSH_TIMED_OUT | SSH_WOULD_BLOCK)
    }

    fn gone() -> Self {
        ssh2::Error::new(SSH_SOCKET_GONE, translated(GONE))
    }
}

impl Failure for FtpError {
    fn leaves_an_answer_due(&self) -> bool {
        match self {
            FtpError::ConnectionError(error) => error.leaves_an_answer_due(),
            FtpError::BadResponse => true,
            _ => false,
        }
    }

    fn gone() -> Self {
        FtpError::ConnectionError(Error::gone())
    }
}

impl Failure for anyhow::Error {
    fn leaves_an_answer_due(&self) -> bool {
        self.chain().any(|cause| {
            let io = cause.downcast_ref::<Error>();
            let ftp = cause.downcast_ref::<FtpError>();
            io.is_some_and(Failure::leaves_an_answer_due)
                || ftp.is_some_and(Failure::leaves_an_answer_due)
        })
    }

    fn gone() -> Self {
        Error::gone().into()
    }
}

#[derive(Clone)]
pub struct Line(Arc<Shared>);

struct Shared {
    socket: TcpStream,
    cut: AtomicBool,
}

impl Line {
    pub fn new(socket: &TcpStream) -> std::io::Result<Self> {
        Ok(Self(Arc::new(Shared {
            socket: socket.try_clone()?,
            cut: AtomicBool::new(false),
        })))
    }

    pub fn run<T, E: Failure>(&self, call: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        if self.0.cut.load(Ordering::Acquire) {
            return Err(E::gone());
        }
        call().inspect_err(|error| {
            if error.leaves_an_answer_due() {
                self.cut();
            }
        })
    }

    fn cut(&self) {
        self.0.cut.store(true, Ordering::Release);
        let _ = self.0.socket.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;

    fn pair() -> (Line, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (Line::new(&socket).unwrap(), listener.accept().unwrap().0)
    }

    fn cuts<E: Failure + std::fmt::Display>(error: E) -> bool {
        let (line, mut server) = pair();
        assert!(line.run(|| Err::<(), E>(error)).is_err());
        match line.run(|| Ok::<_, E>(())) {
            Ok(()) => false,
            Err(gone) => {
                assert!(gone.to_string().contains(GONE), "{gone}");
                assert_eq!(server.read(&mut [0]).unwrap(), 0);
                true
            }
        }
    }

    #[test]
    fn an_answer_that_is_still_due_closes_the_connection() {
        let late = || Error::from(ErrorKind::TimedOut);
        assert!(cuts(late()));
        assert!(cuts(Error::from(ErrorKind::WouldBlock)));
        assert!(cuts(ssh2::Error::new(SSH_TIMED_OUT, "late")));
        assert!(cuts(ssh2::Error::new(SSH_WOULD_BLOCK, "late")));
        assert!(cuts(FtpError::ConnectionError(late())));
        assert!(cuts(FtpError::BadResponse));
        assert!(cuts(anyhow::Error::from(late()).context("listing")));
        let ftp = anyhow::Error::from(FtpError::ConnectionError(late()));
        assert!(cuts(ftp.context("listing")));
    }

    #[test]
    fn an_answer_that_says_no_keeps_the_connection() {
        assert!(!cuts(Error::from(ErrorKind::NotFound)));
        assert!(!cuts(ssh2::Error::new(ErrorCode::SFTP(2), "no file")));
        assert!(!cuts(FtpError::DataConnectionAlreadyOpen));
        assert!(!cuts(anyhow::anyhow!("no file")));
    }
}
