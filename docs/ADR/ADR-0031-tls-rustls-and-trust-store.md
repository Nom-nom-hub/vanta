# ADR-0031: TLS Client with rustls, ring, and System Trust Store

- **Status:** Accepted (Phase 7)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 7 needs HTTPS with correct certificate and hostname verification that
cannot be disabled by callers, examples, tests, or configuration. The owner
allows Rust HTTP/TLS crates for transport but forbids replacing core VANTA
subsystems and forbids disabling TLS verification. The build VM has 2 logical
CPUs and limited disk; dependency compile weight and native build requirements
matter. Tests must run offline with local test certificates through a real
trust path.

## Options Considered

### TLS library

1. **rustls 0.23 with the `ring` provider and `rustls-native-certs`**
   - Pure-Rust protocol and verification core; `ring` provides cryptography via
     C/assembly and a small build (`cc`), avoiding `aws-lc-rs` build weight.
   - Verification is integrated (`rustls-webpki`): chain, validity dates,
     key usage, DNS/IP SAN matching. No custom verifier is written.
   - Native trust store integration loads OS roots; tests can add a local test
     CA through `RootCertStore` while keeping all verification enabled.
   - Feature set trimmed: `default-features = false`, features `std`,
     `tls12`, `ring` (TLS 1.3 is always compiled in). No `logging`/`tracing`
     feature, no Brotli/Zlib features, no `aws-lc-rs`.
   - `rustls::crypto::ring::default_provider()` is deprecated in 0.23.49
     because it offers no post-quantum key exchange. We use it with a local
     `#[allow(deprecated)]` and record the gap instead of enabling the much
     heavier `aws-lc-rs` stack.

2. **`native-tls` / OpenSSL bindings**
   - Mature, system-native; but brings C library linkage, ABI/patch cycle, and
     configuration surface where accidental verification loosening is easier.
   - Rejected for Phase 7.

3. **`rustls` with `aws-lc-rs` (default provider)**
   - Post-quantum key exchange available and no deprecation warning; heavier
     native build (`aws-lc-sys`), CMake/NASM requirements, slower clean builds,
     more platform risk on the minimal VM. Rejected for this phase; revisit in
     a later phase if PQ key exchange becomes a requirement.

4. **Custom TLS or a wrapper around an existing browser TLS stack**
   - Custom TLS is too risky and not a general-purpose layer; browser stack
     reuse is forbidden. Rejected.

### Trust store

1. **`rustls-native-certs 0.8.5`** — uses the operating-system trust store
   (including enterprise-installed roots on platforms that expose them). Load
   errors, empty stores, or unusable certificates return a typed
   `TrustStore` error; there is no silent fallback to "accept anything".
   **Phase 16 amendment:** individual malformed platform certificates or
   partial store load errors are skipped while usable roots remain; the store
   still returns a typed `TrustStore` error if no usable roots remain. This
   keeps verification fail-closed while avoiding Windows stores being disabled
   by one unparsable legacy certificate.
2. **`webpki-roots`** — bundled Mozilla roots; deterministic and
   platform-independent, but adds MPL-2.0-licensed data and requires manual
   root updates, and does not honor OS-installed roots. Rejected for Phase 7.
3. **`rustls-platform-verifier`** — closer to platform browser verification and
   revocation behavior, but more platform code/dependencies and not needed for
   this phase's scope. Deferred.

## Decision

Adopt:

- `rustls = "=0.23.49"` with `default-features = false`, features
  `["std", "tls12", "ring"]`.
- `rustls-native-certs = "=0.8.5"` for the default trust store.
- A narrow wrapper, `vanta-network::tls::TlsConfig`, with only two constructors:
  `system()` and `from_root_certificates(...)` / `from_root_store(...)`.
  `Client::with_root_certificates` exists for tests and reviewed custom roots.
  Every constructor uses rustls's verification path. There is no method to
  install a custom verifier, skip hostname checks, disable certificate checks,
  or use a debug flag. Tests that need a test CA add its CA certificate as a
  root; negative tests prove wrong root, wrong host, self-signed, and expired
  certificates all fail with `NetworkError::Tls`.
- ALPN advertises only `http/1.1`. If the server selects another protocol, the
  client fails closed with a TLS error.

## Consequences

- Positive: verification is mandatory and centrally constructed; no
  `unsafe` in VANTA code; native roots work on the VM (manually verified
  against `https://example.com/`); offline TLS tests use a real trust path.
- Negative: `ring` adds 15 transitive registry crates (including `ring`,
  `rustls-webpki`, `cc`, `libc`, `getrandom`) to the workspace lockfile; no
  post-quantum key exchange; no custom verifier for future features such as
  certificate pinning; no revocation checking (OCSP/CRL), certificate
  transparency enforcement, or client certificates.
- Security notes: `ring` and `rustls` contain internal `unsafe` and native
  build steps; VANTA calls only their safe public APIs and forbids `unsafe` in
  its own crates. No CVE/`cargo-audit` scan was available on the VM; that
  remains a CI task. Test certificates and keys in `tests/fixtures/tls/` are
  public fixtures and are never in the production trust path.

## References

- `docs/specs/07-networking.md`, `docs/DEPENDENCIES.md`, ADR-0005.
- RFC 8446, RFC 5280, rustls 0.23 documentation.
- `crates/vanta-network/src/tls.rs`, `crates/vanta-network/tests/tls_phase7.rs`.
