//! Generated modules compiled against the library, and the wire behavior of their types.
//!
//! `tests/generated/edge_api.rs` is the checked-in output of `convex-rust-codegen` for
//! `tests/fixtures/edge.toml`, and `consumer/src/convex_api.rs` its output for the exporter's
//! fixture backend; the `codegen` tests fail when either is stale.

#[path = "generated/edge_api.rs"]
#[expect(
    dead_code,
    unreachable_pub,
    reason = "the tests exercise a subset of a private copy of the API"
)]
mod edge_api;
#[path = "../consumer/src/convex_api.rs"]
#[expect(
    dead_code,
    unreachable_pub,
    reason = "the tests exercise a subset of a private copy of the API"
)]
mod exporter_api;

use std::collections::BTreeMap;

use edge_api::{auth, events, misc, tables, types};
use rust_convex::{
    ActionRequest, Decode, Encode, Field, Id, MutationRequest, QueryRequest, Request, Value,
};

fn json(value: &impl Encode) -> String {
    value.encode().to_json().expect("generated values encode")
}

fn decode<T: Decode>(text: &str) -> Result<T, rust_convex::DecodeError> {
    T::decode(Value::from_json(text).expect("the test JSON is Convex-encoded"))
}

fn assert_request<R: Request<Output = O>, O>(path: &str) {
    assert_eq!(R::PATH, path);
}

fn assert_query<R: QueryRequest>() {}
fn assert_mutation<R: MutationRequest>() {}
fn assert_action<R: ActionRequest>() {}

#[test]
fn requests_fix_their_path_kind_and_output() {
    assert_request::<events::Get, Option<events::get::OutputValue>>("events:get");
    assert_request::<events::SetStatus, ()>("events:setStatus");
    assert_request::<auth::IsAuthenticated, bool>("auth:isAuthenticated");
    assert_request::<edge_api::admin::stats::Default, edge_api::admin::stats::default::Output>(
        "admin/stats",
    );
    assert_request::<edge_api::admin::tools::Echo, Value>("admin/tools:echo");
    assert_query::<events::List>();
    assert_mutation::<events::Update>();
    assert_action::<edge_api::admin::tools::Echo>();
}

