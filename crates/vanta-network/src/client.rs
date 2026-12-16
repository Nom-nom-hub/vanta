//! Blocking HTTP/1.1 client with connection reuse, redirects, cookies, cache,
//! decompression, limits, and verifying TLS.

use std::collections::HashSet;
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};

use crate::cache::{CacheStatus, HttpCache, request_forbids_cache, request_forbids_store};
use crate::compress::{gunzip, inflate_deflate_body};
use crate::cookie::{CookieContext, CookieJar};
use crate::error::{ErrorClass, NetworkError};
use crate::http::{
    Headers, HttpLimits, HttpResponse, Method, encode_request, read_response_body,
    read_response_head,
};
use crate::tls::TlsConfig;
use crate::url::{Scheme, Url};

/// Client configuration and resource limits.
#[derive(Debug, Clone)]
pub struct ClientOptions {
    /// Maximum time to establish TCP (and TLS) connections per hop.
    pub connect_timeout: Duration,
    /// Maximum idle time for a single socket read/write operation.
    pub read_timeout: Duration,
    /// Overall deadline for one hop including DNS, connect, write, and read.
    pub request_timeout: Duration,
    /// Maximum redirects followed for one request.
    pub max_redirects: usize,
    /// Header and body limits.
    pub limits: HttpLimits,
    /// Maximum idle keep-alive connections kept in the pool.
    pub max_idle_connections: usize,
    /// `User-Agent` sent when the request does not provide one.
    pub user_agent: String,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(5),
            read_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(30),
            max_redirects: 10,
            limits: HttpLimits::default(),
            max_idle_connections: 4,
            user_agent: "VANTA/0.1".to_string(),
        }
    }
}

/// One HTTP request.
#[derive(Debug, Clone)]
pub struct Request {
    /// Request method.
    pub method: Method,
    /// Target URL.
    pub url: Url,
    /// Caller-supplied headers.
    pub headers: Headers,
    /// Optional request body.
    pub body: Option<Vec<u8>>,
    /// SameSite cookie context for this request.
    pub cookie_context: CookieContext,
    /// When false, no stored cookies are sent or accepted for this request
    /// (CORS `credentials: omit` fetch semantics).
    pub send_cookies: bool,
}

impl Request {
    /// Creates a request for a URL string.
    ///
    /// # Errors
    /// Returns a URL parsing error for invalid input.
    pub fn new(method: Method, url: &str) -> Result<Self, NetworkError> {
        Ok(Self {
            method,
            url: Url::parse(url)?,
            headers: Headers::new(),
            body: None,
            cookie_context: CookieContext::default(),
            send_cookies: true,
        })
    }

    /// Creates a GET request.
    ///
    /// # Errors
    /// Returns a URL parsing error for invalid input.
    pub fn get(url: &str) -> Result<Self, NetworkError> {
        Self::new(Method::Get, url)
    }

    /// Adds a header, rejecting CR/LF injection.
    ///
    /// # Errors
    /// Returns `InvalidHeader` for invalid names or values.
    pub fn header(
        mut self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<Self, NetworkError> {
        self.headers.append(name, value)?;
        Ok(self)
    }

    /// Sets the request body.
    #[must_use]
    pub fn body(mut self, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self
    }

    /// Sets the SameSite cookie request context.
    #[must_use]
    pub fn cookie_context(mut self, context: CookieContext) -> Self {
        self.cookie_context = context;
        self
    }

    /// Suppresses sending stored cookies and storing response cookies for this
    /// request (CORS credentials mode `omit`).
    #[must_use]
    pub fn omit_cookies(mut self) -> Self {
        self.send_cookies = false;
        self
    }

    /// Clears cookie suppression.
    #[must_use]
    pub fn send_cookies(mut self) -> Self {
        self.send_cookies = true;
        self
    }
}

/// Phase timing for one request. Durations are zero for cached responses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestTiming {
    /// DNS resolution time.
    pub dns: Duration,
    /// TCP connect and TLS handshake time.
    pub connect: Duration,
    /// TLS handshake portion of connect (subset of connect).
    pub tls: Duration,
    /// Request write time.
    pub write: Duration,
    /// Response head and body read time plus decoding.
    pub read: Duration,
    /// Wall time for the whole request including redirects.
    pub total: Duration,
}

