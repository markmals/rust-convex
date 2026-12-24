//! Black-box tests of `Client` against a fake Convex deployment on `127.0.0.1`.

mod support;

use std::time::{Duration, Instant};

use rust_convex::{
    Client, Decode, DecodeError, Error, Field, Id, ObjectDecoder, PathSegment, Request, Value,
};

use support::{
    CannedResponse, Echo, FakeServer, Probe, SearchTrips, SetTripStatus, TripSummary, Trips,
    unused_url,
};

const TOKEN: &str = "test-token-that-must-stay-secret";
const TRIP_ID: &str = "k57d3b2x9mq8f1yz";
const SUMMARY_JSON: &str = r#"{"_id":"k57d3b2x9mq8f1yz","title":"Lisbon","visits":{"$integer":"BQAAAAAAAAA="},"rating":4.5,"archived":true}"#;
const MISTYPED_SUMMARY_JSON: &str =
    r#"{"_id":"j12","title":42,"visits":{"$integer":"AQAAAAAAAAA="},"rating":1.5}"#;

/// The data of a `ConvexError` some backend throws when a limit is exceeded.
#[derive(Debug, PartialEq)]
struct LimitData {
    code: String,
    max: i64,
}

impl Decode for LimitData {
    fn decode(value: Value) -> Result<Self, DecodeError> {
        let mut object = ObjectDecoder::new(value)?;
        Ok(Self { code: object.required("code")?, max: object.required("max")? })
    }
}

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn client_for(server: &FakeServer) -> Client {
    Client::new(&server.url()).expect("the fake server's URL is a valid deployment URL")
}

