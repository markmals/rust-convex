//! Converts backend names into Rust identifiers deterministically.
//!
//! Names split into words at non-alphanumeric characters, at lower-to-upper (or digit-to-upper)
//! transitions, and at the end of an uppercase run (`HTTPServer` is `HTTP` and `Server`). An
//! all-uppercase name is treated as ordinary words (`MAX_SIZE` is `max` and `size`). Only ASCII
//! letters and digits survive. Following the Rust API Guidelines, acronyms are words:
//! `HTTPServer` becomes `HttpServer` and `http_server`.

/// Words Rust reserves; a field or module with one of these names is written `r#name`.
const KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Keywords that cannot be raw identifiers either.
const NOT_RAW: &[&str] = &["Self", "crate", "self", "super"];

/// The ASCII words of a backend name.
pub(crate) fn words(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let has_lowercase = bytes.iter().any(u8::is_ascii_lowercase);
    let mut words = Vec::new();
    let mut current = String::new();
    for (index, &byte) in bytes.iter().enumerate() {
        if !byte.is_ascii_alphanumeric() {
            flush(&mut current, &mut words, has_lowercase);
            continue;
        }
        if !current.is_empty() && byte.is_ascii_uppercase() && starts_word(bytes, index) {
            flush(&mut current, &mut words, has_lowercase);
        }
        current.push(char::from(byte));
    }
    flush(&mut current, &mut words, has_lowercase);
    words
}

/// Whether the uppercase letter at `index` begins a new word.
fn starts_word(bytes: &[u8], index: usize) -> bool {
    let previous = bytes[index - 1];
    let next_is_lowercase = bytes.get(index + 1).is_some_and(u8::is_ascii_lowercase);
    previous.is_ascii_lowercase()
        || previous.is_ascii_digit()
        || (previous.is_ascii_uppercase() && next_is_lowercase)
}

fn flush(current: &mut String, words: &mut Vec<String>, has_lowercase: bool) {
    if current.is_empty() {
        return;
    }
    let word = std::mem::take(current);
    words.push(if has_lowercase { word } else { word.to_ascii_lowercase() });
}

/// The UpperCamelCase spelling of a backend name, or `None` without ASCII letters or digits.
pub(crate) fn upper_camel(text: &str) -> Option<String> {
    let parts = words(text);
    if parts.is_empty() {
        return None;
    }
    Some(prefixed_if_digit(parts.iter().map(|word| capitalized(word)).collect()))
}

/// The snake_case spelling of a backend name, or `None` without ASCII letters or digits.
pub(crate) fn snake_case(text: &str) -> Option<String> {
    let parts = words(text);
    if parts.is_empty() {
        return None;
    }
    let joined = parts.iter().map(|word| word.to_ascii_lowercase()).collect::<Vec<_>>().join("_");
    Some(prefixed_if_digit(joined))
}

/// The word in lowercase with its first letter, after any leading digits, in uppercase: `http`
/// is `Http` and `2fa` is `2Fa`, so a type never matches its snake_case module name.
fn capitalized(word: &str) -> String {
    let mut capitalized = word.to_ascii_lowercase();
    if let Some(position) = capitalized.find(|character: char| character.is_ascii_alphabetic()) {
        capitalized[position..=position].make_ascii_uppercase();
    }
    capitalized
}

fn prefixed_if_digit(identifier: String) -> String {
    if identifier.starts_with(|character: char| character.is_ascii_digit()) {
        format!("_{identifier}")
    } else {
        identifier
    }
}

/// Whether `text` is an ASCII Rust identifier, keywords included.
pub(crate) fn is_identifier(text: &str) -> bool {
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    text != "_"
        && (first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub(crate) fn is_keyword(identifier: &str) -> bool {
    KEYWORDS.contains(&identifier)
}

/// Whether `identifier` cannot name a field or module even as a raw identifier.
pub(crate) fn cannot_be_raw(identifier: &str) -> bool {
    NOT_RAW.contains(&identifier)
}

/// The identifier as written in source: keywords become raw identifiers.
pub(crate) fn escaped(identifier: &str) -> String {
    if is_keyword(identifier) { format!("r#{identifier}") } else { identifier.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::{escaped, is_identifier, snake_case, upper_camel, words};

    #[test]
    fn splits_camel_case_acronyms_digits_and_separators() {
        assert_eq!(words("HTTPServer"), ["HTTP", "Server"]);
        assert_eq!(words("calendarExternalId"), ["calendar", "External", "Id"]);
        assert_eq!(words("item2Name"), ["item2", "Name"]);
        assert_eq!(words("MAX_SIZE"), ["max", "size"]);
        assert_eq!(words("_creationTime"), ["creation", "Time"]);
        assert_eq!(words("tables/events"), ["tables", "events"]);
    }

    #[test]
    fn spells_types_and_fields_the_rust_way() {
        assert_eq!(upper_camel("HTTPServer").as_deref(), Some("HttpServer"));
        assert_eq!(upper_camel("placePhotos").as_deref(), Some("PlacePhotos"));
        assert_eq!(upper_camel("tables/events").as_deref(), Some("TablesEvents"));
        assert_eq!(snake_case("calendarExternalId").as_deref(), Some("calendar_external_id"));
        assert_eq!(snake_case("_id").as_deref(), Some("id"));
        assert_eq!(snake_case("Number1_5").as_deref(), Some("number1_5"));
    }

    #[test]
    fn prefixes_leading_digits_and_rejects_names_without_letters() {
        assert_eq!(snake_case("2fa").as_deref(), Some("_2fa"));
        assert_eq!(upper_camel("2fa").as_deref(), Some("_2Fa"));
        assert_eq!(snake_case("$%"), None);
        assert_eq!(upper_camel("é"), None);
    }

    #[test]
    fn escapes_keywords_and_validates_identifiers() {
        assert_eq!(escaped("type"), "r#type");
        assert_eq!(escaped("kind"), "kind");
        assert!(is_identifier("trip_id"));
        assert!(!is_identifier("2fa"));
        assert!(!is_identifier("_"));
        assert!(!is_identifier("a-b"));
    }
}
