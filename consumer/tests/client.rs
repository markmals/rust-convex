//! The packaged client calling a fake deployment with generated requests.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};

use rust_convex::{Client, Error, Id, Value};
use rust_convex_consumer::convex_api::{channels, messages, tables};

/// Answers one request with `status` and `body`, returning the request's first line and body.
fn serve_once(status: u16, body: &'static str) -> (String, JoinHandle<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("a connection");
        let mut reader = BufReader::new(stream);
        let mut request_line = String::new();
        reader.read_line(&mut request_line).expect("a request line");
        let mut length = 0;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).expect("a header");
            if header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().expect("a length");
            }
        }
        let mut request_body = vec![0; length];
        reader.read_exact(&mut request_body).expect("the body");
        let response = format!(
            "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        reader.get_mut().write_all(response.as_bytes()).expect("a response");
        (request_line.trim().to_owned(), String::from_utf8(request_body).expect("UTF-8"))
    });
    (url, handle)
}

#[tokio::test(flavor = "current_thread")]
async fn a_mutation_returns_its_typed_output() {
    let (url, server) = serve_once(200, r#"{"status": "success", "value": "c9", "logLines": []}"#);
    let client = Client::new(&url).expect("a client").with_auth_token("token");
    let id: Id<tables::Channels> =
        client.mutation(&channels::Create { name: "general".to_owned() }).await.expect("created");
    assert_eq!(id.as_str(), "c9");
    let (request_line, body) = server.join().expect("the server");
    assert_eq!(request_line, "POST /api/mutation HTTP/1.1");
    assert_eq!(
        Value::from_json(&body),
        Value::from_json(
            r#"{"path": "channels:create", "format": "convex_encoded_json", "args": [{"name": "general"}]}"#
        )
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_query_decodes_documents() {
    let body = r#"{"status": "success", "value": [{"_creationTime": 1, "_id": "m1", "author": {"kind": "system", "reason": "welcome"}, "body": "Welcome", "channelId": "c1", "committedAt": {"$integer": "AgAAAAAAAAA="}, "editedAt": null}]}"#;
    let (url, server) = serve_once(200, body);
    let client = Client::new(&url).expect("a client");
    let page = client
        .query(&messages::List { channel_id: Id::new_unchecked("c1") })
        .await
        .expect("listed");
    assert_eq!(page.len(), 1);
    assert_eq!((page[0].body.as_str(), page[0].committed_at), ("Welcome", 2));
    server.join().expect("the server");
}

#[tokio::test(flavor = "current_thread")]
async fn a_convex_error_keeps_its_data() {
    let body = r#"{"status": "error", "errorMessage": "Uncaught ConvexError: full", "errorData": {"limit": {"$integer": "AwAAAAAAAAA="}}}"#;
    let (url, server) = serve_once(560, body);
    let client = Client::new(&url).expect("a client");
    let error =
        client.mutation(&channels::Create { name: "x".to_owned() }).await.expect_err("refused");
    match error {
        Error::Application(error) => {
            assert_eq!(error.function(), "channels:create");
            let Value::Object(data) = error.data() else { panic!("object data") };
            assert_eq!(data["limit"], Value::Int64(3));
        }
        other => panic!("expected an application error, got {other:?}"),
    }
    server.join().expect("the server");
}