impl RequestTiming {
    fn add(&mut self, other: &Self) {
        self.dns += other.dns;
        self.connect += other.connect;
        self.tls += other.tls;
        self.write += other.write;
        self.read += other.read;
    }
}

/// Completed response with metadata.
#[derive(Debug, Clone)]
pub struct Response {
    /// Final HTTP status.
    pub status: u16,
    /// Wire response headers (decoded content still carries Content-Encoding).
    pub headers: Headers,
    /// Decoded body bytes (Content-Encoding removed by decoding).
    pub body: Vec<u8>,
    /// Final URL after redirects.
    pub final_url: Url,
    /// Number of redirects followed.
    pub redirect_count: usize,
    /// Whether the response came from cache or was revalidated.
    pub cache_status: CacheStatus,
    /// Measured timings.
    pub timing: RequestTiming,
}

impl Response {
    /// Decodes the body as UTF-8 text after checking the `Content-Type` charset.
    ///
    /// Only absent, `utf-8`, `utf8`, `us-ascii`, and `ascii` charsets are
    /// accepted; other charsets return `UnsupportedCharset`.
    ///
    /// # Errors
    /// Returns `UnsupportedCharset` or `InvalidText`.
    pub fn text(&self) -> Result<String, NetworkError> {
        let mut text =
            String::from_utf8(self.body.clone()).map_err(|error| NetworkError::InvalidText {
                message: format!("body is not valid UTF-8: {error}"),
            })?;
        if let Some(content_type) = self.headers.get("Content-Type") {
            for parameter in content_type.split(';').skip(1) {
                let parameter = parameter.trim();
                if let Some((key, value)) = parameter.split_once('=')
                    && key.trim().eq_ignore_ascii_case("charset")
                {
                    let charset = value.trim().trim_matches('"').to_ascii_lowercase();
                    if !matches!(
                        charset.as_str(),
                        "" | "utf-8" | "utf8" | "us-ascii" | "ascii"
                    ) {
                        return Err(NetworkError::UnsupportedCharset { charset });
                    }
                }
            }
        }
        if text.starts_with('\u{feff}') {
            text.remove(0);
        }
        Ok(text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ConnectionKey {
    tls: bool,
    host: String,
    port: u16,
}

impl ConnectionKey {
    fn for_url(url: &Url) -> Self {
        Self {
            tls: url.scheme == Scheme::Https,
            host: url.host.clone(),
            port: url.port,
        }
    }
}

struct PooledConnection {
    key: ConnectionKey,
    connection: Connection,
    idle_since: Instant,
}

enum NetStream {
    Tcp(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl NetStream {
    fn set_timeouts(&self, read: Duration, write: Duration) -> Result<(), NetworkError> {
        let (read_result, write_result) = match self {
            Self::Tcp(stream) => (
                stream.set_read_timeout(Some(read)),
                stream.set_write_timeout(Some(write)),
            ),
            Self::Tls(stream) => (
                stream.sock.set_read_timeout(Some(read)),
                stream.sock.set_write_timeout(Some(write)),
            ),
        };
        read_result.map_err(|error| NetworkError::Io {
            stage: "setting socket timeout",
            message: error.to_string(),
        })?;
        write_result.map_err(|error| NetworkError::Io {
            stage: "setting socket timeout",
            message: error.to_string(),
        })?;
        Ok(())
    }
}

impl Read for NetStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.read(buf),
            Self::Tls(stream) => stream.read(buf),
        }
    }
}

impl Write for NetStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.write(buf),
            Self::Tls(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.flush(),
            Self::Tls(stream) => stream.flush(),
        }
    }
}

