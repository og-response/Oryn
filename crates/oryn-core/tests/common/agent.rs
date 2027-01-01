//! An SSH agent for the tests that have a process of their own.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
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

/// A way to the server at `port` that ends once it has passed on so many messages. A login has about
/// six before the first key. Servers hang up after some keys that they refuse, but the one of
/// OpenSSH 10.6 on macOS did not.
pub fn hang_up_after(messages: usize, port: u16) -> u16 {
    let way = TcpListener::bind("127.0.0.1:0").unwrap();
    let own = way.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut client, _) = way.accept().unwrap();
        let mut server = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (mut answers, mut back) = (server.try_clone().unwrap(), client.try_clone().unwrap());
        std::thread::spawn(move || std::io::copy(&mut answers, &mut back));
        let mut buf = [0; 4096];
        for _ in 0..messages {
            let n = client.read(&mut buf).unwrap();
            server.write_all(&buf[..n]).unwrap();
        }
        let _ = client.read(&mut buf);
        let _ = client.shutdown(Shutdown::Both);
    });
    own
}
