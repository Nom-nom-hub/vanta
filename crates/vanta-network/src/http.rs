//! HTTP/1.1 request serialization and response parsing with bounds.

use std::io::BufRead;

use crate::error::NetworkError;

/// Supported request methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    /// `GET`
    Get,
    /// `HEAD`
    Head,
    /// `POST`
    Post,
    /// `PUT`
    Put,
    /// `DELETE`
    Delete,
    /// `OPTIONS`
    Options,
}

impl Method {
    /// Wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Options => "OPTIONS",
        }
    }

    /// Parses a method token.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b"GET" => Some(Self::Get),
            b"HEAD" => Some(Self::Head),
            b"POST" => Some(Self::Post),
            b"PUT" => Some(Self::Put),
            b"DELETE" => Some(Self::Delete),
            b"OPTIONS" => Some(Self::Options),
            _ => None,
        }
    }

    /// True for methods that are safe to retry after a stale keep-alive socket.
    #[must_use]
    pub const fn is_idempotent(self) -> bool {
        matches!(self, Self::Get | Self::Head)
    }
}

/// One header. Names are stored in the case given by the sender; lookup is
/// ASCII case-insensitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Header name.
    pub name: String,
    /// Header value without surrounding optional whitespace.
    pub value: String,
}

/// Ordered, case-insensitive header list that permits duplicate names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    entries: Vec<Header>,
}

impl Headers {
    /// Creates an empty list.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Appends a header after validating its name and value.
    ///
    /// # Errors
    /// Returns `InvalidHeader` for control characters, invalid token names,
    /// or values containing CR/LF/NUL.
    pub fn append(
        &mut self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<(), NetworkError> {
        let name = name.into();
        let value = value.into();
        validate_header_name(&name)?;
        validate_header_value(&name, &value)?;
        self.entries.push(Header { name, value });
        Ok(())
    }

    /// Sets a header, replacing all previous values with that name.
    pub fn set(
        &mut self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<(), NetworkError> {
        let name = name.into();
        let value = value.into();
        validate_header_name(&name)?;
        validate_header_value(&name, &value)?;
        self.remove(&name);
        self.entries.push(Header { name, value });
        Ok(())
    }

    /// Removes all headers with the given name (case-insensitive).
    pub fn remove(&mut self, name: &str) {
        self.entries
            .retain(|header| !header.name.eq_ignore_ascii_case(name));
    }

    /// Gets the first header value for a name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value.as_str())
    }

    /// Gets all values for a header name in order.
    #[must_use]
    pub fn get_all(&self, name: &str) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value.as_str())
            .collect()
    }

    /// Returns true when a header exists.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Iterates over headers in wire order.
    pub fn iter(&self) -> impl Iterator<Item = &Header> {
        self.entries.iter()
    }

    /// Appends a header already validated by the HTTP parser.
    pub(crate) fn append_trusted(&mut self, name: String, value: String) {
        self.entries.push(Header { name, value });
    }

    /// Number of header lines.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no headers are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

fn validate_header_name(name: &str) -> Result<(), NetworkError> {
    if name.is_empty() || !name.bytes().all(is_token_byte) {
        return Err(NetworkError::InvalidHeader {
            name: name.chars().take(40).collect(),
            reason: "invalid header name".to_string(),
        });
    }
    Ok(())
}

fn validate_header_value(name: &str, value: &str) -> Result<(), NetworkError> {
    if value
        .bytes()
        .any(|b| b == b'\r' || b == b'\n' || b == 0 || (b < 0x20 && b != b'\t') || b >= 0x7f)
    {
        return Err(NetworkError::InvalidHeader {
            name: name.to_string(),
            reason: "header value contains a forbidden character".to_string(),
        });
    }
    Ok(())
}

/// Request limits used while writing and reading.
#[derive(Debug, Clone, Copy)]
pub struct HttpLimits {
    /// Maximum response head bytes (status line plus headers).
    pub max_head_bytes: usize,
    /// Maximum response header count.
    pub max_headers: usize,
    /// Maximum single header line bytes.
    pub max_header_line_bytes: usize,
    /// Maximum decoded and encoded response body bytes.
    pub max_body_bytes: usize,
}

