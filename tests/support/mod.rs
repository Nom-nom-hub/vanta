//! Local-only HTTP test server used by Phase 7 integration tests.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// One request observed by the local test server.
#[derive(Debug, Clone)]
pub struct RecordedRequest {
    /// HTTP method.
    pub method: String,
    /// Request target.
    pub target: String,
    /// Header pairs in wire order.
    pub headers: Vec<(String, String)>,
    /// Request body.
    pub body: Vec<u8>,
}

impl RecordedRequest {
    /// First header value with this ASCII case-insensitive name.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Local HTTP/1.1 keep-alive test server bound to 127.0.0.1.
pub struct TestServer {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    accept_handle: Option<JoinHandle<()>>,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    connections: Arc<AtomicUsize>,
}

impl TestServer {
    /// Starts a server with a handler that receives the request and index.
    pub fn http<F>(handler: F) -> Self
    where
        F: Fn(&RecordedRequest, usize) -> Vec<u8> + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test listener");
        listener
            .set_nonblocking(true)
            .expect("set listener nonblocking");
        let addr = listener.local_addr().expect("listener address");
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let connections = Arc::new(AtomicUsize::new(0));
        let handler = Arc::new(handler);
        let stop_thread = stop.clone();
        let requests_thread = requests.clone();
        let connections_thread = connections.clone();
        let accept_handle = thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        connections_thread.fetch_add(1, Ordering::SeqCst);
                        let handler = handler.clone();
                        let requests = requests_thread.clone();
                        let stop = stop_thread.clone();
                        thread::spawn(move || {
                            serve_connection(stream, handler, requests, stop);
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            stop,
            accept_handle: Some(accept_handle),
            requests,
            connections,
        }
    }

    /// Server port.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Builds an absolute URL on this server.
    #[must_use]
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.addr.port(), path)
    }

    /// Requests recorded so far.
    #[must_use]
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().expect("request log lock").clone()
    }

    /// Number of accepted TCP connections.
    #[must_use]
    pub fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.accept_handle.take() {
            let _ = handle.join();
        }
    }
}

/// Builds a simple HTTP/1.1 response with `Content-Length`.
#[must_use]
pub fn reply(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Status",
    };
    let mut out = format!("HTTP/1.1 {status} {reason}\r\n");
    let mut has_length = false;
    let mut has_connection = false;
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("Content-Length") {
            has_length = true;
        }
        if name.eq_ignore_ascii_case("Connection") {
            has_connection = true;
        }
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    if !has_length && status != 204 && status != 304 {
        out.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if !has_connection {
        out.push_str("Connection: keep-alive\r\n");
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn serve_connection<F>(
    stream: TcpStream,
    handler: Arc<F>,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    stop: Arc<AtomicBool>,
) where
    F: Fn(&RecordedRequest, usize) -> Vec<u8> + Send + Sync + 'static,
{
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let reader_stream = match stream.try_clone() {
        Ok(clone) => clone,
        Err(_) => return,
    };
    let mut reader = BufReader::new(reader_stream);
    let mut writer = stream;
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let request = match read_request(&mut reader) {
            Ok(Some(request)) => request,
            Ok(None) | Err(_) => break,
        };
        let index = {
            let mut log = requests.lock().expect("request log lock");
            log.push(request.clone());
            log.len() - 1
        };
        let response = handler(&request, index);
        let close_response = contains_ascii_case(&response, b"connection: close");
        if writer.write_all(&response).is_err() || writer.flush().is_err() {
            break;
        }
        let close_request = request
            .header("Connection")
            .is_some_and(|value| value.to_ascii_lowercase().contains("close"));
        if close_request || close_response {
            break;
        }
    }
}

fn contains_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(a, b)| a.to_ascii_lowercase() == *b)
    })
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Result<Option<RecordedRequest>, ()> {
    let mut line = Vec::new();
    let read = reader.read_until(b'\n', &mut line).map_err(|_| ())?;
    if read == 0 {
        return Ok(None);
    }
    if line.len() > 16 * 1024 || !line.ends_with(b"\r\n") {
        return Err(());
    }
    line.truncate(line.len() - 2);
    let start = String::from_utf8(line).map_err(|_| ())?;
    let mut parts = start.split(' ');
    let method = parts.next().ok_or(())?.to_string();
    let target = parts.next().ok_or(())?.to_string();
    let _version = parts.next().ok_or(())?;
    let mut headers = Vec::new();
    loop {
        let mut header_line = Vec::new();
        let read = reader.read_until(b'\n', &mut header_line).map_err(|_| ())?;
        if read == 0 || header_line.len() > 16 * 1024 || !header_line.ends_with(b"\r\n") {
            return Err(());
        }
        header_line.truncate(header_line.len() - 2);
        if header_line.is_empty() {
            break;
        }
        let text = String::from_utf8(header_line).map_err(|_| ())?;
        let (name, value) = text.split_once(':').ok_or(())?;
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
    let content_length = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("Content-Length"))
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > 1024 * 1024 {
        return Err(());
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).map_err(|_| ())?;
    }
    Ok(Some(RecordedRequest {
        method,
        target,
        headers,
        body,
    }))
}
