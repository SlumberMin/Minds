use std::io::Write;
use std::net::TcpStream;

use super::super::mock_http::MockHttp;
use super::*;

#[test]
fn register_callback_and_exchange_use_the_same_redirect_and_proof() {
    let mock = MockHttp::new();
    let base = Url::parse(&mock.url()).expect("url");
    let endpoints = Endpoints {
        auth: base.join("/authorize").expect("auth"),
        token: base.join("/token").expect("token"),
        register: base.join("/register").expect("register"),
        issuer: "test-issuer".into(),
    };
    let server = std::thread::spawn(move || {
        let (mut stream, headers, body) = mock.request();
        assert!(headers.starts_with("post /register "));
        let data: Value = serde_json::from_slice(&body).expect("registration");
        let redirect = data["redirect_uris"][0].as_str().expect("redirect");
        assert_eq!(data["token_endpoint_auth_method"], "none");
        reply(&mut stream, json!({"client_id":"test-client"}));
        let (mut stream, headers, body) = mock.request();
        assert!(headers.starts_with("post /token "));
        let form = std::str::from_utf8(&body).expect("form");
        let request = Url::parse(&format!("http://localhost/?{form}")).expect("query");
        let params = request
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(params["client_id"], "test-client");
        assert_eq!(params["redirect_uri"], redirect);
        assert_eq!(params["code"], "c+1");
        assert_eq!(params["code_verifier"], "proof");
        reply(&mut stream, json!({"access_token":"test-token"}));
    });

    let run = async {
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("client");
        let (signal, _receiver) = channel(1);
        grant(
            &http,
            endpoints,
            "proof".into(),
            "challenge".into(),
            signal,
            |url| {
                let request = Url::parse(url).expect("authorization request");
                let params = request
                    .query_pairs()
                    .collect::<std::collections::HashMap<_, _>>();
                assert_eq!(params["client_id"], "test-client");
                assert_eq!(params["code_challenge"], "challenge");
                assert_eq!(params["code_challenge_method"], "S256");
                assert!(!url.contains("proof"));
                let redirect = Url::parse(&params["redirect_uri"]).expect("callback url");
                assert_eq!(redirect.host_str(), Some("127.0.0.1"));
                let mut browser = TcpStream::connect(("127.0.0.1", redirect.port().expect("port")))
                    .expect("loopback");
                write!(
                    browser,
                    "GET {}?code=c%2B1&iss=test-issuer&state={} HTTP/1.1\r\n\r\n",
                    redirect.path(),
                    params["state"]
                )
                .expect("callback");
                Ok(())
            },
        )
        .await
    };
    assert_eq!(tauri::async_runtime::block_on(run), Ok("test-token".into()));
    server.join().expect("mock server");
}

fn reply(stream: &mut TcpStream, data: Value) {
    let body = data.to_string();
    write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).expect("response");
}