fn success(value_json: &str) -> CannedResponse {
    CannedResponse::json(
        200,
        format!(r#"{{"status":"success","value":{value_json},"logLines":[]}}"#),
    )
}

/// The body every call sends: the function path, the lossless format, and one argument object.
fn expected_body(path: &str, arguments: Value) -> Value {
    object([
        ("path", text(path)),
        ("format", text("convex_encoded_json")),
        ("args", Value::Array(vec![arguments])),
    ])
}

fn search_request() -> SearchTrips {
    SearchTrips {
        trip_id: Id::new_unchecked(TRIP_ID),
        note: None,
        cursor: None,
        emoji: Field::Value(None),
        limit: 9_007_199_254_740_993,
        payload: vec![0, 159, 255],
    }
}

/// What `search_request()` encodes to: `note` left out, `cursor` and `emoji` sent as `null`.
fn search_arguments() -> Value {
    object([
        ("tripId", text(TRIP_ID)),
        ("cursor", Value::Null),
        ("emoji", Value::Null),
        ("limit", Value::Int64(9_007_199_254_740_993)),
        ("payload", Value::Bytes(vec![0, 159, 255])),
    ])
}

async fn call_probe<O: Decode>(response: CannedResponse) -> Result<O, Error> {
    let server = FakeServer::start(vec![response]);
    client_for(&server).query(&Probe::<O>::new()).await
}

/// The error a probe call fails with, after checking that it names the probe's path.
async fn probe_error(response: CannedResponse) -> Error {
    let error = call_probe::<Value>(response).await.expect_err("the call should fail");
    assert_eq!(error.function(), Probe::<Value>::PATH, "{error:?}");
    error
}

#[test]
fn client_new_rejects_urls_that_are_not_deployment_urls() {
    for url in ["ftp://x", "not a url", "https://x/?q=1", "https://x/#f", ""] {
        assert!(Client::new(url).is_err(), "{url:?} should be rejected");
    }
}

#[test]
fn deployment_url_drops_trailing_slashes_and_keeps_a_path_prefix() {
    let cases = [
        ("https://happy-otter-123.convex.cloud", "https://happy-otter-123.convex.cloud"),
        ("https://happy-otter-123.convex.cloud///", "https://happy-otter-123.convex.cloud"),
        ("http://127.0.0.1:3210/", "http://127.0.0.1:3210"),
        ("https://example.com/convex/", "https://example.com/convex"),
    ];
    for (input, expected) in cases {
        let client = Client::new(input).unwrap_or_else(|error| panic!("{input}: {error}"));
        assert_eq!(client.deployment_url(), expected, "for {input}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn query_posts_convex_encoded_arguments_to_api_query() {
    let server = FakeServer::start(vec![success(SUMMARY_JSON)]);
    client_for(&server).query(&search_request()).await.expect("the call succeeds");
    let sent = server.only_request();
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.path, "/api/query");
    assert_eq!(sent.body_value(), expected_body(SearchTrips::PATH, search_arguments()));
}

#[tokio::test(flavor = "current_thread")]
async fn present_optional_fields_are_sent_and_omitted_fields_left_out() {
    let server = FakeServer::start(vec![success(SUMMARY_JSON)]);
    let request = SearchTrips {
        note: Some("near the river".to_owned()),
        cursor: Some("page-2".to_owned()),
        emoji: Field::Omitted,
        ..search_request()
    };
    client_for(&server).query(&request).await.expect("the call succeeds");
    let arguments = object([
        ("tripId", text(TRIP_ID)),
        ("note", text("near the river")),
        ("cursor", text("page-2")),
        ("limit", Value::Int64(9_007_199_254_740_993)),
        ("payload", Value::Bytes(vec![0, 159, 255])),
    ]);
    assert_eq!(server.only_request().body_value(), expected_body(SearchTrips::PATH, arguments));
}

#[tokio::test(flavor = "current_thread")]
async fn each_kind_posts_to_its_own_endpoint() {
    let server = FakeServer::start(vec![success(SUMMARY_JSON), success("null"), success("null")]);
    let client = client_for(&server);
    let set_status =
        SetTripStatus { trip_id: Id::new_unchecked(TRIP_ID), status: "completed".to_owned() };
    client.query(&search_request()).await.expect("the query succeeds");
    client.mutation(&set_status).await.expect("the mutation succeeds");
    client.action(&Echo { value: Value::Null }).await.expect("the action succeeds");

    let requests = server.requests();
    assert!(requests.iter().all(|request| request.method == "POST"), "{requests:#?}");
    let sent: Vec<(&str, Value)> =
        requests.iter().map(|request| (request.path.as_str(), request.body_value())).collect();
    let status_arguments = object([("tripId", text(TRIP_ID)), ("status", text("completed"))]);
    assert_eq!(
        sent,
        [
            ("/api/query", expected_body(SearchTrips::PATH, search_arguments())),
            ("/api/mutation", expected_body(SetTripStatus::PATH, status_arguments)),
            ("/api/action", expected_body(Echo::PATH, object([("value", Value::Null)]))),
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn calls_send_json_and_a_user_agent_but_no_authorization_by_default() {
    let server = FakeServer::start(vec![success("null")]);
    client_for(&server).query(&Probe::<()>::new()).await.expect("the call succeeds");
    let sent = server.only_request();
    assert_eq!(sent.header("content-type"), Some("application/json"));
    let user_agent = sent.header("user-agent").expect("a User-Agent header");
    let crate_and_version = format!("rust-convex/{}", env!("CARGO_PKG_VERSION"));
    assert!(user_agent.starts_with(&crate_and_version), "User-Agent {user_agent:?}");
    assert_eq!(sent.header("authorization"), None);
}

#[tokio::test(flavor = "current_thread")]
async fn auth_token_is_sent_as_a_bearer_header_until_removed() {
    let server = FakeServer::start(vec![success("null"), success("null"), success("null")]);
    let anonymous = client_for(&server);
    let authenticated = anonymous.clone().with_auth_token(TOKEN);
    let removed = authenticated.clone().without_auth_token();
    authenticated.query(&Probe::<()>::new()).await.expect("the authenticated call succeeds");
    removed.query(&Probe::<()>::new()).await.expect("the call without a token succeeds");
    anonymous.query(&Probe::<()>::new()).await.expect("the original client's call succeeds");

    let authorization: Vec<Option<String>> = server
        .requests()
        .iter()
        .map(|request| request.header("authorization").map(str::to_owned))
        .collect();
    assert_eq!(authorization, [Some(format!("Bearer {TOKEN}")), None, None]);
}

#[tokio::test(flavor = "current_thread")]
async fn trailing_slashes_on_the_deployment_url_are_ignored() {
    let server = FakeServer::start(vec![success("null")]);
    let client = Client::new(&format!("{}//", server.url())).expect("a valid URL");
    assert_eq!(client.deployment_url(), server.url());
    client.query(&Probe::<()>::new()).await.expect("the call succeeds");
    assert_eq!(server.only_request().path, "/api/query");
}

#[tokio::test(flavor = "current_thread")]
async fn a_deployment_url_path_is_kept_as_a_prefix() {
    let server = FakeServer::start(vec![success("null")]);
    let client = Client::new(&format!("{}/prefix/", server.url())).expect("a valid URL");
    assert_eq!(client.deployment_url(), format!("{}/prefix", server.url()));
    client.query(&Probe::<()>::new()).await.expect("the call succeeds");
    assert_eq!(server.only_request().path, "/prefix/api/query");
}

#[tokio::test(flavor = "current_thread")]
async fn success_value_decodes_into_the_output_ignoring_unknown_keys() {
    let server = FakeServer::start(vec![success(SUMMARY_JSON)]);
    let summary = client_for(&server).query(&search_request()).await.expect("the call succeeds");
    let expected = TripSummary {
        id: Id::<Trips>::new_unchecked(TRIP_ID),
        title: "Lisbon".to_owned(),
        visits: 5,
        rating: 4.5,
    };
    assert_eq!(summary, expected);
}

#[tokio::test(flavor = "current_thread")]
async fn special_float_results_keep_their_bits() {
    let floats = r#"[{"$float":"AAAAAAAA+H8="},{"$float":"AAAAAAAA8H8="},{"$float":"AAAAAAAA8P8="},{"$float":"AAAAAAAAAIA="}]"#;
    let values = call_probe::<Vec<f64>>(success(floats)).await.expect("the call succeeds");
    let bits: Vec<u64> = values.iter().map(|value| value.to_bits()).collect();
    let expected = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0].map(f64::to_bits);
    assert_eq!(bits, expected);
}

#[tokio::test(flavor = "current_thread")]
async fn a_null_result_decodes_as_unit() {
    let server = FakeServer::start(vec![success("null")]);
    let request = SetTripStatus { trip_id: Id::new_unchecked(TRIP_ID), status: "done".to_owned() };
    client_for(&server).mutation(&request).await.expect("a null result is ()");
}

#[tokio::test(flavor = "current_thread")]
async fn a_null_result_decodes_as_none() {
    let none = call_probe::<Option<String>>(success("null")).await.expect("the call succeeds");
    assert_eq!(none, None);
    let some = call_probe::<Option<String>>(success(r#""x""#)).await.expect("the call succeeds");
    assert_eq!(some.as_deref(), Some("x"));
}

#[tokio::test(flavor = "current_thread")]
async fn a_dynamic_output_receives_the_lossless_value() {
    let server = FakeServer::start(vec![success(
        r#"{"blob":{"$bytes":"AP8="},"n":{"$integer":"BQAAAAAAAAA="}}"#,
    )]);
    let value = client_for(&server).action(&Echo { value: Value::Null }).await.expect("success");
    assert_eq!(value, object([("blob", Value::Bytes(vec![0, 255])), ("n", Value::Int64(5))]));
}

#[tokio::test(flavor = "current_thread")]
async fn a_convex_error_is_an_application_error_with_its_data() {
    let body = r#"{"status":"error","errorMessage":"boom","errorData":{"code":"LIMIT","max":{"$integer":"BQAAAAAAAAA="}},"logLines":[]}"#;
    let error = probe_error(CannedResponse::json(560, body)).await;
    let Error::Application(application) = &error else {
        panic!("expected an application error, got {error:?}");
    };
    assert_eq!(application.function(), Probe::<Value>::PATH);
    assert_eq!(application.message(), "boom");
    assert_eq!(application.data(), &object([("code", text("LIMIT")), ("max", Value::Int64(5))]));
    let data: LimitData = application.decode_data().expect("the data decodes as LimitData");
    assert_eq!(data, LimitData { code: "LIMIT".to_owned(), max: 5 });
    assert!(application.decode_data::<String>().is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn application_error_data_can_be_a_string() {
    let body = r#"{"status":"error","errorMessage":"refused","errorData":"just a string"}"#;
    let error = probe_error(CannedResponse::json(560, body)).await;
    let Error::Application(application) = &error else {
        panic!("expected an application error, got {error:?}");
    };
    assert_eq!(application.decode_data::<String>().expect("a string"), "just a string");
}

#[tokio::test(flavor = "current_thread")]
async fn an_error_without_data_is_a_function_error() {
    let body = r#"{"status":"error","errorMessage":"Uncaught Error: nope","logLines":[]}"#;
    for status in [560, 200] {
        let error = probe_error(CannedResponse::json(status, body)).await;
        let Error::Function { message, .. } = &error else {
            panic!("HTTP {status}: expected a function error, got {error:?}");
        };
        assert_eq!(message, "Uncaught Error: nope");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_convex_error_body_supplies_the_http_code_and_message() {
    let body = r#"{"code":"BadRequest","message":"Invalid args"}"#;
    let error = probe_error(CannedResponse::json(400, body)).await;
    let Error::Http { status, code, message, .. } = &error else {
        panic!("expected an HTTP error, got {error:?}");
    };
    assert_eq!(
        (*status, code.as_deref(), message.as_str()),
        (400, Some("BadRequest"), "Invalid args")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_plain_http_error_body_becomes_the_message() {
    let error = probe_error(CannedResponse::text(503, "deployment is paused")).await;
    let Error::Http { status, code, message, .. } = &error else {
        panic!("expected an HTTP error, got {error:?}");
    };
    assert_eq!((*status, code.as_deref(), message.as_str()), (503, None, "deployment is paused"));
}

#[tokio::test(flavor = "current_thread")]
async fn a_long_http_error_body_is_truncated_to_4_kib_on_a_character_boundary() {
    // Byte 4096 falls inside a two-byte `é`, so the longest valid prefix is 4095 bytes.
    let body = format!("a{}", "é".repeat(3000));
    let error = probe_error(CannedResponse::text(502, body.clone())).await;
    let Error::Http { status, message, .. } = &error else {
        panic!("expected an HTTP error, got {error:?}");
    };
    assert_eq!(*status, 502);
    assert!((4093..=4096).contains(&message.len()), "message is {} bytes", message.len());
    assert!(body.starts_with(message.as_str()), "the message is not a prefix of the body");
}

#[tokio::test(flavor = "current_thread")]
async fn answers_that_are_not_function_responses_are_invalid_responses() {
    let responses = [
        CannedResponse::new(200, "<html>not json</html>"),
        CannedResponse::json(200, "[]"),
        CannedResponse::json(200, r#"{"status":"pending"}"#),
        CannedResponse::json(200, r#"{"status":"success","logLines":[]}"#),
        CannedResponse::json(200, r#"{"status":"success","value":{"$foo":1}}"#),
        CannedResponse::text(560, "upstream exploded"),
    ];
    for response in responses {
        let case = format!("{response:?}");
        let error = probe_error(response).await;
        assert!(matches!(error, Error::InvalidResponse { .. }), "{case} gave {error:?}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_result_that_differs_from_the_output_is_a_decode_error_with_its_path() {
    let results = format!("[{SUMMARY_JSON},{MISTYPED_SUMMARY_JSON}]");
    let error = call_probe::<Vec<TripSummary>>(success(&results)).await.expect_err("mismatch");
    assert_eq!(error.function(), Probe::<Vec<TripSummary>>::PATH);
    let Error::Decode { source, .. } = &error else {
        panic!("expected a decode error, got {error:?}");
    };
    assert_eq!(source.path(), [PathSegment::Index(1), PathSegment::Key("title".to_owned())]);
    assert!(error.to_string().contains("[1].title"), "{error}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_call_past_its_deadline_is_a_transport_timeout() {
    let server = FakeServer::start(vec![success("null").delayed(Duration::from_secs(2))]);
    let client = client_for(&server).with_timeout(Duration::from_millis(200));
    let started = Instant::now();
    let error = client.query(&Probe::<()>::new()).await.expect_err("the deadline passes first");
    assert!(started.elapsed() < Duration::from_millis(1500), "took {:?}", started.elapsed());
    assert_eq!(error.function(), Probe::<()>::PATH);
    let Error::Transport { source, .. } = &error else {
        panic!("expected a transport error, got {error:?}");
    };
    assert!(source.is_timeout(), "{source:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_closed_port_is_a_transport_connect_error() {
    let client = Client::new(&unused_url()).expect("a valid URL");
    let error = client.query(&Probe::<()>::new()).await.expect_err("nothing is listening");
    assert_eq!(error.function(), Probe::<()>::PATH);
    let Error::Transport { source, .. } = &error else {
        panic!("expected a transport error, got {error:?}");
    };
    assert!(source.is_connect(), "{source:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn unencodable_arguments_fail_before_anything_is_sent() {
    let server = FakeServer::start(vec![success("null")]);
    let reserved = object([("$bad", Value::Null)]);
    let request = Echo { value: object([("nested", Value::Array(vec![reserved]))]) };
    let error = client_for(&server).action(&request).await.expect_err("encoding fails");
    assert_eq!(error.function(), Echo::PATH);
    let Error::Encode { source, .. } = &error else {
        panic!("expected an encode error, got {error:?}");
    };
    assert_eq!(source.key(), "$bad");
    assert_eq!(server.requests().len(), 0, "the server received a request");
}

#[tokio::test(flavor = "current_thread")]
async fn the_auth_token_never_appears_in_debug_output_or_errors() {
    let server = FakeServer::start(vec![
        CannedResponse::json(
            401,
            r#"{"code":"Unauthenticated","message":"Could not verify token"}"#,
        ),
        CannedResponse::json(560, r#"{"status":"error","errorMessage":"Uncaught Error: nope"}"#),
        CannedResponse::json(560, r#"{"status":"error","errorMessage":"no","errorData":"x"}"#),
    ]);
    let client = client_for(&server).with_auth_token(TOKEN);
    let offline = Client::new(&unused_url()).expect("a valid URL").with_auth_token(TOKEN);
    let mut errors = Vec::new();
    for _ in 0..3 {
        errors.push(client.query(&Probe::<()>::new()).await.expect_err("the call fails"));
    }
    errors.push(offline.query(&Probe::<()>::new()).await.expect_err("nothing is listening"));

    assert_eq!(
        server.requests()[0].header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert!(!format!("{client:?}").contains(TOKEN), "{client:?}");
    for error in &errors {
        assert!(!error.to_string().contains(TOKEN), "{error}");
        assert!(!format!("{error:?}").contains(TOKEN), "{error:?}");
    }
}