impl Default for HttpLimits {
    fn default() -> Self {
        Self {
            max_head_bytes: 64 * 1024,
            max_headers: 100,
            max_header_line_bytes: 16 * 1024,
            max_body_bytes: 8 * 1024 * 1024,
        }
    }
}

/// Parsed HTTP response status line and headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseHead {
    /// HTTP version, e.g. `HTTP/1.1`.
    pub version: String,
    /// Status code.
    pub status: u16,
    /// Reason phrase (may be empty).
    pub reason: String,
    /// Response headers.
    pub headers: Headers,
}

/// Fully read wire response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Status line and headers.
    pub head: ResponseHead,
    /// Body bytes still carrying any Content-Encoding.
    pub body: Vec<u8>,
    /// Whether the connection can be reused after this response.
    pub keep_alive: bool,
}

impl HttpResponse {
    /// Status code.
    #[must_use]
    pub const fn status(&self) -> u16 {
        self.head.status
    }

    /// Response headers.
    #[must_use]
    pub const fn headers(&self) -> &Headers {
        &self.head.headers
    }
}

/// Serializes request line, headers, and optional body.
///
/// Adds `Host`, `Connection: keep-alive`, and `Content-Length` only when the
/// caller did not supply them. Rejects CR/LF injection through the target.
pub fn encode_request(
    method: Method,
    target: &str,
    host_header: &str,
    headers: &Headers,
    body: Option<&[u8]>,
) -> Result<Vec<u8>, NetworkError> {
    if target
        .bytes()
        .any(|b| b == b'\r' || b == b'\n' || b == b' ' || b == 0)
    {
        return Err(NetworkError::Protocol {
            message: "request target contains invalid characters".to_string(),
        });
    }
    validate_header_name("Host")?;
    validate_header_value("Host", host_header)?;
    if headers.contains("Transfer-Encoding") {
        return Err(NetworkError::InvalidHeader {
            name: "Transfer-Encoding".to_string(),
            reason: "Transfer-Encoding is not supported on requests".to_string(),
        });
    }
    for forbidden in ["Proxy-Connection", "Keep-Alive", "TE", "Trailer", "Upgrade"] {
        if headers.contains(forbidden) {
            return Err(NetworkError::InvalidHeader {
                name: forbidden.to_string(),
                reason: "hop-by-hop request header is not allowed".to_string(),
            });
        }
    }
    if let Some(host) = headers.get("Host")
        && !host.eq_ignore_ascii_case(host_header)
    {
        return Err(NetworkError::InvalidHeader {
            name: "Host".to_string(),
            reason: "Host header must match the request URL".to_string(),
        });
    }
    if let Some(length) = headers.get("Content-Length") {
        let expected = body.map_or(0, <[u8]>::len);
        let matches = length
            .trim()
            .parse::<usize>()
            .is_ok_and(|value| value == expected);
        if !matches {
            return Err(NetworkError::InvalidHeader {
                name: "Content-Length".to_string(),
                reason: "Content-Length does not match request body".to_string(),
            });
        }
    }
    let mut out = Vec::with_capacity(256 + body.map_or(0, <[u8]>::len));
    out.extend_from_slice(method.as_str().as_bytes());
    out.push(b' ');
    out.extend_from_slice(target.as_bytes());
    out.extend_from_slice(b" HTTP/1.1\r\n");
    if !headers.contains("Host") {
        write_header(&mut out, "Host", host_header);
    }
    for header in headers.iter() {
        write_header(&mut out, &header.name, &header.value);
    }
    if let Some(body) = body {
        if !headers.contains("Content-Length") && !headers.contains("Transfer-Encoding") {
            write_header(&mut out, "Content-Length", &body.len().to_string());
        }
        if !headers.contains("Connection") {
            write_header(&mut out, "Connection", "keep-alive");
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(body);
    } else {
        if !headers.contains("Connection") {
            write_header(&mut out, "Connection", "keep-alive");
        }
        out.extend_from_slice(b"\r\n");
    }
    Ok(out)
}

fn write_header(out: &mut Vec<u8>, name: &str, value: &str) {
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(b": ");
    out.extend_from_slice(value.as_bytes());
    out.extend_from_slice(b"\r\n");
}

fn read_line_limited<R: BufRead>(
    reader: &mut R,
    max_line: usize,
    total_read: &mut usize,
    max_head: usize,
) -> Result<Option<Vec<u8>>, NetworkError> {
    let mut line = Vec::new();
    loop {
        let available = reader
            .fill_buf()
            .map_err(|error| map_io("reading response head", &error))?;
        if available.is_empty() {
            if line.is_empty() {
                return Ok(None);
            }
            return Err(NetworkError::Protocol {
                message: "unexpected EOF in response head".to_string(),
            });
        }
        let newline = available.iter().position(|&b| b == b'\n');
        let take = newline.map_or(available.len(), |index| index + 1);
        if line.len() + take > max_line {
            return Err(NetworkError::HeaderLimit {
                limit: max_line,
                what: "header line",
            });
        }
        *total_read += take;
        if *total_read > max_head {
            return Err(NetworkError::HeaderLimit {
                limit: max_head,
                what: "head",
            });
        }
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if newline.is_some() {
            return Ok(Some(line));
        }
    }
}

fn trim_crlf(mut line: Vec<u8>, what: &str) -> Result<String, NetworkError> {
    if line.ends_with(b"\r\n") {
        line.truncate(line.len() - 2);
    } else {
        // Accept bare LF only if it is clearly present; reject overlong or
        // truncated lines. HTTP/1.1 senders must use CRLF.
        if line.ends_with(b"\n") {
            line.pop();
        }
        return Err(NetworkError::Protocol {
            message: format!("{what} line does not end with CRLF"),
        });
    }
    String::from_utf8(line).map_err(|_| NetworkError::Protocol {
        message: format!("{what} contains non-UTF-8 bytes"),
    })
}

fn map_io(stage: &'static str, error: &std::io::Error) -> NetworkError {
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => NetworkError::Timeout {
            stage,
            timeout_ms: 0,
        },
        _ => NetworkError::Io {
            stage,
            message: error.to_string(),
        },
    }
}

