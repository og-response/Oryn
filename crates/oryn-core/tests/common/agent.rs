//! An SSH agent for the tests that have a process of their own.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct Agent(Child);

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn start_agent(socket: &Path) -> Agent {
    let agent = Command::new("ssh-agent")
        .arg("-D")
        .arg("-a")
        .arg(socket)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..200 {
        if socket.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Agent(agent)
}

/// A way to the server at `port` that ends once it has passed on about so many messages. A login has
/// about six before the first key, and sends each key only after the answer to the one before. Servers
/// hang up after some keys that they refuse, but the one of OpenSSH 10.6 on macOS did not.
pub fn hang_up_after(messages: usize, port: u16) -> u16 {
    let way = TcpListener::bind("127.0.0.1:0").unwrap();
    let own = way.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut client, _) = way.accept().unwrap();
        let mut server = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (mut answers, mut back) = (server.try_clone().unwrap(), client.try_clone().unwrap());
        let answered = Arc::new(AtomicBool::new(true));
        let answers_now = answered.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = answers.read(&mut buf) {
                answers_now.store(true, Ordering::SeqCst);
                if back.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        });
        // So small that long messages come in parts, as they may in a network. What comes without an
        // answer in between counts as one message. That is near enough for a login, where each side
        // waits for the other: two messages in a row count once, and one would count twice if the
        // server said something between its parts.
        let mut buf = [0; 300];
        let mut passed = 0;
        while let Ok(n @ 1..) = client.read(&mut buf) {
            passed += usize::from(answered.swap(false, Ordering::SeqCst));
            if passed > messages {
                break;
            }
            server.write_all(&buf[..n]).unwrap();
        }
        let _ = client.shutdown(Shutdown::Both);
    });
    own
}
