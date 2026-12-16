//! TLS verification tests using a local rustls server and test-only certs.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use vanta_network::{Client, ClientOptions, ErrorClass, NetworkError};

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../../tests/fixtures/tls/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

fn base64_decode(input: &str) -> Vec<u8> {
    let mut output = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => panic!("invalid base64 byte"),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xFF) as u8);
        }
    }
    output
}

fn pem_block(pem: &str, label: &str) -> Vec<u8> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = pem.find(&begin).expect("PEM begin") + begin.len();
    let stop = pem[start..].find(&end).expect("PEM end") + start;
    let body: String = pem[start..stop]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    base64_decode(&body)
}

fn tls_server(cert_name: &str, key_name: &str) -> (SocketAddr, thread::JoinHandle<()>) {
    let cert_der = CertificateDer::from(pem_block(&fixture(cert_name), "CERTIFICATE"));
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pem_block(
        &fixture(key_name),
        "PRIVATE KEY",
    )));
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("protocol versions")
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .expect("server certificate");
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind TLS listener");
    let addr = listener.local_addr().expect("TLS listener address");
    let handle = thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
            let connection = rustls::ServerConnection::new(config);
            if let Ok(connection) = connection {
                let mut tls = rustls::StreamOwned::new(connection, stream);
                let mut request = [0u8; 2048];
                let mut read = 0usize;
                while read < request.len() {
                    match tls.read(&mut request[read..]) {
                        Ok(0) => break,
                        Ok(count) => {
                            read += count;
                            if request[..read]
                                .windows(4)
                                .any(|window| window == b"\r\n\r\n")
                            {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let body = b"tls-ok";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = tls.write_all(response.as_bytes());
                let _ = tls.write_all(body);
                let _ = tls.flush();
            }
        }
    });
    (addr, handle)
}

fn ca_der() -> Vec<u8> {
    pem_block(&fixture("ca_cert.pem"), "CERTIFICATE")
}

fn fast_client_options() -> ClientOptions {
    ClientOptions {
        connect_timeout: Duration::from_millis(500),
        read_timeout: Duration::from_millis(800),
        request_timeout: Duration::from_secs(2),
        ..ClientOptions::default()
    }
}

#[test]
fn should_fetch_https_with_trusted_local_test_ca() {
    let (addr, handle) = tls_server("localhost_cert.pem", "localhost_key.pem");
    let mut client = Client::with_root_certificates(fast_client_options(), &[ca_der()])
        .expect("client with test roots");
    let response = client
        .get(&format!("https://localhost:{}/secure", addr.port()))
        .expect("verified HTTPS response");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"tls-ok");
    assert_eq!(response.final_url.host, "localhost");
    handle.join().expect("TLS server thread");
}

#[test]
fn should_verify_ip_san_for_https() {
    let (addr, handle) = tls_server("localhost_cert.pem", "localhost_key.pem");
    let mut client = Client::with_root_certificates(fast_client_options(), &[ca_der()])
        .expect("client with test roots");
    let response = client
        .get(&format!("https://127.0.0.1:{}/", addr.port()))
        .expect("IP SAN request");
    assert_eq!(response.status, 200);
    handle.join().expect("TLS server thread");
}

#[test]
fn should_reject_untrusted_issuer() {
    let (addr, handle) = tls_server("localhost_cert.pem", "localhost_key.pem");
    let wrong_root = pem_block(&fixture("selfsigned_cert.pem"), "CERTIFICATE");
    let mut client = Client::with_root_certificates(fast_client_options(), &[wrong_root])
        .expect("client with unrelated root");
    let error = client
        .get(&format!("https://localhost:{}/", addr.port()))
        .expect_err("untrusted issuer must fail");
    assert!(matches!(error, NetworkError::Tls { .. }), "{error:?}");
    assert_eq!(error.class(), ErrorClass::Tls);
    handle.join().expect("TLS server thread");
}

#[test]
fn should_reject_hostname_mismatch() {
    let (addr, handle) = tls_server("wronghost_cert.pem", "wronghost_key.pem");
    let mut client = Client::with_root_certificates(fast_client_options(), &[ca_der()])
        .expect("client with test root");
    let error = client
        .get(&format!("https://localhost:{}/", addr.port()))
        .expect_err("hostname mismatch must fail");
    assert_eq!(error.class(), ErrorClass::Tls);
    handle.join().expect("TLS server thread");
}

#[test]
fn should_reject_expired_certificate() {
    let (addr, handle) = tls_server("expired_cert.pem", "expired_key.pem");
    let mut client = Client::with_root_certificates(fast_client_options(), &[ca_der()])
        .expect("client with test root");
    let error = client
        .get(&format!("https://localhost:{}/", addr.port()))
        .expect_err("expired certificate must fail");
    assert_eq!(error.class(), ErrorClass::Tls);
    handle.join().expect("TLS server thread");
}

#[test]
fn should_reject_self_signed_certificate_without_explicit_trust() {
    let (addr, handle) = tls_server("selfsigned_cert.pem", "selfsigned_key.pem");
    let mut client = Client::with_root_certificates(fast_client_options(), &[ca_der()])
        .expect("client with test root");
    let error = client
        .get(&format!("https://localhost:{}/", addr.port()))
        .expect_err("self-signed certificate must fail");
    assert_eq!(error.class(), ErrorClass::Tls);
    handle.join().expect("TLS server thread");
}

#[test]
fn should_not_expose_insecure_verification_api() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let tls_source = std::fs::read_to_string(format!("{manifest}/src/tls.rs")).expect("tls.rs");
    let client_source =
        std::fs::read_to_string(format!("{manifest}/src/client.rs")).expect("client.rs");
    for forbidden in [
        "dangerous()",
        "dangerous_configuration",
        "NoCertificateVerification",
        "ServerCertVerifier",
        "accept_invalid",
        "skip_verify",
        "insecure",
    ] {
        assert!(
            !tls_source.contains(forbidden) && !client_source.contains(forbidden),
            "networking source must not contain '{forbidden}'"
        );
    }
    assert!(tls_source.contains("with_root_certificates"));
    assert!(client_source.contains("ClientConnection::new"));
    // Empty roots are rejected rather than silently disabling checks.
    let empty = Client::with_root_certificates(fast_client_options(), &[]);
    assert!(matches!(empty, Err(NetworkError::TrustStore { .. })));
}
