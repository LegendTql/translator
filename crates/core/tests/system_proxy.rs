//! The system proxy is read when a client is built, so a proxy switched on after launch only reaches
//! clients built after it (the app builds one per translation job). Local servers never use it.
//!
//! On Windows the system proxy is the registry setting; everywhere it includes the proxy environment
//! variables, which this test sets. They are process-wide, so this file holds a single test.

use translator_core::engine::{direct_client, Route};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn a_proxy_turned_on_later_reaches_new_clients_only_and_never_the_direct_one() {
    let proxy = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("via proxy"))
        .mount(&proxy)
        .await;
    let vars = ["http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY", "no_proxy", "NO_PROXY"];
    for v in vars {
        std::env::remove_var(v);
    }
    // Built while no proxy is configured.
    let before = Route::System.client().unwrap();

    // The proxy tool switches the system proxy on.
    std::env::set_var("http_proxy", proxy.uri());
    std::env::set_var("HTTP_PROXY", proxy.uri());
    let after = Route::System.client().unwrap();
    let direct = direct_client();

    let target = "http://example.invalid/x";
    assert!(before.get(target).send().await.is_err(), "a client built earlier goes direct");
    assert!(direct.get(target).send().await.is_err(), "the direct client ignores the proxy");
    assert_eq!(proxy.received_requests().await.unwrap().len(), 0);
    let body = after.get(target).send().await.unwrap().text().await.unwrap();
    assert_eq!(body, "via proxy", "a client built after the switch uses it");
    assert_eq!(proxy.received_requests().await.unwrap().len(), 1);

    for v in vars {
        std::env::remove_var(v);
    }
}