struct Connection {
    reader: BufReader<NetStream>,
}

/// Networking client. Not internally synchronized; callers own one per task.
pub struct Client {
    tls: TlsConfig,
    options: ClientOptions,
    cookies: CookieJar,
    cache: HttpCache,
    pool: Vec<PooledConnection>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("options", &self.options)
            .field("cookies", &self.cookies.len())
            .field("cache_entries", &self.cache.len())
            .field("pool", &self.pool.len())
            .finish_non_exhaustive()
    }
}

impl Client {
    /// Creates a client using the operating-system trust store.
    ///
    /// # Errors
    /// Returns a trust-store or TLS configuration error.
    pub fn new() -> Result<Self, NetworkError> {
        Self::with_options(ClientOptions::default())
    }

    /// Creates a client with options using the operating-system trust store.
    ///
    /// # Errors
    /// Returns a trust-store or TLS configuration error.
    pub fn with_options(options: ClientOptions) -> Result<Self, NetworkError> {
        let tls = TlsConfig::system()?;
        Ok(Self {
            tls,
            options,
            cookies: CookieJar::new(),
            cache: HttpCache::new(),
            pool: Vec::new(),
        })
    }

    /// Creates a client that trusts the given DER root certificates instead
    /// of the system store. Verification is still fully enabled.
    ///
    /// # Errors
    /// Returns a trust-store or TLS configuration error.
    pub fn with_root_certificates(
        options: ClientOptions,
        root_certs_der: &[Vec<u8>],
    ) -> Result<Self, NetworkError> {
        let tls = TlsConfig::from_root_certificates(root_certs_der)?;
        Ok(Self {
            tls,
            options,
            cookies: CookieJar::new(),
            cache: HttpCache::new(),
            pool: Vec::new(),
        })
    }

    /// Cookie jar.
    #[must_use]
    pub const fn cookies(&self) -> &CookieJar {
        &self.cookies
    }

    /// Mutable cookie jar.
    pub fn cookies_mut(&mut self) -> &mut CookieJar {
        &mut self.cookies
    }

    /// HTTP cache.
    #[must_use]
    pub const fn cache(&self) -> &HttpCache {
        &self.cache
    }

    /// Mutable HTTP cache.
    pub fn cache_mut(&mut self) -> &mut HttpCache {
        &mut self.cache
    }

    /// Clears the HTTP cache.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    /// Number of idle pooled connections.
    #[must_use]
    pub fn idle_connection_count(&self) -> usize {
        self.pool.len()
    }

    /// Drops all pooled idle connections.
    pub fn close_idle_connections(&mut self) {
        self.pool.clear();
    }

    /// Performs a GET request.
    ///
    /// # Errors
    /// Returns typed network, protocol, TLS, limit, or URL errors.
    pub fn get(&mut self, url: &str) -> Result<Response, NetworkError> {
        self.request(Request::get(url)?)
    }

