//! rust-convex's public contract, checked from outside the package against the published files.
//! A change that breaks one of these tests breaks downstream code: it needs a major version.

use std::error::Error as StdError;
use std::fmt::Debug;

use rust_convex::{
    ActionRequest, ApplicationError, Client, ClientBuildError, Decode, DecodeError, Encode,
    EncodeError, Error, Field, Id, MutationRequest, PathSegment, QueryRequest, Request, Table,
    TransportError, Value, ValueKind,
};
use rust_convex_consumer::convex_api::{actions, channels, messages, tables, types};

fn shareable<T: Send + Sync + Unpin + 'static>() {}
fn debuggable<T: Debug>() {}

#[test]
fn types_keep_their_auto_traits() {
    shareable::<Client>();
    shareable::<Error>();
    shareable::<ApplicationError>();
    shareable::<TransportError>();
    shareable::<ClientBuildError>();
    shareable::<DecodeError>();
    shareable::<EncodeError>();
    shareable::<Value>();
    shareable::<Id<tables::Channels>>();
    shareable::<Field<Option<String>>>();
    shareable::<messages::Send>();
    debuggable::<Client>();
    debuggable::<Id<tables::Channels>>();
}

#[test]
fn errors_box_as_send_sync_errors() {
    let error = Client::new("ftp://deployment").expect_err("only http and https are deployments");
    assert_eq!(error.to_string(), "invalid deployment URL: the scheme must be http or https");
    let boxed: Box<dyn StdError + Send + Sync> = error.into();
    assert!(boxed.downcast_ref::<ClientBuildError>().is_some());

    let decode = i64::decode(Value::Float64(1.0)).expect_err("a Float64 is not an Int64");
    let boxed: Box<dyn StdError + Send + Sync> = decode.into();
    assert_eq!(boxed.to_string(), "expected int64, found float64");
}

fn query<R: QueryRequest<Output = O>, O>(path: &str) {
    assert_eq!(R::PATH, path);
}
fn mutation<R: MutationRequest<Output = O>, O>(path: &str) {
    assert_eq!(R::PATH, path);
}
fn action<R: ActionRequest<Output = O>, O>(path: &str) {
    assert_eq!(R::PATH, path);
}

#[test]
fn generated_requests_fix_their_path_kind_and_output() {
    query::<messages::List, Vec<types::TablesMessages>>("messages:list");
    query::<channels::Get, Option<types::TablesChannels>>("channels:get");
    mutation::<channels::Create, Id<tables::Channels>>("channels:create");
    mutation::<messages::Send, Id<tables::Messages>>("messages:send");
    action::<actions::ChannelSummary, actions::channel_summary::Output>("actions:channelSummary");
    assert_eq!(<tables::Storage as Table>::NAME, "_storage");
}

#[test]
fn generated_requests_encode_their_arguments() {
    let send = messages::Send { body: "Hello".to_owned(), channel_id: Id::new_unchecked("c1") };
    assert_eq!(send.encode().to_json(), Ok(r#"{"body":"Hello","channelId":"c1"}"#.to_owned()));
    assert_eq!(<messages::Send as Request>::PATH, "messages:send");
}

#[test]
fn documents_decode_with_typed_ids_presence_and_unions() {
    let json = r#"{
        "_creationTime": 1700000000000.5,
        "_id": "m1",
        "author": {"kind": "user", "name": null, "tokenIdentifier": "issuer|ada"},
        "body": "Hi",
        "channelId": "c1",
        "committedAt": {"$integer": "AQAAAAAAAAA="},
        "editedAt": null
    }"#;
    let message = types::TablesMessages::decode(Value::from_json(json).expect("valid JSON"))
        .expect("a message");
    assert_eq!(message.id, Id::<tables::Messages>::new_unchecked("m1"));
    assert_eq!(message.channel_id.as_str(), "c1");
    assert_eq!((message.committed_at, message.attachment, message.edited_at), (1, None, None));
    let types::tables_messages::Author::User(author) = message.author else {
        panic!("expected a user author");
    };
    assert_eq!(author.name, None);
}

#[test]
fn values_and_decode_errors_are_public() {
    let value =
        Value::from_json(r#"[{"$float": "AAAAAAAA+H8="}, {"$bytes": "AQI="}]"#).expect("valid");
    let Value::Array(elements) = &value else { panic!("an array") };
    assert!(matches!(elements[0], Value::Float64(number) if number.is_nan()));
    assert_eq!(elements[1].kind(), ValueKind::Bytes);
    assert_eq!(value.to_json(), Ok(r#"[{"$float":"AAAAAAAA+H8="},{"$bytes":"AQI="}]"#.to_owned()));

    let error =
        Vec::<String>::decode(Value::from_json(r#"["a", null]"#).expect("valid")).unwrap_err();
    assert_eq!(error.path(), [PathSegment::Index(1)]);
}

#[test]
fn optional_nullable_fields_keep_three_states() {
    let channel = |archived: &str| {
        let json = format!(
            r#"{{"_creationTime": 1, "_id": "c1", "messageCount": {{"$integer": "AAAAAAAAAAA="}}, "name": "general", "topic": null, "visibility": "public"{archived}}}"#
        );
        types::TablesChannels::decode(Value::from_json(&json).expect("valid")).expect("a channel")
    };
    assert_eq!(channel("").archived_at, Field::Omitted);
    assert_eq!(channel(r#", "archivedAt": null"#).archived_at, Field::Value(None));
    assert_eq!(channel(r#", "archivedAt": 5"#).archived_at, Field::Value(Some(5.0)));
}