/// Reads an HTTP/1.x response head, skipping informational 1xx responses.
///
/// # Errors
/// Returns typed header-limit, protocol, timeout, or I/O errors.
pub fn read_response_head<R: BufRead>(
    reader: &mut R,
    limits: &HttpLimits,
) -> Result<ResponseHead, NetworkError> {
    let mut skipped = 0usize;
    let mut heads_used = 0usize;
    loop {
        let mut total = 0usize;
        let remaining_head = limits.max_head_bytes.saturating_sub(heads_used);
        let first = read_line_limited(
            reader,
            limits.max_header_line_bytes,
            &mut total,
            remaining_head,
        )?
        .ok_or_else(|| NetworkError::Protocol {
            message: "empty response".to_string(),
        })?;
        let status_line = trim_crlf(first, "status")?;
        let mut parts = status_line.splitn(3, ' ');
        let version = parts.next().unwrap_or_default();
        if version != "HTTP/1.1" && version != "HTTP/1.0" {
            return Err(NetworkError::Protocol {
                message: format!("unsupported HTTP version '{version}'"),
            });
        }
        let code = parts.next().ok_or_else(|| NetworkError::Protocol {
            message: "status line missing code".to_string(),
        })?;
        if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err(NetworkError::Protocol {
                message: "invalid status code".to_string(),
            });
        }
        let status: u16 = code.parse().map_err(|_| NetworkError::Protocol {
            message: "invalid status code".to_string(),
        })?;
        if !(100..=599).contains(&status) {
            return Err(NetworkError::Protocol {
                message: format!("status code {status} out of range"),
            });
        }
        let reason = parts.next().unwrap_or_default().to_string();
        let mut headers = Headers::new();
        loop {
            let line = read_line_limited(
                reader,
                limits.max_header_line_bytes,
                &mut total,
                limits.max_head_bytes.saturating_sub(heads_used),
            )?
            .ok_or_else(|| NetworkError::Protocol {
                message: "unexpected EOF in headers".to_string(),
            })?;
            let text = trim_crlf(line, "header")?;
            if text.is_empty() {
                break;
            }
            if text.starts_with(' ') || text.starts_with('\t') {
                return Err(NetworkError::Protocol {
                    message: "obsolete header line folding is rejected".to_string(),
                });
            }
            let Some((name, value)) = text.split_once(':') else {
                return Err(NetworkError::Protocol {
                    message: "header line missing ':'".to_string(),
                });
            };
            if headers.len() >= limits.max_headers {
                return Err(NetworkError::HeaderLimit {
                    limit: limits.max_headers,
                    what: "header count",
                });
            }
            let value = value.trim_matches(|c: char| c == ' ' || c == '\t');
            headers.append(name.to_string(), value.to_string())?;
        }
        heads_used = heads_used.saturating_add(total);
        if (100..200).contains(&status) {
            skipped += 1;
            if skipped > 4 || status == 101 {
                return Err(NetworkError::Protocol {
                    message: format!("unsupported informational response {status}"),
                });
            }
            continue;
        }
        return Ok(ResponseHead {
            version: version.to_string(),
            status,
            reason,
            headers,
        });
    }
}