    /// Performs a request with the default client behavior.
    ///
    /// # Errors
    /// Returns typed network, protocol, TLS, limit, or URL errors.
    pub fn request(&mut self, request: Request) -> Result<Response, NetworkError> {
        let overall_start = Instant::now();
        let mut method = request.method;
        let mut url = request.url.without_fragment();
        let mut headers = request.headers;
        let mut body = request.body;
        let cookie_context = request.cookie_context;
        let send_cookies = request.send_cookies;
        let mut redirect_count = 0usize;
        let mut timing = RequestTiming::default();
        let mut visited = HashSet::new();
        visited.insert(url.as_string());
        let mut previous_origin = url.origin();
        loop {
            if !headers.contains("User-Agent") {
                headers.set("User-Agent", self.options.user_agent.clone())?;
            }
            if !headers.contains("Accept") {
                headers.set("Accept", "*/*")?;
            }
            if !headers.contains("Accept-Encoding") {
                headers.set("Accept-Encoding", "gzip, deflate")?;
            }

            let request_forbids = request_forbids_cache(&headers);
            let cache_enabled = self.cache.is_enabled() && method == Method::Get;
            let request_has_cookies = headers.contains("Cookie")
                || (send_cookies
                    && self
                        .cookies
                        .cookie_header_with_context(&url, true, &cookie_context)
                        .is_some());
            let mut conditional: Option<(Option<String>, Option<String>)> = None;
            if cache_enabled
                && !request_forbids
                && !request_has_cookies
                && let Some(entry) = self.cache.lookup(&url, &headers)
            {
                if entry.is_fresh(Instant::now()) {
                    let status = entry.status();
                    let headers = entry.headers().clone();
                    let body = entry.body().to_vec();
                    timing.total = overall_start.elapsed();
                    return Ok(Response {
                        status,
                        headers,
                        body,
                        final_url: url,
                        redirect_count,
                        cache_status: CacheStatus::Hit,
                        timing,
                    });
                }
                if entry.etag().is_some() || entry.last_modified().is_some() {
                    conditional = Some((
                        entry.etag().map(str::to_string),
                        entry.last_modified().map(str::to_string),
                    ));
                }
            }

            let mut send_headers = headers.clone();
            if let Some((etag, last_modified)) = &conditional {
                if let Some(etag) = etag {
                    send_headers.set("If-None-Match", etag.clone())?;
                }
                if let Some(last_modified) = last_modified {
                    send_headers.set("If-Modified-Since", last_modified.clone())?;
                }
            }
            if send_cookies
                && !send_headers.contains("Cookie")
                && let Some(cookie) =
                    self.cookies
                        .cookie_header_with_context(&url, true, &cookie_context)
            {
                send_headers.set("Cookie", cookie)?;
            }

            let (wire, hop_timing) =
                self.send_request(method, &url, &send_headers, body.as_deref(), overall_start)?;
            timing.add(&hop_timing);
            if send_cookies {
                self.cookies.store_from_headers(&url, wire.headers());
            }

            if is_redirect(wire.status())
                && let Some(location) = wire.headers().get("Location")
            {
                if redirect_count >= self.options.max_redirects {
                    return Err(NetworkError::Redirect {
                        message: format!(
                            "maximum redirects exceeded ({})",
                            self.options.max_redirects
                        ),
                    });
                }
                let next_url = match url.join(location) {
                    Ok(next) => next.without_fragment(),
                    Err(NetworkError::UnsupportedScheme { scheme }) => {
                        return Err(NetworkError::UnsupportedScheme { scheme });
                    }
                    Err(error) => {
                        return Err(NetworkError::Redirect {
                            message: format!("invalid Location header: {error}"),
                        });
                    }
                };
                if !visited.insert(next_url.as_string()) {
                    return Err(NetworkError::RedirectLoop {
                        url: next_url.as_string(),
                    });
                }
                let next_origin = next_url.origin();
                let cross_origin = next_origin != previous_origin;
                let status = wire.status();
                match status {
                    303 => {
                        method = Method::Get;
                        body = None;
                        headers.remove("Content-Type");
                        headers.remove("Content-Length");
                    }
                    301 | 302 if method == Method::Post => {
                        method = Method::Get;
                        body = None;
                        headers.remove("Content-Type");
                        headers.remove("Content-Length");
                    }
                    _ => {}
                }
                headers.remove("Host");
                headers.remove("Cookie");
                headers.remove("If-None-Match");
                headers.remove("If-Modified-Since");
                if cross_origin {
                    headers.remove("Authorization");
                    headers.remove("Proxy-Authorization");
                }
                redirect_count += 1;
                previous_origin = next_origin;
                url = next_url;
                continue;
            }

            if wire.status() == 304
                && let Some(_) = conditional
            {
                if let Some(entry) = self.cache.revalidate(&url, &headers, wire.headers()) {
                    let status = entry.status();
                    let headers = entry.headers().clone();
                    let body = entry.body().to_vec();
                    timing.total = overall_start.elapsed();
                    return Ok(Response {
                        status,
                        headers,
                        body,
                        final_url: url,
                        redirect_count,
                        cache_status: CacheStatus::Revalidated,
                        timing,
                    });
                }
                return Err(NetworkError::Protocol {
                    message: "received 304 but the cached entry is unavailable".to_string(),
                });
            }

            let decoded_body = decode_content(&wire, method, &self.options.limits)?;
            let response_has_set_cookie = wire.headers().contains("Set-Cookie");
            if cache_enabled
                && !request_forbids_store(&headers)
                && !headers.contains("Authorization")
                && !request_has_cookies
                && !response_has_set_cookie
            {
                let mut sanitized = wire.headers().clone();
                sanitized.remove("Set-Cookie");
                if wire.headers().contains("Content-Encoding") {
                    sanitized.remove("Content-Encoding");
                    sanitized.remove("Content-Length");
                    sanitized.set("Content-Length", decoded_body.len().to_string())?;
                }
                self.cache
                    .store(&url, method, &headers, &wire, &decoded_body, &sanitized);
            }
            timing.total = overall_start.elapsed();
            return Ok(Response {
                status: wire.status(),
                headers: wire.headers().clone(),
                body: decoded_body,
                final_url: url,
                redirect_count,
                cache_status: CacheStatus::Miss,
                timing,
            });
        }
    }

