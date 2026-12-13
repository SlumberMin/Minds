//! Deliberately loopback-only, with bounded accepts and reads for test failures.

use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

pub(super) struct MockHttp(TcpListener);

impl MockHttp {
    pub(super) fn new() -> Self {
        let socket = TcpListener::bind("127.0.0.1:0").expect("loopback");
        socket.set_nonblocking(true).expect("nonblocking");
        Self(socket)
    }

    pub(super) fn url(&self) -> String {
        format!("http://{}", self.0.local_addr().expect("addr"))
    }

    pub(super) fn request(&self) -> (TcpStream, String, Vec<u8>) {
        let deadline = Instant::now() + Duration::from_secs(4);
        let stream = loop {
            match self.0.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("waiting for test request: {e}"),
            }
        };
        stream.set_nonblocking(false).expect("blocking");
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("timeout");
        let mut reader = BufReader::new(&stream);
        let mut headers = String::new();
        loop {
            let n = reader.read_line(&mut headers).expect("read headers");
            assert!(n > 0);
            if n == 2 {
                break;
            }
        }
        let headers = headers.to_ascii_lowercase();
        let size: usize = headers
            .lines()
            .find_map(|s| s.strip_prefix("content-length: "))
            .expect("length")
            .parse()
            .expect("number");
        let mut body = vec![0; size];
        reader.read_exact(&mut body).expect("read body");
        (stream, headers, body)
    }
}
