Test-only TLS fixtures generated on 2026-12-16 with OpenSSL 3.0.13.

- `ca_cert.pem`: test root CA; never trusted in production code.
- `localhost_cert.pem` / `localhost_key.pem`: leaf signed by the test CA with
  SAN `DNS:localhost, IP:127.0.0.1`.
- `wronghost_cert.pem` / `wronghost_key.pem`: leaf signed by the test CA with
  SAN `DNS:wrong.example`.
- `expired_cert.pem` / `expired_key.pem`: leaf signed by the test CA with
  validity 2020-01-01 to 2020-01-02.
- `selfsigned_cert.pem` / `selfsigned_key.pem`: self-signed leaf for localhost.

These keys are public test data and grant no production trust.