    fn send_request(
        &mut self,
        method: Method,
        url: &Url,
        headers: &Headers,
        body: Option<&[u8]>,
        overall_start: Instant,
    ) -> Result<(HttpResponse, RequestTiming), NetworkError> {
        let deadline = overall_start
            .checked_add(self.options.request_timeout)
            .unwrap_or(overall_start);
        let bytes = encode_request(
            method,
            &url.request_target(),
            &url.host_header(),
            headers,
            body,
        )?;
        let key = ConnectionKey::for_url(url);
        let pooled = self.take_pooled(&key);
        if let Some(connection) = pooled {
            match self.exchange(connection, &bytes, method, deadline) {
                Ok((response, timing, reusable)) => {
                    self.return_connection(key, reusable);
                    return Ok((response, timing));
                }
                Err(error)
                    if method.is_idempotent()
                        && matches!(error.class(), ErrorClass::Io | ErrorClass::Protocol) =>
                {
                    // Stale keep-alive socket: retry once on a fresh connection.
                }
                Err(error) => return Err(error),
            }
        }
        let (connection, connect_timing) = self.connect(url, deadline, overall_start)?;
        let (response, mut timing, reusable) =
            self.exchange(connection, &bytes, method, deadline)?;
        timing.dns = connect_timing.dns;
        timing.connect = connect_timing.connect;
        timing.tls = connect_timing.tls;
        self.return_connection(key, reusable);
        Ok((response, timing))
    }

    fn take_pooled(&mut self, key: &ConnectionKey) -> Option<Connection> {
        let now = Instant::now();
        self.pool
            .retain(|pooled| now.duration_since(pooled.idle_since) < Duration::from_secs(60));
        let index = self.pool.iter().position(|pooled| &pooled.key == key)?;
        Some(self.pool.remove(index).connection)
    }

    fn return_connection(&mut self, key: ConnectionKey, connection: Option<Connection>) {
        if self.options.max_idle_connections == 0 {
            return;
        }
        if let Some(connection) = connection {
            if self.pool.len() >= self.options.max_idle_connections {
                self.pool.remove(0);
            }
            self.pool.push(PooledConnection {
                key,
                connection,
                idle_since: Instant::now(),
            });
        }
    }

