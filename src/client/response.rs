//! Interprets a deployment's answer to a function call.
//!
//! The protocol follows the official `ConvexHttpClient`: a 2xx or 560 response is a JSON object
//! whose `status` is `success` (with `value`) or `error` (with `errorMessage` and, for a thrown
//! `ConvexError`, `errorData`), and every other status is an HTTP-level failure.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::error::{ApplicationError, Error};
use crate::codec::Decode;
use crate::value::Value;

/// The status Convex answers with when the function itself failed.
const FUNCTION_FAILED: u16 = 560;

/// The most body text an [`Error::Http`] message keeps.
const MAX_HTTP_MESSAGE_BYTES: usize = 4096;

/// Decodes a response body into the function's output, or the error it reports.
pub(super) fn interpret<T: Decode>(
    function: &'static str,
    status: u16,
    body: &[u8],
) -> Result<T, Error> {
    if !(200..300).contains(&status) && status != FUNCTION_FAILED {
        return Err(http_error(function, status, body));
    }
    let invalid = |reason: String| Error::InvalidResponse { function, reason };
    let text =
        std::str::from_utf8(body).map_err(|_| invalid("the body is not UTF-8".to_owned()))?;
    let Value::Object(mut fields) =
        Value::from_json(text).map_err(|error| invalid(error.to_string()))?
    else {
        return Err(invalid("the body is not a JSON object".to_owned()));
    };
    match fields.remove("status") {
        Some(Value::String(status)) if status == "success" => {
            let value = fields
                .remove("value")
                .ok_or_else(|| invalid("a success has no `value`".to_owned()))?;
            T::decode(value).map_err(|source| Error::Decode { function, source })
        }
        Some(Value::String(status)) if status == "error" => Err(function_error(function, fields)),
        _ => Err(invalid("`status` is neither \"success\" nor \"error\"".to_owned())),
    }
}

/// The error a `status: "error"` response describes.
fn function_error(function: &'static str, mut fields: BTreeMap<String, Value>) -> Error {
    let Some(Value::String(message)) = fields.remove("errorMessage") else {
        let reason = "an error has no string `errorMessage`".to_owned();
        return Error::InvalidResponse { function, reason };
    };
    match fields.remove("errorData") {
        Some(data) => Error::Application(ApplicationError { function, message, data }),
        None => Error::Function { function, message },
    }
}

/// Convex's JSON body for a request it rejected before running a function.
#[derive(Deserialize)]
struct RejectionBody {
    code: String,
    message: String,
}

fn http_error(function: &'static str, status: u16, body: &[u8]) -> Error {
    if let Ok(RejectionBody { code, message }) = serde_json::from_slice(body) {
        return Error::Http { function, status, code: Some(code), message };
    }
    let text = String::from_utf8_lossy(body);
    let message = truncate(text.trim(), MAX_HTTP_MESSAGE_BYTES).to_owned();
    Error::Http { function, status, code: None, message }
}

/// The longest prefix of `text` that fits in `limit` bytes without splitting a character.
fn truncate(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::truncate;

    #[test]
    fn truncates_on_a_character_boundary() {
        assert_eq!(truncate("héllo", 2), "h");
        assert_eq!(truncate("héllo", 3), "hé");
        assert_eq!(truncate("hello", 10), "hello");
    }
}
