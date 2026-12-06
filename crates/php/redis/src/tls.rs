//! The `tls://` transport of a phpredis connection: PHP's stream layer with the "ssl" context options
//! (<https://php.net/context.ssl>) a connection is given. The options this client honours: verify_peer and
//! verify_peer_name (default true), peer_name, cafile, allow_self_signed, SNI_enabled, local_cert and
//! local_pk. Without a cafile the trusted roots are the Mozilla set (webpki-roots), where PHP takes
//! OpenSSL's default store.

use std::net::TcpStream;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme, StreamOwned};

/// the "ssl" stream context options, as name => value (booleans "1" / "")
pub type SslOptions = Vec<(String, String)>;

/// A TLS connection over TCP.
pub type TlsStream = StreamOwned<ClientConnection, TcpStream>;

fn opt<'a>(options: &'a [(String, String)], name: &str) -> Option<&'a str> {
    options.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn flag(options: &[(String, String)], name: &str, default: bool) -> bool {
    opt(options, name).map_or(default, |v| !v.is_empty() && v != "0")
}

/// checks the chain as asked: not at all, without the name, or accepting a self-signed leaf
#[derive(Debug)]
struct Verifier {
    inner: Arc<rustls::client::WebPkiServerVerifier>,
    verify_peer: bool,
    verify_peer_name: bool,
    allow_self_signed: bool,
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, intermediates: &[CertificateDer<'_>], server_name: &ServerName<'_>, ocsp: &[u8], now: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        if !self.verify_peer {
            return Ok(ServerCertVerified::assertion());
        }
        match self.inner.verify_server_cert(end_entity, intermediates, server_name, ocsp, now) {
            Ok(v) => Ok(v),
            Err(rustls::Error::InvalidCertificate(rustls::CertificateError::NotValidForName | rustls::CertificateError::NotValidForNameContext { .. })) if !self.verify_peer_name => Ok(ServerCertVerified::assertion()),
            Err(rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer)) if self.allow_self_signed && intermediates.is_empty() => Ok(ServerCertVerified::assertion()),
            Err(e) => Err(e),
        }
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

/// the TLS handshake over a connected socket; Err is the message of PHP's failed stream_socket_client()
#[allow(deprecated)]
pub fn connect(tcp: TcpStream, host: &str, options: &[(String, String)]) -> Result<TlsStream, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = RootCertStore::empty();
    match opt(options, "cafile") {
        Some(file) => {
            let certs = CertificateDer::pem_file_iter(file).map_err(|_| format!("Unable to set verify locations `{file}' `(null)'"))?;
            for c in certs.flatten() {
                let _ = roots.add(c);
            }
        }
        None => roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
    }
    let inner = rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone()).build().map_err(|e| e.to_string())?;
    let verifier = Verifier {
        inner,
        verify_peer: flag(options, "verify_peer", true),
        verify_peer_name: flag(options, "verify_peer_name", true),
        allow_self_signed: flag(options, "allow_self_signed", false),
    };
    let builder = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier));
    let mut config = match opt(options, "local_cert") {
        Some(cert_file) => {
            let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert_file).map_err(|_| format!("Unable to set local cert chain file `{cert_file}'"))?.flatten().collect();
            let key = PrivateKeyDer::from_pem_file(opt(options, "local_pk").unwrap_or(cert_file)).map_err(|_| "Unable to set private key file".to_string())?;
            builder.with_client_auth_cert(certs, key).map_err(|e| e.to_string())?
        }
        None => builder.with_no_client_auth(),
    };
    config.enable_sni = flag(options, "SNI_enabled", true);
    let name = opt(options, "peer_name").unwrap_or(host).trim_start_matches('[').trim_end_matches(']').to_string();
    let server_name = ServerName::try_from(name).map_err(|e| e.to_string())?;
    let conn = ClientConnection::new(Arc::new(config), server_name).map_err(|e| e.to_string())?;
    let mut stream = StreamOwned::new(conn, tcp);
    // the handshake now, as PHP's stream_socket_client() makes it
    while stream.conn.is_handshaking() {
        stream.conn.complete_io(&mut stream.sock).map_err(|e| format!("Unable to connect to tls://{host}: {e}"))?;
    }
    Ok(stream)
}
