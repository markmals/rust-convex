use std::error::Error as StdError;
use std::fmt;

use crate::codec::Decode;
use crate::error::{DecodeError, EncodeError};
use crate::value::Value;

/// Why a call to a Convex function failed.
///
/// Every variant names the function's path. Neither the message nor the `Debug` output contains
/// argument values or the authentication token; an `Encode` error keeps the rejected key for code
/// that asks for it with [`EncodeError::key`]. More variants may be added, so keep a wildcard arm
/// when matching.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The function threw a `ConvexError`; its message and data are preserved.
    Application(ApplicationError),
    /// The function failed without application data, for example with an uncaught exception or
    /// arguments its validator rejected.
    #[non_exhaustive]
    Function {
        /// The function's path.
        function: &'static str,
        /// The deployment's error message.
        message: String,
    },
    /// The deployment answered with an HTTP error status, such as 401 for a token it does not
    /// accept or 404 for a deployment that does not exist.
    #[non_exhaustive]
    Http {
        /// The function's path.
        function: &'static str,
        /// The HTTP status code.
        status: u16,
        /// Convex's error code, when the body is a Convex error object.
        code: Option<String>,
        /// Convex's error message, or else the body text, truncated to 4 KiB.
        message: String,
    },
    /// The request did not complete: a connection, TLS, or deadline failure, or a response body
    /// that could not be read. A mutation or action may still have run.
    #[non_exhaustive]
    Transport {
        /// The function's path.
        function: &'static str,
        /// The failure.
        source: TransportError,
    },
    /// The deployment's answer was not a Convex function response.
    #[non_exhaustive]
    InvalidResponse {
        /// The function's path.
        function: &'static str,
        /// What was wrong with the response.
        reason: String,
    },
    /// The arguments could not be encoded, so nothing was sent.
    #[non_exhaustive]
    Encode {
        /// The function's path.
        function: &'static str,
        /// The encoding failure.
        source: EncodeError,
    },
    /// The result did not match the request's `Output`, usually because the deployment no longer
    /// matches the contract the request was generated from.
    #[non_exhaustive]
    Decode {
        /// The function's path.
        function: &'static str,
        /// Where and how the result differs.
        source: DecodeError,
    },
}

impl Error {
    /// The path of the function whose call failed.
    #[must_use]
    pub fn function(&self) -> &'static str {
        match self {
            Error::Application(error) => error.function,
            Error::Function { function, .. }
            | Error::Http { function, .. }
            | Error::Transport { function, .. }
            | Error::InvalidResponse { function, .. }
            | Error::Encode { function, .. }
            | Error::Decode { function, .. } => function,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Application(error) => error.fmt(formatter),
            Error::Function { function, message } => {
                write!(formatter, "`{function}` failed: {message}")
            }
            Error::Http { function, status, code, message } => {
                write!(formatter, "`{function}`: the deployment answered HTTP {status}")?;
                match code {
                    Some(code) => write!(formatter, " ({code}): {message}"),
                    None if message.is_empty() => Ok(()),
                    None => write!(formatter, ": {message}"),
                }
            }
            Error::Transport { function, source } => write!(formatter, "`{function}`: {source}"),
            Error::InvalidResponse { function, reason } => {
                write!(formatter, "`{function}`: the deployment's response is invalid: {reason}")
            }
            Error::Encode { function, source } => {
                write!(formatter, "`{function}`: the arguments could not be encoded: {source}")
            }
            Error::Decode { function, source } => {
                write!(formatter, "`{function}`: the result does not match the contract: {source}")
            }
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Error::Transport { source, .. } => Some(source),
            Error::Encode { source, .. } => Some(source),
            Error::Decode { source, .. } => Some(source),
            Error::Application(_)
            | Error::Function { .. }
            | Error::Http { .. }
            | Error::InvalidResponse { .. } => None,
        }
    }
}

/// A `ConvexError` thrown by a backend function.
///
/// The contract does not describe error payloads, so the caller chooses the type to decode
/// [`data`](ApplicationError::data) as.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplicationError {
    pub(crate) function: &'static str,
    pub(crate) message: String,
    pub(crate) data: Value,
}

impl ApplicationError {
    /// The path of the function that threw.
    #[must_use]
    pub fn function(&self) -> &'static str {
        self.function
    }

    /// The deployment's message for the error.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The error's data, the argument the function passed to `ConvexError`.
    #[must_use]
    pub fn data(&self) -> &Value {
        &self.data
    }

    /// Decodes the error's data as `T`.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when the data does not decode as `T`.
    pub fn decode_data<T: Decode>(&self) -> Result<T, DecodeError> {
        T::decode(self.data.clone())
    }

    /// The error's data, consuming the error.
    #[must_use]
    pub fn into_data(self) -> Value {
        self.data
    }
}

impl fmt::Display for ApplicationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "`{}` threw an application error: {}", self.function, self.message)
    }
}

impl StdError for ApplicationError {}

/// A request that did not complete.
#[derive(Debug)]
pub struct TransportError {
    pub(crate) inner: reqwest::Error,
}

impl TransportError {
    /// Whether the call exceeded the client's deadline.
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        self.inner.is_timeout()
    }

    /// Whether the client could not connect to the deployment.
    #[must_use]
    pub fn is_connect(&self) -> bool {
        self.inner.is_connect()
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_timeout() {
            formatter.write_str("the request exceeded its deadline")
        } else if self.is_connect() {
            formatter.write_str("could not connect to the deployment")
        } else {
            formatter.write_str("the request did not complete")
        }
    }
}

impl StdError for TransportError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.inner)
    }
}
