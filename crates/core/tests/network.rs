//! Proxy-aware HTTP client, unreachable wording and proxy credential redaction.

use translator_core::engine::{direct_client, is_local_url, redact_proxy, unreachable_message, Route};
use translator_core::{http_client, map_reqwest_error, EngineError};
use wiremock::matchers::{header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn manual_proxy_receives_absolute_form_requests() {
    let proxy = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x"))
        .respond_with(ResponseTemplate::new(200).set_body_string("via proxy"))
        .mount(&proxy)
        .await;
    let client = http_client(Some(&proxy.uri())).unwrap();
    let body = client.get("http://example.invalid/x").send().await.unwrap().text().await.unwrap();
    assert_eq!(body, "via proxy");
    let reqs = proxy.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 1);
    // Origin-form would show up as `localhost`: the proxy saw the full target URL.
    assert_eq!(reqs[0].url.as_str(), "http://example.invalid/x");
}

#[tokio::test]
async fn manual_proxy_credentials_are_sent_as_proxy_authorization() {
    let proxy = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header_exists("proxy-authorization"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&proxy)
        .await;
    let url = proxy.uri().replace("http://", "http://user:s3cret@");
    let client = http_client(Some(&url)).unwrap();
    let status = client.get("http://example.invalid/x").send().await.unwrap().status();
    assert_eq!(status, 200);
}

#[test]
fn no_proxy_builds() {
    assert!(http_client(None).is_ok());
}

/// A one-shot SOCKS5 proxy (no auth, CONNECT only) that answers the tunnelled HTTP request
/// itself. Returns its URL and a channel with the `ip:port` the client asked to reach.
fn socks5_stub() -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("socks5://{}", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = [0u8; 512];
        s.read_exact(&mut buf[..2]).unwrap();
        let n = buf[1] as usize;
        s.read_exact(&mut buf[..n]).unwrap();
        s.write_all(&[5, 0]).unwrap();
        s.read_exact(&mut buf[..4]).unwrap();
        assert_eq!(buf[..4], [5, 1, 0, 1], "CONNECT to an IPv4 address");
        let mut addr = [0u8; 6];
        s.read_exact(&mut addr).unwrap();
        let port = u16::from_be_bytes([addr[4], addr[5]]);
        tx.send(format!("{}.{}.{}.{}:{port}", addr[0], addr[1], addr[2], addr[3])).unwrap();
        s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        let mut req = Vec::new();
        while !req.ends_with(b"\r\n\r\n") {
            let n = s.read(&mut buf).unwrap();
            assert!(n > 0, "connection closed before the request ended");
            req.extend_from_slice(&buf[..n]);
        }
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nvia socks").unwrap();
    });
    (url, rx)
}

#[tokio::test]
async fn socks5_proxy_tunnels_requests() {
    let (url, target) = socks5_stub();
    let client = http_client(Some(&url)).unwrap();
    let body = client.get("http://10.255.255.1:81/x").send().await.unwrap().text().await.unwrap();
    assert_eq!(body, "via socks");
    assert_eq!(target.recv().unwrap(), "10.255.255.1:81");
}

#[test]
fn unparseable_proxy_is_refused_without_leaking_the_password() {
    // Unencoded `/`, `#` or `?` in a password break URL parsing; the error must not echo it.
    for (url, password) in [
        ("http://user:s3cret@[bad", "s3cret"),
        ("http://user:pa/ss@host:1", "pa/ss"),
        ("http://user:p#ss@host:1", "p#ss"),
        ("http://user:p?ss@host:1", "p?ss"),
    ] {
        let e = http_client(Some(url)).unwrap_err();
        assert!(e.starts_with("Proxy is not a valid URL"), "{e}");
        assert!(!e.contains(password), "{url}: {e}");
    }
}

#[tokio::test]
async fn loopback_targets_bypass_a_manual_proxy() {
    let proxy = MockServer::start().await;
    let local = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x"))
        .respond_with(ResponseTemplate::new(200).set_body_string("direct"))
        .mount(&local)
        .await;
    let client = http_client(Some(&proxy.uri())).unwrap();
    let port = local.address().port();
    for target in [format!("http://127.0.0.1:{port}/x"), format!("http://localhost:{port}/x")] {
        let body = client.get(&target).send().await.unwrap().text().await.unwrap();
        assert_eq!(body, "direct", "{target}");
    }
    // Nothing listens on [::1]:9; a proxied request would reach the proxy mock instead.
    let _ = client.get("http://[::1]:9/x").send().await;
    assert!(proxy.received_requests().await.unwrap().is_empty());
}

