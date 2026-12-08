//! Error messages for requests to an API URL that carries credentials must
//! not print them: reqwest quotes the full request URL in its errors, and
//! the retry middleware wraps those errors again.
//!
//! Its own test binary, because it calls `set_transport_options` (a
//! process-global `OnceLock`) to keep the retried case to one quick retry.

use waldur_cli::http::{call_one, set_transport_options};

/// A local port nothing listens on, so every request fails to connect.
fn closed_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn assert_redacted(err: &anyhow::Error, port: u16) {
    let message = format!("{err:#}");
    for secret in ["alice", "pa/ss", "pa%2Fss", "s3cret"] {
        assert!(!message.contains(secret), "leaked {secret:?}: {message}");
    }
    assert!(message.contains(&format!("127.0.0.1:{port}")), "{message}");
}

#[tokio::test]
async fn unretried_request_error_hides_url_credentials() {
    set_transport_options(Some(5), Some(1));
    let port = closed_port();
    let base_url = format!("http://alice:s3cret@127.0.0.1:{port}");
    let err = call_one(
        &base_url,
        None,
        reqwest::Method::POST,
        "/api/x/",
        Some("{}"),
    )
    .await
    .unwrap_err();
    assert_redacted(&err, port);
}

#[tokio::test]
async fn retried_request_error_hides_url_credentials() {
    set_transport_options(Some(5), Some(1));
    let port = closed_port();
    let base_url = format!("http://alice:pa%2Fss@127.0.0.1:{port}");
    let err = call_one(&base_url, None, reqwest::Method::GET, "/api/x/", None)
        .await
        .unwrap_err();
    assert_redacted(&err, port);
}

#[tokio::test]
async fn pagination_error_hides_url_credentials() {
    set_transport_options(Some(5), Some(1));
    let port = closed_port();
    let base_url = format!("http://alice:s3cret@127.0.0.1:{port}");
    let err = waldur_cli::pagination::fetch_all(&base_url, None, "/api/x/", &[], Some(1))
        .await
        .unwrap_err();
    assert_redacted(&err, port);
}
