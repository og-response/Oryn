use anyhow::{Context, Result};
use oryn_words::tr;
use std::fmt;
use std::io::{Error, ErrorKind};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const IO_TIMEOUT: Duration = Duration::from_secs(30);

pub fn io_timeout() -> Duration {
    #[cfg(feature = "test-support")]
    if let Some(short) = super::ftp::test_support::timeout() {
        return short;
    }
    IO_TIMEOUT
}

/// Nobody waits for the connection any more.
#[derive(Debug)]
pub struct GivenUp;

impl fmt::Display for GivenUp {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(tr!("Nobody waits for the connection any more"))
    }
}

impl std::error::Error for GivenUp {}

/// An error when nobody waits for the connection any more. Asked before each step.
pub fn go_on(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        return Err(GivenUp.into());
    }
    Ok(())
}

pub fn open(addr: SocketAddr, timeout: Duration) -> std::io::Result<TcpStream> {
    let socket = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    Ok(socket)
}

/// A name may have several addresses, and one of them may be dead, such as the IPv6 one in a
/// network that has only IPv4. Each is tried in turn, with a time limit of its own.
pub fn connect(host: &str, port: u16) -> Result<TcpStream> {
    // An IPv6 address may come in brackets, as in a URL.
    let bare = host.trim_matches(['[', ']']);
    let addr = match bare.contains(':') {
        true => format!("[{bare}]:{port}"),
        false => format!("{bare}:{port}"),
    };
    let found = (bare, port)
        .to_socket_addrs()
        .with_context(|| tr!("Failed to resolve address {address}", address = addr))?;
    first_to_answer(found).with_context(|| tr!("Failed to connect to {address}", address = addr))
}

fn first_to_answer(addrs: impl Iterator<Item = SocketAddr>) -> std::io::Result<TcpStream> {
    let mut failed = Error::new(ErrorKind::NotFound, tr!("The name has no address"));
    for addr in addrs {
        match open(addr, io_timeout()) {
            Ok(socket) => return Ok(socket),
            Err(error) => failed = error,
        }
    }
    Err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn an_ipv6_address_is_reached_with_and_without_brackets() {
        let Ok(live) = TcpListener::bind("[::1]:0") else {
            return eprintln!("skipped: this machine has no IPv6");
        };
        let port = live.local_addr().unwrap().port();
        for host in ["::1", "[::1]"] {
            assert!(connect(host, port).unwrap().peer_addr().unwrap().is_ipv6());
        }
        drop(live);
        let error = connect("::1", port).unwrap_err().to_string();
        assert!(error.contains(&format!("[::1]:{port}")), "{error}");
    }

    #[test]
    fn a_dead_address_does_not_hide_the_next_one() {
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = closed.local_addr().unwrap();
        drop(closed);
        let live = TcpListener::bind("127.0.0.1:0").unwrap();
        let good = live.local_addr().unwrap();

        let socket = first_to_answer([dead, good].into_iter()).unwrap();
        assert_eq!(socket.peer_addr().unwrap(), good);
        assert!(socket.read_timeout().unwrap().is_some());

        let refused = first_to_answer([dead].into_iter()).unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::ConnectionRefused);
        let none = first_to_answer(std::iter::empty()).unwrap_err();
        assert_eq!(none.kind(), ErrorKind::NotFound);
    }
}
