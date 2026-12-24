use crate::codec::{Decode, Encode};

/// A call to one Convex function: its path, its arguments, and the type of its result.
///
/// `convex-rust-codegen` generates one request struct per public function in a contract. The
/// struct's fields are the arguments; [`Encode::encode`] produces the argument object, and
/// constructing a request performs no I/O. Each request also implements exactly one of
/// [`QueryRequest`], [`MutationRequest`], or [`ActionRequest`], which decide the
/// [`Client`](crate::Client) method that accepts it.
///
/// Implementing these traits by hand is possible but unchecked: nothing proves a handwritten path,
/// argument encoding, or `Output` matches the backend.
pub trait Request: Encode {
    /// The function's exact Convex path, such as `events:list` or `admin/users:list`.
    const PATH: &'static str;

    /// The decoded result. A function returning `null` or nothing has the output `()`.
    type Output: Decode;
}

/// A request for a Convex query, accepted by [`Client::query`](crate::Client::query).
pub trait QueryRequest: Request {}

/// A request for a Convex mutation, accepted by [`Client::mutation`](crate::Client::mutation).
pub trait MutationRequest: Request {}

/// A request for a Convex action, accepted by [`Client::action`](crate::Client::action).
pub trait ActionRequest: Request {}