#[test]
fn arguments_keep_presence_and_exact_wire_keys() {
    let update = events::Update {
        emoji: Field::Value(None),
        event_id: Id::new_unchecked("e1"),
        notes: None,
        place: None,
        r#type: Some("museum".to_owned()),
    };
    assert_eq!(json(&update), r#"{"emoji":null,"eventId":"e1","type":"museum"}"#);

    let omitted = events::Update { emoji: Field::Omitted, r#type: None, ..update.clone() };
    assert_eq!(json(&omitted), r#"{"eventId":"e1"}"#);

    let emoji = events::Update { emoji: Field::Value(Some("🦉".to_owned())), ..omitted };
    assert_eq!(json(&emoji), r#"{"emoji":"🦉","eventId":"e1"}"#);
}

#[test]
fn required_nullable_arguments_send_null() {
    let list = events::List {
        pagination_opts: events::list::PaginationOpts {
            cursor: None,
            end_cursor: Field::Omitted,
            num_items: 10.0,
        },
        trip_id: Id::new_unchecked("t1"),
    };
    assert_eq!(json(&list), r#"{"paginationOpts":{"cursor":null,"numItems":10.0},"tripId":"t1"}"#);
}

#[test]
fn nullable_results_decode_to_option() {
    assert_eq!(decode::<<events::Get as Request>::Output>("null"), Ok(None));
    let found: <events::Get as Request>::Output = decode(
        r#"{"_creationTime": 1.5, "_id": "e1", "status": "planned", "place": {"latitude": 1, "longitude": 2, "name": "Café"}, "extra": true}"#,
    )
    .expect("an event decodes");
    let event = found.expect("not null");
    assert_eq!(event.id, Id::<tables::Events>::new_unchecked("e1"));
    assert_eq!(event.creation_time, 1.5);
    assert_eq!(event.status, types::Status::Planned);
    let place = event.place.expect("present");
    assert_eq!((place.name.as_str(), place.address), ("Café", None));
}

#[test]
fn optional_fields_reject_explicit_null_and_required_fields_must_be_present() {
    let null_place = decode::<events::get::OutputValue>(
        r#"{"_creationTime": 1, "_id": "e1", "status": "planned", "place": null}"#,
    );
    assert_eq!(null_place.unwrap_err().to_string(), "expected object, found null at `place`");

    let missing = decode::<events::get::OutputValue>(r#"{"_creationTime": 1, "_id": "e1"}"#);
    assert_eq!(missing.unwrap_err().to_string(), "missing required field at `status`");
}

#[test]
fn discriminated_unions_select_by_their_literal_field() {
    let complete: auth::sign_in::Output = decode(
        r#"{"status": "complete", "tokens": {"accessToken": "a", "refreshToken": "r", "refreshTokenExpiresAt": 9, "userId": "u"}}"#,
    )
    .expect("complete decodes");
    let auth::sign_in::Output::Complete(complete) = complete else {
        panic!("expected the complete variant");
    };
    assert_eq!(complete.tokens.access_token, "a");

    let failed: auth::sign_in::Output =
        decode(r#"{"status": "failed", "reason": "locked"}"#).expect("failed decodes");
    assert!(
        matches!(&failed, auth::sign_in::Output::Failed(failure) if failure.reason == "locked")
    );
    assert_eq!(json(&failed), r#"{"reason":"locked","status":"failed"}"#);

    let unknown = decode::<auth::sign_in::Output>(r#"{"status": "pending"}"#).unwrap_err();
    assert_eq!(unknown.to_string(), r#"expected "complete" or "failed", found string at `status`"#);
    let missing = decode::<auth::sign_in::Output>(r#"{"reason": "x"}"#).unwrap_err();
    assert_eq!(missing.to_string(), "missing required field at `status`");
}

#[test]
fn discriminants_may_mix_literal_kinds_and_values_per_variant() {
    for (text, expected) in [
        (r#"{"type": "circle", "radius": 1}"#, "circle"),
        (r#"{"type": "square", "side": 2}"#, "square"),
        (r#"{"type": "box", "side": 2}"#, "square"),
        (r#"{"type": 7, "weight": 3}"#, "weighted"),
    ] {
        let shape: types::Shape = decode(text).expect("a shape decodes");
        let variant = match &shape {
            types::Shape::Circle(_) => "circle",
            types::Shape::Square(_) => "square",
            types::Shape::Weighted(_) => "weighted",
        };
        assert_eq!(variant, expected, "{text}");
        assert_eq!(types::Shape::decode(shape.encode()), Ok(shape));
    }
    assert!(decode::<types::Shape>(r#"{"type": 8, "weight": 3}"#).is_err());
}

#[test]
fn literal_unions_accept_only_their_literals() {
    for (text, setting) in [
        (r#""auto""#, types::Setting::Auto),
        ("false", types::Setting::False),
        ("0.5", types::Setting::Number0_5),
        ("-2.5", types::Setting::NumberMinus2_5),
    ] {
        assert_eq!(decode::<types::Setting>(text), Ok(setting));
        assert_eq!(json(&setting), text.replace(' ', ""));
    }
    for rejected in ["true", r#""manual""#, "0.25", "null"] {
        assert!(decode::<types::Setting>(rejected).is_err(), "{rejected}");
    }
    assert_eq!(
        decode::<types::Status>(r#""archived""#).unwrap_err().to_string(),
        r#"expected "planned", "completed", or "cancelled", found string"#
    );
}

#[test]
fn int64_literals_cover_the_full_range() {
    let minimum: types::Extremes =
        decode(r#"{"$integer": "AAAAAAAAAIA="}"#).expect("i64::MIN decodes");
    assert_eq!(minimum, types::Extremes::IntegerMinus9223372036854775808);
    assert_eq!(minimum.encode(), Value::Int64(i64::MIN));
    assert_eq!(types::Extremes::Integer9223372036854775807.encode(), Value::Int64(i64::MAX));
    assert!(decode::<types::Extremes>("-1").is_err(), "a Float64 -1 is not the Int64 -1");
    assert_eq!(misc::everything::Count::default().encode(), Value::Int64(5));
}

#[test]
fn wire_kind_unions_dispatch_on_the_value_kind() {
    let cases = [
        (r#"["a"]"#, types::Scalar::Array(vec!["a".to_owned()])),
        ("true", types::Scalar::Boolean(true)),
        (r#"{"$bytes": "AQI="}"#, types::Scalar::Bytes(vec![1, 2])),
        ("1.25", types::Scalar::Float64(1.25)),
        (r#"{"$integer": "AQAAAAAAAAA="}"#, types::Scalar::Int64(1)),
        (r#""text""#, types::Scalar::String("text".to_owned())),
    ];
    for (text, expected) in cases {
        let decoded: types::Scalar = decode(text).expect("a scalar decodes");
        assert_eq!(decoded, expected);
        assert_eq!(types::Scalar::decode(decoded.encode()), Ok(expected));
    }
    let object: types::Scalar = decode(r#"{"label": "x"}"#).expect("an object decodes");
    assert!(matches!(&object, types::Scalar::Object(inner) if inner.label == "x"));
    assert_eq!(
        decode::<types::Scalar>("null").unwrap_err().to_string(),
        "expected boolean, string, float64, int64, bytes, array, or object, found null"
    );
}

#[test]
fn nullable_unions_are_options_of_an_enum() {
    assert_eq!(decode::<<misc::NullableUnion as Request>::Output>("null"), Ok(None));
    assert_eq!(
        decode::<<misc::NullableUnion as Request>::Output>("2"),
        Ok(Some(misc::nullable_union::OutputValue::Float64(2.0)))
    );
    assert_eq!(
        decode::<Option<misc::everything::Nested>>(r#""x""#),
        Ok(Some(misc::everything::Nested::String("x".to_owned())))
    );
}

#[test]
fn single_literal_results_have_a_default() {
    assert_eq!(decode::<<misc::Ok as Request>::Output>(r#""ok""#), Ok(misc::ok::Output::default()));
    assert!(decode::<misc::ok::Output>(r#""ko""#).is_err());
}

#[test]
fn records_key_by_strings_ids_and_literals() {
    let flags: types::Flags =
        decode(r#"{"beta": true, "dark-mode": false}"#).expect("flags decode");
    assert!(!flags[&types::FlagsKey::DarkMode]);
    assert_eq!(json(&flags), r#"{"beta":true,"dark-mode":false}"#);
    let unknown = decode::<types::Flags>(r#"{"gamma": true}"#).unwrap_err();
    assert_eq!(unknown.to_string(), r#"expected "beta" or "dark-mode", found string at `gamma`"#);

    let by_owner: types::ByOwner =
        decode(r#"{"u1": ["a", "b"]}"#).expect("an ID-keyed record decodes");
    assert_eq!(by_owner[&Id::new_unchecked("u1")], ["a", "b"]);

    let lookup: types::Lookup =
        decode(r#"{"planned": 1}"#).expect("a named-literal-keyed record decodes");
    assert_eq!(lookup.get(&types::Status::Planned), Some(&1.0));

    let plain: types::Plain =
        decode(r#"{"anything": {"$integer": "AgAAAAAAAAA="}}"#).expect("dynamic values decode");
    assert_eq!(plain, BTreeMap::from([("anything".to_owned(), Value::Int64(2))]));
}

#[test]
fn tuples_are_fixed_length_arrays() {
    let point: types::Point = decode("[1, 2]").expect("a point decodes");
    assert_eq!(point, (1.0, 2.0));
    assert!(decode::<types::Point>("[1]").is_err());
    let pair: (misc::everything::PairElement0, misc::everything::PairElement1) =
        decode(r#"[{"x": 3}, "label"]"#).expect("a pair decodes");
    assert_eq!(pair.0.x, 3.0);
    assert_eq!(decode::<<misc::Everything as Request>::Output>("[4]"), Ok((4.0,)));
}

#[test]
fn table_documents_brand_ids_and_keep_system_fields() {
    let user: tables::users::Document = decode(
        r#"{"_creationTime": 3, "_id": "u1", "avatar": "s1", "name": "Ada", "settings": {"default": "d", "type": true}, "status": "completed"}"#,
    )
    .expect("a user decodes");
    let avatar: Option<Id<tables::Storage>> = user.avatar.clone();
    assert_eq!(avatar.map(Id::into_string).as_deref(), Some("s1"));
    assert!(user.settings.r#type);
    assert_eq!(<tables::Storage as rust_convex::Table>::NAME, "_storage");

    let note: tables::events::Document = decode(
        r#"{"_creationTime": 1, "_id": "e2", "kind": "note", "text": "hi", "tripId": "t1"}"#,
    )
    .expect("a note decodes");
    assert!(matches!(&note, tables::events::Document::Note(note) if note.trip_id.as_str() == "t1"));
}

#[test]
fn dynamic_positions_carry_any_value() {
    let echo = edge_api::admin::tools::Echo {
        value: Value::Bytes(vec![0xff]),
        values: Field::Value(Value::Null),
    };
    assert_eq!(json(&echo), r#"{"value":{"$bytes":"/w=="},"values":null}"#);
}

#[test]
fn exporter_fixture_types_decode_real_shapes() {
    use exporter_api::{channels, messages};

    assert_request::<channels::Create, Id<exporter_api::tables::Channels>>("channels:create");
    let page: messages::paginate::Output = decode(
        r#"{"continueCursor": "c", "isDone": true, "page": [], "pageStatus": null, "splitCursor": null}"#,
    )
    .expect("a page decodes");
    assert!(page.is_done);
}

#[test]
fn records_keyed_through_references_and_boolean_tags_round_trip() {
    use edge_api::inception::{Inception, inception::output};

    let text = r#"{"2fa":{"method":"totp"},"byAlias":{"planned":1.0},"byMixed":{"cancelled":3.0,"other":2.0},"event":{"kind":"note","text":"hi"},"outcome":{"error":"boom","ok":false}}"#;
    let decoded: <Inception as Request>::Output = decode(text).expect("the output decodes");

    assert_eq!(decoded.by_alias.get(&types::Status::Planned), Some(&1.0));
    assert_eq!(decoded.by_mixed.get(&output::ByMixedKey::Cancelled), Some(&3.0));
    assert_eq!(decoded.by_mixed.get(&output::ByMixedKey::Other), Some(&2.0));
    assert_eq!(decoded._2fa.method, output::_2_fa::Method::Totp);
    assert!(matches!(&decoded.outcome, types::Outcome::False(failure) if failure.error == "boom"));
    assert_eq!(json(&decoded), text);
}
