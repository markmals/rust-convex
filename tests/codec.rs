//! Black-box tests of the Convex value codec: Convex-encoded JSON and the `Encode`/`Decode` impls.

use std::collections::{BTreeMap, HashSet};

use rust_convex::{
    Decode, DecodeError, Encode, Field, Id, ObjectDecoder, ObjectEncoder, PathSegment, Table, Value,
};

enum Trips {}

impl Table for Trips {
    const NAME: &'static str = "trips";
}

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn parse(json: &str) -> Value {
    Value::from_json(json).unwrap_or_else(|error| panic!("{json} should parse: {error}"))
}

fn write(value: &Value) -> String {
    value.to_json().unwrap_or_else(|error| panic!("{value:?} should encode: {error}"))
}

fn assert_rejected(json: &str) {
    let result = Value::from_json(json);
    assert!(result.is_err(), "{json} should be rejected, parsed as {result:?}");
}

fn float_bits(value: &Value) -> u64 {
    match value {
        Value::Float64(number) => number.to_bits(),
        other => panic!("expected a Float64, got {other:?}"),
    }
}

fn key(name: &str) -> PathSegment {
    PathSegment::Key(name.to_owned())
}

#[test]
fn int64_envelope_boundaries_round_trip() {
    let cases = [
        (i64::MIN, "AAAAAAAAAIA="),
        (i64::MAX, "/////////38="),
        (-1, "//////////8="),
        (0, "AAAAAAAAAAA="),
        (5, "BQAAAAAAAAA="),
    ];
    for (number, base64) in cases {
        let json = format!(r#"{{"$integer":"{base64}"}}"#);
        assert_eq!(parse(&json), Value::Int64(number), "parsing {json}");
        assert_eq!(write(&Value::Int64(number)), json, "writing {number}");
    }
}

#[test]
fn special_floats_round_trip_bit_exact() {
    let cases = [
        (f64::NAN, "AAAAAAAA+H8="),
        (f64::INFINITY, "AAAAAAAA8H8="),
        (f64::NEG_INFINITY, "AAAAAAAA8P8="),
        (-0.0, "AAAAAAAAAIA="),
    ];
    for (number, base64) in cases {
        let json = format!(r#"{{"$float":"{base64}"}}"#);
        assert_eq!(float_bits(&parse(&json)), number.to_bits(), "parsing {json}");
        assert_eq!(write(&Value::Float64(number)), json, "writing {number}");
    }
}

#[test]
fn finite_floats_are_json_numbers_and_round_trip_exactly() {
    let numbers = [0.0, 0.1, -2.5, 1e300, f64::from_bits(1), f64::MAX, f64::MIN_POSITIVE];
    for number in numbers {
        let json = write(&Value::Float64(number));
        assert!(!json.contains('$'), "{number} was written as an envelope: {json}");
        assert_eq!(float_bits(&parse(&json)), number.to_bits(), "{number} written as {json}");
    }
    assert_eq!(float_bits(&parse("5e-324")), 1);
    assert_eq!(parse("0.1"), Value::Float64(0.1));
}

#[test]
fn json_negative_zero_is_negative_zero() {
    assert_eq!(float_bits(&parse("-0")), (-0.0f64).to_bits());
    assert_eq!(float_bits(&parse("-0.0")), (-0.0f64).to_bits());
}

#[test]
fn float_envelope_holding_an_expressible_value_is_rejected() {
    assert_rejected(r#"{"$float":"AAAAAAAA8D8="}"#);
    assert_rejected(r#"{"$float":"AAAAAAAAAAA="}"#);
}

#[test]
fn bytes_round_trip() {
    for (bytes, json) in
        [(vec![], r#"{"$bytes":""}"#), (vec![0, 255, 1, 128, 64], r#"{"$bytes":"AP8BgEA="}"#)]
    {
        assert_eq!(parse(json), Value::Bytes(bytes.clone()), "parsing {json}");
        assert_eq!(write(&Value::Bytes(bytes)), json);
    }
}

#[test]
fn non_canonical_base64_is_rejected() {
    assert_rejected(r#"{"$bytes":"AP8BgEA"}"#);
    assert_rejected(r#"{"$bytes":"AR=="}"#);
    assert_rejected(r#"{"$bytes":"_w=="}"#);
    assert_rejected(r#"{"$bytes":"!!!!"}"#);
    assert_rejected(r#"{"$integer":"BQAAAAAAAAA"}"#);
}

#[test]
fn envelopes_of_the_wrong_length_are_rejected() {
    assert_rejected(r#"{"$integer":"AAAAAAAAAA=="}"#);
    assert_rejected(r#"{"$integer":"AAAAAAAAAAAA"}"#);
    assert_rejected(r#"{"$float":"AAAAAAD4fw=="}"#);
}

#[test]
fn unknown_dollar_keys_are_rejected() {
    assert_rejected(r#"{"$foo":1}"#);
    assert_rejected(r#"{"outer":{"$foo":1}}"#);
    assert_rejected(r#"[{"$id":"x"}]"#);
}

#[test]
fn an_envelope_with_other_keys_is_rejected() {
    assert_rejected(r#"{"$integer":"BQAAAAAAAAA=","other":1}"#);
    assert_rejected(r#"{"$bytes":"","$integer":"BQAAAAAAAAA="}"#);
}

#[test]
fn duplicate_keys_are_rejected() {
    assert_rejected(r#"{"a":1,"a":2}"#);
    assert_rejected(r#"{"outer":{"b":true,"b":true}}"#);
}

#[test]
fn key_errors_never_repeat_the_key() {
    let email = "jane.doe@example.com";
    let duplicate = Value::from_json(&format!(r#"{{"{email}":1,"{email}":2}}"#)).unwrap_err();
    assert!(!duplicate.to_string().contains(email), "{duplicate}");

    let record = object([("byEmail", object([("jane.doe@example.comé", Value::Boolean(true))]))]);
    let encoding = record.to_json().unwrap_err();
    assert!(!encoding.to_string().contains(email), "{encoding}");
    assert!(!format!("{encoding:?}").contains(email), "{encoding:?}");
    assert_eq!(encoding.key(), "jane.doe@example.comé");
    assert_eq!(encoding.path(), [key("byEmail")]);
}

#[test]
fn invalid_json_is_rejected() {
    for json in ["", "{", "[1,]", "1 2", "{'a':1}"] {
        assert_rejected(json);
    }
}

#[test]
fn a_composite_value_parses_and_writes_sorted_compact_json() {
    let json = r#" { "z": [true, null, "q\"\u00e9"], "a": {"$integer": "BQAAAAAAAAA="},
        "m": {"blob": {"$bytes": "AP8="}, "ratio": 0.5} } "#;
    let expected = object([
        ("a", Value::Int64(5)),
        ("m", object([("blob", Value::Bytes(vec![0, 255])), ("ratio", Value::Float64(0.5))])),
        ("z", Value::Array(vec![Value::Boolean(true), Value::Null, text("q\"é")])),
    ]);
    assert_eq!(parse(json), expected);
    let written = write(&expected);
    assert!(
        written.starts_with(r#"{"a":{"$integer":"BQAAAAAAAAA="},"m":{"blob":{"$bytes":"AP8="},"ratio":0.5},"z":[true,null,"#),
        "{written}"
    );
    assert_eq!(parse(&written), expected);
}

#[test]
fn to_json_rejects_reserved_keys_with_their_path() {
    let nested =
        object([("items", Value::Array(vec![Value::Null, object([("$bad", Value::Null)])]))]);
    let error = nested.to_json().expect_err("a `$` key cannot be written");
    assert_eq!(error.key(), "$bad");
    assert_eq!(error.path(), [key("items"), PathSegment::Index(1)]);
    // Keys and paths come from arguments, which may be user data, so the message names neither.
    assert_eq!(error.to_string(), "an object key begins with `$`, which Convex reserves");

    let disguised_integer = object([("$integer", text("BQAAAAAAAAA="))]);
    let error = disguised_integer.to_json().expect_err("a `$` key cannot be written");
    assert_eq!((error.key(), error.path()), ("$integer", vec![]));
}

#[test]
fn object_keys_follow_the_convex_field_name_rules_in_both_directions() {
    for invalid in ["café", "tab\there", "\u{7f}", &"k".repeat(1025)] {
        let value = object([(invalid, Value::Null)]);
        let error = value.to_json().expect_err("not a Convex field name");
        assert_eq!(error.key(), invalid);
        let json = format!("{{{}: null}}", write(&text(invalid)));
        assert!(Value::from_json(&json).is_err(), "{json} should not parse");
    }
    let long = object([("k".repeat(1025).as_str(), Value::Null)]).to_json().unwrap_err();
    assert_eq!(long.to_string(), "an object key is longer than the 1024 characters Convex allows");

    // The official client accepts these, so the codec does too; record-key validators are the
    // backend's to enforce.
    for valid in ["", "_id", "dark-mode", "with space", "~!@#", &"k".repeat(1024)] {
        let value = object([(valid, Value::Boolean(true))]);
        assert_eq!(parse(&write(&value)), value, "{valid:?}");
    }
}

#[test]
fn json_numbers_are_always_float64() {
    assert_eq!(parse("1"), Value::Float64(1.0));
    assert_eq!(
        parse("[9007199254740993, -2, 3.5]"),
        Value::Array(vec![
            Value::Float64(9_007_199_254_740_992.0),
            Value::Float64(-2.0),
            Value::Float64(3.5)
        ])
    );
    assert_ne!(parse(&write(&Value::Int64(1))), Value::Float64(1.0));
}

#[test]
fn decoding_never_coerces_between_kinds() {
    let error = i64::decode(Value::Float64(7.0)).expect_err("a Float64 is not an Int64");
    assert_eq!(error.to_string(), "expected int64, found float64");
    assert!(f64::decode(Value::Int64(7)).is_err());
    assert!(String::decode(Value::Bytes(b"abc".to_vec())).is_err());
    assert!(Vec::<u8>::decode(text("AP8=")).is_err());
    assert!(Vec::<u8>::decode(Value::Array(vec![Value::Float64(1.0)])).is_err());
    assert!(bool::decode(Value::Null).is_err());
    assert_eq!(i64::decode(Value::Int64(7)), Ok(7));
}

#[test]
fn unit_decodes_only_null() {
    assert_eq!(<()>::decode(Value::Null), Ok(()));
    assert!(<()>::decode(Value::Boolean(false)).is_err());
    assert_eq!(().encode(), Value::Null);
}

#[test]
fn option_maps_null_to_none() {
    assert_eq!(Option::<i64>::decode(Value::Null), Ok(None));
    assert_eq!(Option::<i64>::decode(Value::Int64(3)), Ok(Some(3)));
    assert!(Option::<i64>::decode(text("3")).is_err());
    assert_eq!(Some(3_i64).encode(), Value::Int64(3));
    assert_eq!(None::<i64>.encode(), Value::Null);
}

#[test]
fn vec_decode_errors_name_the_index() {
    let value = Value::Array(vec![text("a"), Value::Float64(2.0)]);
    let error = Vec::<String>::decode(value).expect_err("element 1 is not a string");
    assert_eq!(error.path(), [PathSegment::Index(1)]);
    assert_eq!(error.to_string(), "expected string, found float64 at `[1]`");
}

#[test]
fn byte_vectors_are_bytes_and_other_vectors_are_arrays() {
    assert_eq!(vec![1_u8, 2].encode(), Value::Bytes(vec![1, 2]));
    assert_eq!(vec![1_i64, 2].encode(), Value::Array(vec![Value::Int64(1), Value::Int64(2)]));
    assert_eq!(Vec::<u8>::decode(Value::Bytes(vec![9])), Ok(vec![9]));
}

#[test]
fn tuples_are_fixed_length_arrays() {
    let pair = ("a".to_owned(), 1_i64);
    assert_eq!(pair.encode(), Value::Array(vec![text("a"), Value::Int64(1)]));
    assert_eq!(<(String, i64)>::decode(pair.encode()), Ok(pair));

    let short = <(String, i64)>::decode(Value::Array(vec![text("a")])).expect_err("too short");
    assert_eq!(short.to_string(), "expected an array of 2 elements, found 1");
    let mistyped = <(String, i64)>::decode(Value::Array(vec![text("a"), Value::Float64(1.0)]))
        .expect_err("element 1 is not an Int64");
    assert_eq!(mistyped.path(), [PathSegment::Index(1)]);
}

#[test]
fn btreemap_is_a_record() {
    let record = BTreeMap::from([("a".to_owned(), 1_i64), ("b".to_owned(), 2)]);
    let encoded = object([("a", Value::Int64(1)), ("b", Value::Int64(2))]);
    assert_eq!(record.encode(), encoded);
    assert_eq!(BTreeMap::<String, i64>::decode(encoded), Ok(record));

    let mistyped = object([("a", Value::Int64(1)), ("b", Value::Float64(2.0))]);
    let error = BTreeMap::<String, i64>::decode(mistyped).expect_err("b is not an Int64");
    assert_eq!(error.path(), [key("b")]);
}

#[test]
fn id_is_a_table_typed_string() {
    let first = Id::<Trips>::new_unchecked("a1");
    let second = Id::<Trips>::new_unchecked("b2");
    assert_eq!(first, first.clone());
    assert_ne!(first, second);
    assert!(first < second);
    assert_eq!(first.to_string(), "a1");
    assert_eq!(format!("{first:?}"), r#"Id<trips>("a1")"#);
    assert_eq!((first.as_str(), first.as_ref()), ("a1", "a1"));
    assert_eq!(HashSet::from([first.clone(), Id::new_unchecked("a1")]).len(), 1);

    assert_eq!(first.encode(), text("a1"));
    assert_eq!(Id::<Trips>::decode(text("a1")), Ok(first.clone()));
    assert!(Id::<Trips>::decode(Value::Int64(1)).is_err());
    assert_eq!(first.into_string(), "a1");
}

#[test]
fn ids_key_records() {
    let record = BTreeMap::from([(Id::<Trips>::new_unchecked("a1"), true)]);
    let encoded = object([("a1", Value::Boolean(true))]);
    assert_eq!(record.encode(), encoded);
    assert_eq!(BTreeMap::<Id<Trips>, bool>::decode(encoded), Ok(record));
}

#[test]
fn object_encoder_states_each_fields_presence() {
    let mut encoder = ObjectEncoder::new();
    encoder.required("cursor", &None::<String>);
    encoder.optional("note", None::<&String>);
    encoder.optional("title", Some("Lisbon"));
    encoder.field("emoji", &Field::<Option<String>>::Omitted);
    encoder.field("icon", &Field::<Option<String>>::Value(None));
    encoder.field("color", &Field::Value(Some("teal".to_owned())));
    let expected = object([
        ("cursor", Value::Null),
        ("title", text("Lisbon")),
        ("icon", Value::Null),
        ("color", text("teal")),
    ]);
    assert_eq!(encoder.finish(), expected);
}

#[test]
fn object_decoder_requires_required_fields() {
    let mut decoder = ObjectDecoder::new(object([("cursor", Value::Null)])).expect("an object");
    assert_eq!(decoder.required::<Option<String>>("cursor"), Ok(None));
    let error = decoder.required::<String>("title").expect_err("title is absent");
    assert_eq!(error.path(), [key("title")]);
    assert!(error.to_string().contains("missing required field"), "{error}");
    assert!(error.to_string().contains("`title`"), "{error}");
    let missing_nullable = decoder.required::<Option<String>>("absent");
    assert!(missing_nullable.is_err(), "a required nullable field must still be present");
}

#[test]
fn object_decoder_optional_fields_reject_explicit_null() {
    let mut decoder = ObjectDecoder::new(object([("note", Value::Null)])).expect("an object");
    let error = decoder.optional::<String>("note").expect_err("null is not a string");
    assert_eq!(error.path(), [key("note")]);
    assert_eq!(error.to_string(), "expected string, found null at `note`");
    assert_eq!(decoder.optional::<String>("absent"), Ok(None));
}

#[test]
fn object_decoder_field_distinguishes_absent_from_null() {
    let value = object([("icon", Value::Null), ("color", text("teal"))]);
    let mut decoder = ObjectDecoder::new(value).expect("an object");
    assert_eq!(decoder.field::<Option<String>>("emoji"), Ok(Field::Omitted));
    assert_eq!(decoder.field::<Option<String>>("icon"), Ok(Field::Value(None)));
    assert_eq!(decoder.field::<Option<String>>("color"), Ok(Field::Value(Some("teal".to_owned()))));
}

#[test]
fn object_decoder_ignores_unknown_keys_and_reports_nested_paths() {
    let value = object([
        ("title", text("Lisbon")),
        ("addedLater", Value::Boolean(true)),
        ("tags", Value::Array(vec![text("food"), Value::Int64(2)])),
    ]);
    let mut decoder = ObjectDecoder::new(value).expect("an object");
    assert_eq!(decoder.required::<String>("title"), Ok("Lisbon".to_owned()));
    let error = decoder.required::<Vec<String>>("tags").expect_err("tag 1 is not a string");
    assert_eq!(error.path(), [key("tags"), PathSegment::Index(1)]);
    assert_eq!(error.to_string(), "expected string, found int64 at `tags[1]`");
}

#[test]
fn object_decoder_rejects_values_that_are_not_objects() {
    let error = ObjectDecoder::new(Value::Array(vec![])).expect_err("an array is not an object");
    assert_eq!(error.to_string(), "expected object, found array");
}

#[test]
fn decode_error_display_renders_nested_paths() {
    let error = DecodeError::unexpected("float64", &Value::Null)
        .at_key("latitude")
        .at_key("place")
        .at_index(3)
        .at_key("page");
    assert_eq!(error.path(), [key("page"), PathSegment::Index(3), key("place"), key("latitude")]);
    assert_eq!(error.to_string(), "expected float64, found null at `page[3].place.latitude`");
    assert_eq!(
        DecodeError::missing_field("title").to_string(),
        "missing required field at `title`"
    );
}