#[test]
fn redact_proxy_hides_only_the_password() {
    assert_eq!(redact_proxy("http://user:s3cret@host:8080"), "http://user:***@host:8080");
    assert_eq!(redact_proxy("socks5://u:p@w:d@10.0.0.1:1080/"), "socks5://u:***@10.0.0.1:1080/");
    assert_eq!(redact_proxy("http://user@host:8080"), "http://user@host:8080");
    assert_eq!(redact_proxy("http://host:8080"), "http://host:8080");
    // Unencoded `/`, `#` or `?` in a password: everything up to the last `@` is userinfo.
    assert_eq!(redact_proxy("http://user:pa/ss@host:1"), "http://user:***@host:1");
    assert_eq!(redact_proxy("http://user:p#ss@host:1"), "http://user:***@host:1");
    assert_eq!(redact_proxy("http://user:p?ss@host:1"), "http://user:***@host:1");
    assert_eq!(redact_proxy("http://user:p@ss@host:1"), "http://user:***@host:1");
    assert_eq!(redact_proxy("user:s3cret@host:8080"), "user:***@host:8080");
    assert_eq!(redact_proxy("http://[bad:s3cret@x"), "http://[bad:***@x");
}

#[test]
fn is_local_url_matches_loopback_hosts_only() {
    for u in [
        "http://localhost:11434/v1",
        "http://127.0.0.1:9",
        "http://[::1]:8080/v1",
        "http://LOCALHOST/v1",
        // All of 127.0.0.0/8 is loopback.
        "http://127.0.0.2:11434/v1",
        "http://127.255.255.254/v1",
        "http://127.1.2.3:8080",
    ] {
        assert!(is_local_url(u), "{u}");
    }
    for u in [
        "https://translate.googleapis.com",
        "https://api.deepseek.com/v1",
        "http://localhost.example.com",
        "http://127.0.0.1.example.com",
        "http://128.0.0.1",
        "http://192.168.1.5:8080",
        "http://[::2]:8080",
        "not a url",
    ] {
        assert!(!is_local_url(u), "{u}");
    }
}

#[test]
fn unreachable_message_by_host() {
    assert_eq!(
        unreachable_message("http://localhost:11434/v1"),
        "Can't reach http://localhost:11434/v1 — is the server running?"
    );
    assert_eq!(
        unreachable_message("https://translate.googleapis.com"),
        "Can't reach https://translate.googleapis.com — check your internet connection or proxy (Settings › Network)"
    );
}

#[tokio::test]
async fn unreachable_wording_cloud_vs_local() {
    // No proxy at all, so HTTP_PROXY and friends in the environment cannot change the error.
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let e = client.get("http://127.0.0.1:9").send().await.unwrap_err();
    let local = map_reqwest_error("Local", "http://127.0.0.1:9", &e);
    assert_eq!(local, EngineError::Unreachable("http://127.0.0.1:9".into()));
    assert_eq!(local.to_string(), "Can't reach http://127.0.0.1:9 — is the server running?");
    // The same connect failure reported for a cloud engine's base URL.
    let cloud = map_reqwest_error("Google Translate", "https://translate.googleapis.com", &e);
    assert_eq!(
        cloud.to_string(),
        "Can't reach https://translate.googleapis.com — check your internet connection or proxy (Settings › Network)"
    );
}

#[tokio::test]
async fn proxy_credentials_never_appear_in_engine_errors() {
    // Nothing listens on port 9: the proxy itself is unreachable.
    let client = http_client(Some("http://user:s3cret@127.0.0.1:9")).unwrap();
    let e = client.get("http://example.invalid/x").send().await.unwrap_err();
    let mapped = map_reqwest_error("Google Translate", "https://translate.googleapis.com", &e);
    assert!(matches!(mapped, EngineError::Unreachable(_)), "{mapped:?}");
    assert!(!mapped.to_string().contains("s3cret"), "{mapped}");
    assert!(!format!("{mapped:?}").contains("s3cret"), "{mapped:?}");
}

#[test]
fn local_servers_are_always_direct_and_cloud_engines_follow_the_proxy_setting() {
    for local in ["http://localhost:11434/v1", "http://127.0.0.1:1234/v1", "http://127.0.0.2:8080/v1", "http://[::1]:8080/v1"] {
        assert_eq!(Route::for_engine(local, None), Route::Direct, "{local}");
        assert_eq!(Route::for_engine(local, Some("http://proxy:8080")), Route::Direct, "{local}");
    }
    let cloud = "https://translate.googleapis.com";
    assert_eq!(Route::for_engine(cloud, None), Route::System);
    assert_eq!(Route::for_engine(cloud, Some("socks5://127.0.0.1:1080")), Route::Manual("socks5://127.0.0.1:1080".into()));
}

#[test]
fn every_route_builds_a_client() {
    assert!(Route::Direct.client().is_ok());
    assert!(Route::System.client().is_ok());
    assert!(Route::Manual("http://127.0.0.1:8080".into()).client().is_ok());
    let e = Route::Manual("http://user:s3cret@[bad".into()).client().unwrap_err();
    assert!(e.starts_with("Proxy is not a valid URL"), "{e}");
}

#[tokio::test]
async fn the_direct_client_reaches_local_servers_without_any_proxy() {
    let local = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x"))
        .respond_with(ResponseTemplate::new(200).set_body_string("direct"))
        .mount(&local)
        .await;
    let port = local.address().port();
    let body = direct_client().get(format!("http://127.0.0.1:{port}/x")).send().await.unwrap().text().await.unwrap();
    assert_eq!(body, "direct");
}
