//! Bounded loopback callback for the browser. Runs on a blocking worker.
//! Both accepting and reading a partial request observe the same deadline.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(25);
const MAX_REQUEST: usize = 8192;

pub(super) fn wait(
    listener: TcpListener,
    state: &str,
    issuer: &str,
    timeout: Duration,
    cancelled: impl Fn() -> bool,
) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    let check = || {
        if cancelled() {
            Err(super::CANCELLED.to_string())
        } else if Instant::now() >= deadline {
            Err("等待 Context7 授权超时，请重试。".to_string())
        } else {
            Ok(())
        }
    };
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    loop {
        check()?;
        match listener.accept() {
            Ok((mut stream, _)) => {
                let Some(line) = request_line(&mut stream, check)? else {
                    continue;
                };
                let Some(result) = parse(&line, state, issuer) else {
                    reply(&mut stream, "404 Not Found", "未找到授权回调。");
                    continue;
                };
                if result.is_ok() {
                    reply(
                        &mut stream,
                        "200 OK",
                        "已收到授权请求，请返回 Minds 查看安装结果。",
                    );
                } else {
                    reply(
                        &mut stream,
                        "400 Bad Request",
                        "授权未完成，请返回 Minds 重试。",
                    );
                }
                check()?;
                return result;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(POLL),
            Err(e) => return Err(format!("无法接收授权回调：{e}")),
        }
    }
}

fn request_line(
    stream: &mut TcpStream,
    check: impl Fn() -> Result<(), String>,
) -> Result<Option<String>, String> {
    stream.set_nonblocking(true).map_err(|e| e.to_string())?;
    let mut buf = [0u8; MAX_REQUEST];
    let mut used = 0;
    let until = Instant::now() + Duration::from_secs(2);
    while used < buf.len() && Instant::now() < until {
        check()?;
        match stream.read(&mut buf[used..]) {
            Ok(0) => break,
            Ok(n) => {
                used += n;
                if let Some(end) = buf[..used].iter().position(|b| *b == b'\n') {
                    return Ok(std::str::from_utf8(&buf[..end]).ok().map(str::to_owned));
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(POLL),
            Err(_) => break,
        }
    }
    Ok(None)
}

fn reply(stream: &mut TcpStream, status: &str, message: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{message}"
    );
}

// Ignore unrelated requests such as /favicon.ico. Parse just the request
// target, never the HTTP version or headers as part of state/code.
fn parse(line: &str, state: &str, issuer: &str) -> Option<Result<String, String>> {
    let mut parts = line.split_ascii_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let target = parts.next()?;
    if target.split('?').next()? != "/callback" {
        return None;
    }
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    let mut params = std::collections::HashMap::new();
    for (k, v) in url.query_pairs() {
        if params.insert(k, v).is_some() {
            return Some(Err("授权回调参数重复，请重试。".into()));
        }
    }
    if params.get("state").is_none_or(|v| v != state)
        || params.get("iss").is_some_and(|v| v != issuer)
    {
        return Some(Err("授权回调与本次请求不匹配，请重试。".into()));
    }
    if let Some(error) = params.get("error") {
        return Some(Err(if error == "access_denied" {
            "已拒绝 Context7 授权，可重新安装。".into()
        } else {
            "Context7 授权失败，请重试。".into()
        }));
    }
    Some(
        params
            .remove("code")
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.into_owned())
            .ok_or_else(|| "授权回调缺少授权码，请重试。".into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_validates_origin_state_and_decodes_the_code() {
        let parse = |q| {
            super::parse(&format!("GET /callback?{q} HTTP/1.1\r"), "ok", "issuer")
                .expect("callback")
        };
        assert_eq!(parse("state=ok&code=a%2Bb%3D"), Ok("a+b=".into()));
        assert!(parse("state=ok&code=x&iss=other").is_err());
        assert!(parse("code=x&state=other").is_err());
        assert!(parse("code=x&state=ok&state=other").is_err());
        assert!(
            parse("state=ok&error=access_denied")
                .expect_err("denied")
                .contains("拒绝")
        );
        assert!(parse("state=ok&code=").is_err());
    }

    #[test]
    fn no_callback_or_stalled_connection_times_out() {
        for stalled in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
            let _client = stalled.then(|| {
                TcpStream::connect(listener.local_addr().expect("addr")).expect("connect")
            });
            let error =
                wait(listener, "", "", Duration::from_millis(50), || false).expect_err("timeout");
            assert!(error.contains("超时"));
        }
    }

    #[test]
    fn cancel_interrupts_partial_reads_and_releases_the_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let addr = listener.local_addr().expect("addr");
        let mut client = TcpStream::connect(addr).expect("connect");
        client.write_all(b"GET /callback?").expect("write");
        let calls = std::cell::Cell::new(0);
        let error = wait(listener, "", "", Duration::from_secs(1), || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        })
        .expect_err("cancelled");
        assert_eq!(error, super::super::CANCELLED);
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_err());
    }

    #[test]
    fn unrelated_connection_does_not_steal_the_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let addr = listener.local_addr().expect("addr");
        let mut other = TcpStream::connect(addr).expect("connect");
        other
            .write_all(b"GET /favicon.ico HTTP/1.1\r\n\r\n")
            .expect("write");
        let mut client = TcpStream::connect(addr).expect("connect");
        client
            .write_all(b"GET /callback?code=123&state=ok HTTP/1.1\r\n\r\n")
            .expect("write");
        assert_eq!(
            wait(listener, "ok", "", Duration::from_secs(1), || false),
            Ok("123".into())
        );
    }
}
