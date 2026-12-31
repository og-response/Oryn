use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct Relay {
    pub port: u16,
    held: Arc<AtomicBool>,
}

impl Relay {
    pub fn to(server: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let held = Arc::new(AtomicBool::new(false));
        let holds = Arc::clone(&held);
        std::thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            let mut server = TcpStream::connect(("127.0.0.1", server)).unwrap();
            let (mut asks, mut to) = (client.try_clone().unwrap(), server.try_clone().unwrap());
            std::thread::spawn(move || std::io::copy(&mut asks, &mut to));
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = server.read(&mut buf) {
                while holds.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                if client.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        });
        Self { port, held }
    }

    pub fn answer_late<T>(&self, call: impl FnOnce() -> T) -> T {
        self.held.store(true, Ordering::SeqCst);
        let answer = call();
        self.held.store(false, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        answer
    }
}