    fn exchange(
        &mut self,
        mut connection: Connection,
        bytes: &[u8],
        method: Method,
        deadline: Instant,
    ) -> Result<(HttpResponse, RequestTiming, Option<Connection>), NetworkError> {
        let remaining_time = remaining(deadline)?;
        connection.reader.get_ref().set_timeouts(
            self.options.read_timeout.min(remaining_time),
            self.options.read_timeout.min(remaining_time),
        )?;
        let write_start = Instant::now();
        connection
            .reader
            .get_mut()
            .write_all(bytes)
            .map_err(|error| map_io("writing request", &error, self.options.read_timeout))?;
        connection
            .reader
            .get_mut()
            .flush()
            .map_err(|error| map_io("flushing request", &error, self.options.read_timeout))?;
        let write_time = write_start.elapsed();
        remaining(deadline)?;
        let read_remaining = remaining(deadline)?;
        connection.reader.get_ref().set_timeouts(
            self.options.read_timeout.min(read_remaining),
            self.options.read_timeout.min(read_remaining),
        )?;
        let read_start = Instant::now();
        let head = read_response_head(&mut connection.reader, &self.options.limits)?;
        let response =
            read_response_body(&mut connection.reader, &head, method, &self.options.limits)?;
        remaining(deadline)?;
        let read_time = read_start.elapsed();
        let reusable = response.keep_alive && connection.reader.buffer().is_empty();
        let timing = RequestTiming {
            write: write_time,
            read: read_time,
            ..RequestTiming::default()
        };
        let returned = if reusable { Some(connection) } else { None };
        Ok((response, timing, returned))
    }

    fn connect(
        &self,
        url: &Url,
        deadline: Instant,
        _overall_start: Instant,
    ) -> Result<(Connection, RequestTiming), NetworkError> {
        let mut timing = RequestTiming::default();
        let target = format!("{}:{}", url.format_host(), url.port);
        let dns_start = Instant::now();
        let addresses: Vec<_> = (url.host.as_str(), url.port)
            .to_socket_addrs()
            .map_err(|error| NetworkError::Dns {
                host: url.host.clone(),
                message: error.to_string(),
            })?
            .collect();
        timing.dns = dns_start.elapsed();
        if addresses.is_empty() {
            return Err(NetworkError::Dns {
                host: url.host.clone(),
                message: "resolver returned no addresses".to_string(),
            });
        }
        remaining(deadline)?;
        let connect_start = Instant::now();
        let mut last_error: Option<std::io::Error> = None;
        let mut stream = None;
        for address in addresses {
            let remaining_time = remaining(deadline)?;
            let timeout = self.options.connect_timeout.min(remaining_time);
            match TcpStream::connect_timeout(&address, timeout) {
                Ok(candidate) => {
                    stream = Some(candidate);
                    break;
                }
                Err(error) => last_error = Some(error),
            }
        }
        let stream = match stream {
            Some(stream) => stream,
            None => {
                let error = last_error;
                return match error {
                    Some(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                        ) =>
                    {
                        Err(NetworkError::Timeout {
                            stage: "connect",
                            timeout_ms: self.options.connect_timeout.as_millis() as u64,
                        })
                    }
                    Some(error) => Err(NetworkError::Connect {
                        target,
                        message: error.to_string(),
                    }),
                    None => Err(NetworkError::Connect {
                        target,
                        message: "no address attempted".to_string(),
                    }),
                };
            }
        };
        let _ = stream.set_nodelay(true);
        timing.connect = connect_start.elapsed();
        if url.scheme == Scheme::Https {
            let tls_start = Instant::now();
            let remaining_time = remaining(deadline)?;
            let timeout = self.options.read_timeout.min(remaining_time);
            stream
                .set_read_timeout(Some(timeout))
                .and_then(|()| stream.set_write_timeout(Some(timeout)))
                .map_err(|error| NetworkError::Io {
                    stage: "setting TLS socket timeout",
                    message: error.to_string(),
                })?;
            let server_name =
                ServerName::try_from(url.host.clone()).map_err(|error| NetworkError::Tls {
                    host: url.host.clone(),
                    message: format!("invalid TLS server name: {error}"),
                })?;
            let mut connection =
                ClientConnection::new(self.tls.config(), server_name).map_err(|error| {
                    NetworkError::Tls {
                        host: url.host.clone(),
                        message: error.to_string(),
                    }
                })?;
            let mut stream = stream;
            connection
                .complete_io(&mut stream)
                .map_err(|error| map_tls_io(&url.host, &error, self.options.read_timeout))?;
            if connection.is_handshaking() {
                return Err(NetworkError::Tls {
                    host: url.host.clone(),
                    message: "TLS handshake did not complete".to_string(),
                });
            }
            if let Some(alpn) = connection.alpn_protocol()
                && alpn != b"http/1.1"
            {
                return Err(NetworkError::Tls {
                    host: url.host.clone(),
                    message: "server selected an unsupported ALPN protocol".to_string(),
                });
            }
            timing.tls = tls_start.elapsed();
            timing.connect = timing.connect.saturating_add(timing.tls);
            let stream = NetStream::Tls(Box::new(StreamOwned::new(connection, stream)));
            Ok((
                Connection {
                    reader: BufReader::new(stream),
                },
                timing,
            ))
        } else {
            Ok((
                Connection {
                    reader: BufReader::new(NetStream::Tcp(stream)),
                },
                timing,
            ))
        }
    }
}