/// Reads the response body according to framing headers and limits.
///
/// `head` must already be read from the same stream. `request_method` is
/// used to suppress bodies for HEAD. Enforces `limits.max_body_bytes` on both
/// the encoded and decoded body.
///
/// # Errors
/// Returns protocol, body-limit, timeout, or I/O errors.
pub fn read_response_body<R: BufRead>(
    reader: &mut R,
    head: &ResponseHead,
    request_method: Method,
    limits: &HttpLimits,
) -> Result<HttpResponse, NetworkError> {
    let headers = &head.headers;
    let no_body_status = request_method == Method::Head || head.status == 204 || head.status == 304;
    let connection_values = headers.get_all("Connection");
    let connection_tokens: Vec<String> = connection_values
        .iter()
        .flat_map(|value| value.split(','))
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect();
    let has_close = connection_tokens.iter().any(|token| token == "close");
    let has_keep_alive = connection_tokens.iter().any(|token| token == "keep-alive");
    let mut keep_alive = if head.version == "HTTP/1.1" {
        !has_close
    } else {
        has_keep_alive && !has_close
    };

    let transfer_values = headers.get_all("Transfer-Encoding");
    let content_lengths = headers.get_all("Content-Length");
    if no_body_status {
        if !transfer_values.is_empty() {
            return Err(NetworkError::Protocol {
                message: "Transfer-Encoding is not valid on a bodyless response".to_string(),
            });
        }
        for value in &content_lengths {
            let value = value.trim();
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(NetworkError::Protocol {
                    message: "invalid Content-Length on bodyless response".to_string(),
                });
            }
        }
        if head.status == 204 && !content_lengths.is_empty() {
            return Err(NetworkError::Protocol {
                message: "204 response must not include Content-Length".to_string(),
            });
        }
    }
    let body_bytes = if no_body_status {
        Vec::new()
    } else if !transfer_values.is_empty() {
        let tokens: Vec<String> = transfer_values
            .iter()
            .flat_map(|value| value.split(','))
            .map(|token| token.trim().to_ascii_lowercase())
            .filter(|token| !token.is_empty())
            .collect();
        if tokens.is_empty() || tokens.last().map(String::as_str) != Some("chunked") {
            return Err(NetworkError::Protocol {
                message: "Transfer-Encoding must end in chunked".to_string(),
            });
        }
        if tokens.len() != 1 {
            return Err(NetworkError::Protocol {
                message: "stacked Transfer-Encoding codings are not supported".to_string(),
            });
        }
        if !content_lengths.is_empty() {
            return Err(NetworkError::Protocol {
                message: "both Transfer-Encoding and Content-Length are present".to_string(),
            });
        }
        read_chunked(reader, limits)?
    } else if !content_lengths.is_empty() {
        let first = content_lengths[0].trim();
        if content_lengths.iter().any(|value| value.trim() != first) {
            return Err(NetworkError::Protocol {
                message: "conflicting Content-Length headers".to_string(),
            });
        }
        if first.is_empty() || !first.bytes().all(|b| b.is_ascii_digit()) {
            return Err(NetworkError::Protocol {
                message: "invalid Content-Length".to_string(),
            });
        }
        let length: usize = first.parse().map_err(|_| NetworkError::Protocol {
            message: "Content-Length overflow".to_string(),
        })?;
        if length > limits.max_body_bytes {
            return Err(NetworkError::BodyLimit {
                limit: limits.max_body_bytes,
                stage: "encoded",
            });
        }
        let mut body = vec![0u8; length];
        reader
            .read_exact(&mut body)
            .map_err(|error| map_io("reading response body", &error))?;
        body
    } else {
        if head.version == "HTTP/1.1" && !has_close {
            return Err(NetworkError::Protocol {
                message: "response has no Content-Length or chunked framing".to_string(),
            });
        }
        keep_alive = false;
        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let read = reader
                .read(&mut chunk)
                .map_err(|error| map_io("reading response body", &error))?;
            if read == 0 {
                break;
            }
            if body.len() + read > limits.max_body_bytes {
                return Err(NetworkError::BodyLimit {
                    limit: limits.max_body_bytes,
                    stage: "encoded",
                });
            }
            body.extend_from_slice(&chunk[..read]);
        }
        body
    };
    Ok(HttpResponse {
        head: head.clone(),
        body: body_bytes,
        keep_alive,
    })
}

