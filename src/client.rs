mod error;
mod response;

use std::error::Error as StdError;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

pub use error::{ApplicationError, Error, TransportError};
use reqwest::header::CONTENT_TYPE;

use crate::request::{ActionRequest, MutationRequest, QueryRequest, Request};
use crate::value::Value;

/// Sent with every request, so deployment logs can tell this client apart.
const USER_AGENT: &str = concat!("rust-convex/", env!("CARGO_PKG_VERSION"));

/// A stateless client for one Convex deployment's HTTP API.
///
/// Each call is one `POST` to the deployment's `/api/query`, `/api/mutation`, or `/api/action`
/// endpoint with Convex's lossless value encoding. Nothing runs in the background and nothing is
/// retried, so a short-lived program can make one call and exit. Calls need a Tokio runtime.
///
/// Configuration methods return a new client value. Clones share one connection pool, so
/// deriving a client with another token or deadline is cheap.
///
/// ```no_run
/// use std::time::Duration;
///
/// use rust_convex::Client;
///
/// let client = Client::new("https://happy-otter-123.convex.cloud")?
///     .with_auth_token("eyJhbGciOi…")
///     .with_timeout(Duration::from_secs(30));
/// # Ok::<(), rust_convex::ClientBuildError>(())
/// ```
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    deployment_url: Arc<str>,
    auth_token: Option<Arc<str>>,
    timeout: Option<Duration>,
}

impl Client {
    /// A client for the deployment at `deployment_url`, without authentication or a deadline.
    ///
    /// The URL must be absolute `http` or `https`, without a query or fragment. Trailing slashes
    /// are ignored, and a path is kept as a prefix for self-hosted deployments behind one.
    ///
    /// # Errors
    ///
    /// Returns a [`ClientBuildError`] for an invalid URL, or when the HTTP client cannot be
    /// created on this system.
    pub fn new(deployment_url: &str) -> Result<Self, ClientBuildError> {
        let deployment_url = normalize_deployment_url(deployment_url)?;
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .map_err(|error| ClientBuildError { reason: BuildFailure::Http(error) })?;
        Ok(Self {
            http,
            deployment_url: Arc::from(deployment_url),
            auth_token: None,
            timeout: None,
        })
    }

    /// This client, sending `Authorization: Bearer <token>` on every call.
    ///
    /// The token is never included in `Debug` output or errors.
    #[must_use]
    pub fn with_auth_token(self, token: impl Into<String>) -> Self {
        Self { auth_token: Some(Arc::from(token.into())), ..self }
    }

    /// This client, sending no `Authorization` header.
    #[must_use]
    pub fn without_auth_token(self) -> Self {
        Self { auth_token: None, ..self }
    }

    /// This client, failing any call that takes longer than `timeout` from connecting to reading
    /// the whole response.
    ///
    /// Without a deadline a call waits as long as the deployment takes; an action can run for
    /// minutes. A call that exceeds its deadline fails with [`Error::Transport`], and a mutation
    /// or action may still complete on the server.
    #[must_use]
    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout: Some(timeout), ..self }
    }

    /// The deployment URL, without trailing slashes.
    #[must_use]
    pub fn deployment_url(&self) -> &str {
        &self.deployment_url
    }

    /// Runs a query and decodes its result.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] when the arguments cannot be encoded, the request does not complete,
    /// the function fails, or the result does not match `R::Output`.
    pub async fn query<R: QueryRequest>(&self, request: &R) -> Result<R::Output, Error> {
        self.call("query", request).await
    }

    /// Runs a mutation and decodes its result.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] when the arguments cannot be encoded, the request does not complete,
    /// the function fails, or the result does not match `R::Output`. After a transport error the
    /// mutation may still have committed.
    pub async fn mutation<R: MutationRequest>(&self, request: &R) -> Result<R::Output, Error> {
        self.call("mutation", request).await
    }

    /// Runs an action and decodes its result.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] when the arguments cannot be encoded, the request does not complete,
    /// the function fails, or the result does not match `R::Output`. After a transport error the
    /// action may still have run.
    pub async fn action<R: ActionRequest>(&self, request: &R) -> Result<R::Output, Error> {
        self.call("action", request).await
    }

    async fn call<R: Request>(&self, endpoint: &str, request: &R) -> Result<R::Output, Error> {
        let function = R::PATH;
        let body = request_body(function, &request.encode())
            .map_err(|source| Error::Encode { function, source })?;
        let mut post = self
            .http
            .post(format!("{}/api/{endpoint}", self.deployment_url))
            .header(CONTENT_TYPE, "application/json")
            .body(body);
        if let Some(token) = &self.auth_token {
            post = post.bearer_auth(token);
        }
        if let Some(timeout) = self.timeout {
            post = post.timeout(timeout);
        }
        let transport = |inner| Error::Transport { function, source: TransportError { inner } };
        let response = post.send().await.map_err(transport)?;
        let status = response.status().as_u16();
        let body = response.bytes().await.map_err(transport)?;
        response::interpret(function, status, &body)
    }
}

/// The JSON body the official HTTP client sends: the arguments in a one-element array, in
/// Convex's lossless encoding.
fn request_body(function: &str, arguments: &Value) -> Result<String, crate::EncodeError> {
    let path = Value::String(function.to_owned()).to_json()?;
    let arguments = arguments.to_json()?;
    Ok(format!(r#"{{"path":{path},"format":"convex_encoded_json","args":[{arguments}]}}"#))
}

/// The deployment URL without trailing slashes, after checking it can prefix `/api/...`.
fn normalize_deployment_url(deployment_url: &str) -> Result<String, ClientBuildError> {
    let invalid = |reason| ClientBuildError { reason: BuildFailure::InvalidUrl(reason) };
    let url = reqwest::Url::parse(deployment_url).map_err(|_| invalid("not an absolute URL"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(invalid("the scheme must be http or https"));
    }
    if url.query().is_some() {
        return Err(invalid("a query is not allowed"));
    }
    if url.fragment().is_some() {
        return Err(invalid("a fragment is not allowed"));
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

impl fmt::Debug for Client {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Client")
            .field("deployment_url", &self.deployment_url)
            .field("auth_token", &self.auth_token.as_ref().map(|_| "<redacted>"))
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

/// Why a [`Client`] could not be created.
#[derive(Debug)]
pub struct ClientBuildError {
    reason: BuildFailure,
}

#[derive(Debug)]
enum BuildFailure {
    InvalidUrl(&'static str),
    Http(reqwest::Error),
}

impl fmt::Display for ClientBuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.reason {
            BuildFailure::InvalidUrl(reason) => {
                write!(formatter, "invalid deployment URL: {reason}")
            }
            BuildFailure::Http(_) => formatter.write_str("the HTTP client could not be created"),
        }
    }
}

impl StdError for ClientBuildError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match &self.reason {
            BuildFailure::InvalidUrl(_) => None,
            BuildFailure::Http(error) => Some(error),
        }
    }
}