use std::net::ToSocketAddrs;

fn remaining(deadline: Instant) -> Result<Duration, NetworkError> {
    let now = Instant::now();
    if now >= deadline {
        return Err(NetworkError::Timeout {
            stage: "request deadline",
            timeout_ms: 0,
        });
    }
    Ok(deadline.saturating_duration_since(now))
}

fn map_io(stage: &'static str, error: &std::io::Error, timeout: Duration) -> NetworkError {
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => NetworkError::Timeout {
            stage,
            timeout_ms: timeout.as_millis() as u64,
        },
        _ => NetworkError::Io {
            stage,
            message: error.to_string(),
        },
    }
}

fn map_tls_io(host: &str, error: &std::io::Error, timeout: Duration) -> NetworkError {
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => NetworkError::Timeout {
            stage: "TLS handshake",
            timeout_ms: timeout.as_millis() as u64,
        },
        _ => NetworkError::Tls {
            host: host.to_string(),
            message: error.to_string(),
        },
    }
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn decode_content(
    response: &HttpResponse,
    method: Method,
    limits: &HttpLimits,
) -> Result<Vec<u8>, NetworkError> {
    if method == Method::Head || matches!(response.status(), 204 | 304) {
        return Ok(response.body.clone());
    }
    let encodings: Vec<String> = response
        .headers()
        .get_all("Content-Encoding")
        .into_iter()
        .flat_map(|value| value.split(','))
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect();
    if encodings.len() > 4 {
        return Err(NetworkError::UnsupportedEncoding {
            encoding: "more than 4 stacked encodings".to_string(),
        });
    }
    let mut body = response.body.clone();
    for encoding in encodings.iter().rev() {
        match encoding.as_str() {
            "identity" => {}
            "gzip" | "x-gzip" => {
                body = gunzip(&body, limits.max_body_bytes)?;
            }
            "deflate" => {
                body = inflate_deflate_body(&body, limits.max_body_bytes)?;
            }
            other => {
                return Err(NetworkError::UnsupportedEncoding {
                    encoding: other.to_string(),
                });
            }
        }
    }
    if body.len() > limits.max_body_bytes {
        return Err(NetworkError::BodyLimit {
            limit: limits.max_body_bytes,
            stage: "decoded",
        });
    }
    Ok(body)
}