fn read_chunked<R: BufRead>(reader: &mut R, limits: &HttpLimits) -> Result<Vec<u8>, NetworkError> {
    let mut body = Vec::new();
    let mut total_lines = 0usize;
    loop {
        let mut line_total = 0usize;
        let line = read_line_limited(reader, 4096, &mut line_total, limits.max_head_bytes)?
            .ok_or_else(|| NetworkError::Protocol {
                message: "unexpected EOF in chunked body".to_string(),
            })?;
        total_lines += 1;
        if total_lines > 200_000 {
            return Err(NetworkError::Protocol {
                message: "too many chunk lines".to_string(),
            });
        }
        let text = trim_crlf(line, "chunk size")?;
        let size_text = text.split(';').next().unwrap_or_default().trim();
        if size_text.is_empty()
            || size_text.len() > 16
            || !size_text.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(NetworkError::Protocol {
                message: "invalid chunk size".to_string(),
            });
        }
        let size = usize::from_str_radix(size_text, 16).map_err(|_| NetworkError::Protocol {
            message: "chunk size overflow".to_string(),
        })?;
        if size == 0 {
            // Trailer section until an empty line; share the head budget.
            let mut trailer_total = 0usize;
            let mut trailer_lines = 0usize;
            loop {
                let trailer = read_line_limited(
                    reader,
                    limits.max_header_line_bytes,
                    &mut trailer_total,
                    limits.max_head_bytes,
                )?
                .ok_or_else(|| NetworkError::Protocol {
                    message: "unexpected EOF in chunk trailers".to_string(),
                })?;
                trailer_lines += 1;
                if trailer_lines > limits.max_headers {
                    return Err(NetworkError::HeaderLimit {
                        limit: limits.max_headers,
                        what: "trailer count",
                    });
                }
                let trailer_text = trim_crlf(trailer, "trailer")?;
                if trailer_text.is_empty() {
                    return Ok(body);
                }
            }
        }
        let new_len = body
            .len()
            .checked_add(size)
            .ok_or(NetworkError::BodyLimit {
                limit: limits.max_body_bytes,
                stage: "encoded",
            })?;
        if new_len > limits.max_body_bytes {
            return Err(NetworkError::BodyLimit {
                limit: limits.max_body_bytes,
                stage: "encoded",
            });
        }
        let start = body.len();
        body.resize(new_len, 0);
        reader
            .read_exact(&mut body[start..new_len])
            .map_err(|error| map_io("reading chunk data", &error))?;
        let mut crlf = [0u8; 2];
        reader
            .read_exact(&mut crlf)
            .map_err(|error| map_io("reading chunk terminator", &error))?;
        if &crlf != b"\r\n" {
            return Err(NetworkError::Protocol {
                message: "chunk data is not followed by CRLF".to_string(),
            });
        }
    }
}
