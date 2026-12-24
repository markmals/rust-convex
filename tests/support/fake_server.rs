//! A blocking HTTP/1.1 server that answers with canned responses and records what it receives.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use rust_convex::Value;

/// Bounds how long a connection that never finishes its request can hold the server.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// One answer from the server. Responses are used in the order they were configured.
#[derive(Debug, Clone)]
pub(crate) struct CannedResponse {
    status: u16,
    body: String,
    content_type: Option<&'static str>,
    delay: Duration,
}

impl CannedResponse {
    /// A response without a `Content-Type` header.
    pub(crate) fn new(status: u16, body: impl Into<String>) -> Self {
        Self { status, body: body.into(), content_type: None, delay: Duration::ZERO }
    }

    pub(crate) fn json(status: u16, body: impl Into<String>) -> Self {
        Self { content_type: Some("application/json"), ..Self::new(status, body) }
    }

    pub(crate) fn text(status: u16, body: impl Into<String>) -> Self {
        Self { content_type: Some("text/plain; charset=utf-8"), ..Self::new(status, body) }
    }

    /// This response, sent only after `delay` has passed since the request arrived.
    pub(crate) fn delayed(self, delay: Duration) -> Self {
        Self { delay, ..self }
    }
}

/// A request as the server received it.
#[derive(Debug, Clone)]
pub(crate) struct RecordedRequest {
    pub(crate) method: String,
    pub(crate) path: String,
    headers: Vec<(String, String)>,
    pub(crate) body: String,
}

impl RecordedRequest {
    /// The value of the header `name`, compared case-insensitively.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// The body parsed as Convex-encoded JSON.
    pub(crate) fn body_value(&self) -> Value {
        Value::from_json(&self.body).unwrap_or_else(|error| {
            panic!("request body {:?} is not Convex-encoded JSON: {error}", self.body)
        })
    }
}

/// A server on `127.0.0.1` that runs on its own thread until dropped.
///
/// A request that arrives after every canned response is used gets a 500, so an unexpected call
/// fails the test instead of hanging it.
pub(crate) struct FakeServer {
    address: SocketAddr,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    stopping: Arc<AtomicBool>,
}

impl FakeServer {
    pub(crate) fn start(responses: Vec<CannedResponse>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
        let address = listener.local_addr().expect("read the bound address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        let recorder = Arc::clone(&requests);
        let stop_signal = Arc::clone(&stopping);
        thread::spawn(move || serve(&listener, responses, &recorder, &stop_signal));
        Self { address, requests, stopping }
    }

    /// The server's base URL, without a trailing slash.
    pub(crate) fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Every request received so far, in arrival order.
    pub(crate) fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(crate) fn only_request(&self) -> RecordedRequest {
        let mut requests = self.requests();
        assert_eq!(requests.len(), 1, "expected exactly one request, received {requests:#?}");
        requests.remove(0)
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the flag. Not joined: a delayed response may still be
        // sleeping, and the test that used it has finished.
        drop(TcpStream::connect(self.address));
    }
}

/// A URL on `127.0.0.1` where nothing is listening.
pub(crate) fn unused_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let address = listener.local_addr().expect("read the bound address");
    drop(listener);
    format!("http://{address}")
}

fn serve(
    listener: &TcpListener,
    responses: Vec<CannedResponse>,
    requests: &Mutex<Vec<RecordedRequest>>,
    stopping: &AtomicBool,
) {
    let mut responses = responses.into_iter();
    for stream in listener.incoming() {
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        let Ok(mut stream) = stream else { continue };
        let Ok(request) = read_request(&stream) else { continue };
        // Recorded before answering, so a client that has its response sees the record.
        requests.lock().unwrap_or_else(PoisonError::into_inner).push(request);
        let response = responses
            .next()
            .unwrap_or_else(|| CannedResponse::text(500, "the fake server has no response left"));
        // A client that gave up (a deadline test) closes the socket; failing to answer it is fine.
        drop(write_response(&mut stream, &response));
    }
}

fn read_request(stream: &TcpStream) -> io::Result<RecordedRequest> {
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let headers = read_headers(&mut reader)?;
    let length = match find_header(&headers, "content-length") {
        Some(length) => {
            length.parse().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?
        }
        None => 0,
    };
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8(body)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(RecordedRequest { method, path, headers, body })
}

fn read_headers(reader: &mut impl BufRead) -> io::Result<Vec<(String, String)>> {
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            return Ok(headers);
        }
        let (name, value) = line.split_once(':').ok_or(io::ErrorKind::InvalidData)?;
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
}

fn write_response(stream: &mut TcpStream, response: &CannedResponse) -> io::Result<()> {
    thread::sleep(response.delay);
    let mut head = format!(
        "HTTP/1.1 {} Canned\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        response.body.len()
    );
    if let Some(content_type) = response.content_type {
        head.push_str("Content-Type: ");
        head.push_str(content_type);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}

fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
}
