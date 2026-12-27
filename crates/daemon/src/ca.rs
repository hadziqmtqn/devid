//! The Devid local CA and per-site certificates (D-008, risk 3). Nothing here touches the system
//! trust store; trusting the CA is a separate, explicit step (M5 helper). On Windows each leaf also
//! names a CRL, which the daemon serves on 127.0.0.1 (D-066): Schannel, and so curl.exe, refuses a
//! leaf whose revocation it cannot check.

use crate::{paths::Paths, ports, sys};
use rcgen::{
    BasicConstraints, CertificateParams, CertificateRevocationListParams, CrlDistributionPoint, DistinguishedName,
    DnType, ExtendedKeyUsagePurpose, GeneralSubtree, IsCa, Issuer, KeyIdMethod, KeyPair, KeyUsagePurpose,
    NameConstraints, PKCS_ECDSA_P256_SHA256, SerialNumber,
};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use time::{Duration, OffsetDateTime};

/// The CA's common name, by which each system's trust step finds it in a store.
pub const CA_NAME: &str = "Devid Local CA";
/// Total lifetime, counted from not_before. Apple rejects locally trusted TLS certificates over
/// 825 days (and public ones over 398, shrinking further); 397 stays clear of both, and leaves
/// renew automatically.
const LEAF_DAYS: i64 = 397;
/// Renew a leaf this long before it expires.
const RENEW_BEFORE_DAYS: i64 = 30;
const CA_DAYS: i64 = 3650;
/// How long a CRL holds: Windows keeps one until then, and asks again after.
const CRL_DAYS: i64 = 7;
/// Where the daemon serves the CRL on Windows.
pub const CRL_PATH: &str = "/devid-ca.crl";

/// The CRL's port on Windows, one of Devid's own (`ports::own_port`): 127.0.0.1:9081.
pub fn crl_port() -> u16 {
    ports::own_port(81)
}

/// The CRL's address that a Windows leaf names.
pub fn crl_url() -> String {
    format!("http://127.0.0.1:{}{CRL_PATH}", crl_port())
}

fn err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

pub fn dir(paths: &Paths) -> PathBuf {
    paths.home.join("ca")
}

pub fn ca_cert(paths: &Paths) -> PathBuf {
    dir(paths).join("devid-ca.crt")
}

fn ca_key(paths: &Paths) -> PathBuf {
    dir(paths).join("devid-ca.key")
}

/// The TLD the current CA is constrained to; a different TLD (or none recorded) means a new CA.
fn ca_tld_file(paths: &Paths) -> PathBuf {
    dir(paths).join("devid-ca.tld")
}

pub fn site_cert(paths: &Paths, host: &str) -> PathBuf {
    paths.home.join("certs").join(format!("{host}.crt"))
}

pub fn site_key(paths: &Paths, host: &str) -> PathBuf {
    paths.home.join("certs").join(format!("{host}.key"))
}

/// The CA's identity. Rebuilt the same way every time, so the stored key alone is enough to
/// sign new leaves after a restart.
///
/// Name constraints limit the CA to `<tld>` and its subdomains: once the owner trusts it, a
/// leaked key still cannot impersonate any real site (e.g. a bank) on this Mac.
fn ca_params(tld: &str) -> CertificateParams {
    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, CA_NAME);
    dn.push(DnType::OrganizationName, "Devid");
    params.distinguished_name = dn;
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign, KeyUsagePurpose::DigitalSignature];
    params.name_constraints = Some(NameConstraints {
        permitted_subtrees: vec![GeneralSubtree::DnsName(tld.to_string())],
        excluded_subtrees: Vec::new(),
    });
    params
}

/// A unique serial per certificate; browsers reject two different certificates with the same
/// issuer and serial.
fn serial() -> SerialNumber {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    SerialNumber::from_slice(&nanos.to_be_bytes()[4..])
}

/// Write a private key readable by the owner only, created with mode 0600 (never briefly wider).
fn write_secret(path: &Path, pem: &str) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("key has a parent"))?;
    let tmp = path.with_extension("tmp");
    let mut file = sys::owner_only(fs::OpenOptions::new().write(true).create(true).truncate(true)).open(&tmp)?;
    file.write_all(pem.as_bytes())?;
    sys::set_mode(&tmp, 0o600)?;
    fs::rename(tmp, path)
}

/// A self-signed certificate for a service's own TLS, made once; no program is asked to trust it.
/// Its P-256 key names its curve, which MariaDB's TLS library needs (D-071).
pub fn self_signed(name: &str, cert: &Path, key: &Path) -> io::Result<()> {
    if cert.is_file() && key.is_file() {
        return Ok(());
    }
    let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, name);
    params.distinguished_name = dn;
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    // As long as the data it belongs to: nothing renews it.
    params.not_after = now + Duration::days(36_500);
    params.serial_number = Some(serial());
    let made = params.self_signed(&pair).map_err(err)?;
    write_secret(key, &pair.serialize_pem())?;
    fs::write(cert, made.pem())
}

/// Create the CA once, constrained to `tld`. Returns true if it was created now.
/// A CA made for another TLD, or before constraints existed, is replaced.
pub fn ensure_ca(paths: &Paths, tld: &str) -> io::Result<bool> {
    let same_tld = fs::read_to_string(ca_tld_file(paths)).is_ok_and(|t| t.trim() == tld);
    if ca_cert(paths).is_file() && ca_key(paths).is_file() && same_tld {
        return Ok(false);
    }
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let mut params = ca_params(tld);
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(CA_DAYS);
    params.serial_number = Some(serial());
    let cert = params.self_signed(&key).map_err(err)?;
    write_secret(&ca_key(paths), &key.serialize_pem())?;
    fs::write(ca_cert(paths), cert.pem())?;
    fs::write(ca_tld_file(paths), tld)?;
    // Leaves signed by an older CA would no longer verify.
    let _ = fs::remove_dir_all(paths.home.join("certs"));
    Ok(true)
}

/// The names a site's certificate covers (D-065): its host and one level of subdomains.
pub fn site_names(host: &str) -> Vec<String> {
    vec![host.to_string(), format!("*.{host}")]
}

/// Make sure `host` has a certificate from the current CA that is not about to expire and names
/// what `site_names` gives. Returns true if one was (re)issued.
pub fn ensure_site_cert(paths: &Paths, host: &str) -> io::Result<bool> {
    let (cert_path, key_path) = (site_cert(paths, host), site_key(paths, host));
    let names = site_names(host);
    if cert_path.is_file() && key_path.is_file() && !expiring(&cert_path) && same_names(&cert_path, &names) {
        return Ok(false);
    }
    let issuer = issuer(paths)?;
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let params = leaf_params(host, &names, cfg!(windows).then(crl_url))?;
    let cert = params.signed_by(&key, &issuer).map_err(err)?;

    write_secret(&key_path, &key.serialize_pem())?;
    fs::write(&cert_path, cert.pem())?;
    fs::write(expiry_file(&cert_path), params.not_after.unix_timestamp().to_string())?;
    fs::write(names_file(&cert_path), names.join("\n"))?;
    Ok(true)
}

/// The CA as the issuer of leaves and CRLs. Signing only needs its DN and key; the TLD here does
/// not affect what it signs.
fn issuer(paths: &Paths) -> io::Result<Issuer<'static, KeyPair>> {
    let ca_key = KeyPair::from_pem(&fs::read_to_string(ca_key(paths))?).map_err(err)?;
    Ok(Issuer::new(ca_params("test"), ca_key))
}

/// A site's leaf for `names`, naming the CRL at `crl` where one is served (Windows).
fn leaf_params(host: &str, names: &[String], crl: Option<String>) -> io::Result<CertificateParams> {
    let mut params = CertificateParams::new(names.to_vec()).map_err(err)?;
    params.distinguished_name.push(DnType::CommonName, host);
    params.is_ca = IsCa::ExplicitNoCa;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    params.crl_distribution_points = crl.into_iter().map(|url| CrlDistributionPoint { uris: vec![url] }).collect();
    // Backdate an hour for clock skew; the lifetime counts from not_before (826 days once failed).
    let not_before = OffsetDateTime::now_utc() - Duration::hours(1);
    params.not_before = not_before;
    params.not_after = not_before + Duration::days(LEAF_DAYS);
    params.serial_number = Some(serial());
    Ok(params)
}

/// The CA's CRL in DER: signed now, with nothing revoked, good for `CRL_DAYS`. Made at each
/// request, so it never goes stale.
pub fn crl(paths: &Paths) -> io::Result<Vec<u8>> {
    let now = OffsetDateTime::now_utc();
    let params = CertificateRevocationListParams {
        this_update: now - Duration::hours(1),
        next_update: now + Duration::days(CRL_DAYS),
        crl_number: serial(),
        issuing_distribution_point: None,
        revoked_certs: Vec::new(),
        // As the CA's own key identifier, which rcgen derives the same way.
        key_identifier_method: KeyIdMethod::Sha256,
    };
    Ok(params.signed_by(&issuer(paths)?).map_err(err)?.der().to_vec())
}

/// Answers one HTTP request for the CRL, as Windows' revocation check asks (D-066): GET or HEAD of
/// `CRL_PATH`. Anything else is a 404. The caller sets a read timeout on the stream.
pub fn serve_crl(mut stream: impl Read + Write, paths: &Paths) {
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 8 * 1024 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
    }
    let line = String::from_utf8_lossy(&head);
    let mut words = line.split_whitespace();
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let found = matches!(method, "GET" | "HEAD") && target == CRL_PATH;
    let (status, body) = match found.then(|| crl(paths)) {
        Some(Ok(der)) => ("200 OK", der),
        Some(Err(e)) => ("500 Internal Server Error", format!("{e}\n").into_bytes()),
        None => ("404 Not Found", b"not found\n".to_vec()),
    };
    let kind = if status.starts_with("200") { "application/pkix-crl" } else { "text/plain" };
    let mut reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    if method != "HEAD" {
        reply.extend_from_slice(&body);
    }
    let _ = stream.write_all(&reply);
}

/// The names a certificate was issued for, recorded beside it like its expiry. Leaves from before
/// D-065 have no such file, so they are reissued once with the subdomains.
fn names_file(cert: &Path) -> PathBuf {
    cert.with_extension("names")
}

fn same_names(cert: &Path, names: &[String]) -> bool {
    fs::read_to_string(names_file(cert)).is_ok_and(|s| s.lines().eq(names.iter().map(String::as_str)))
}

/// Expiry is recorded next to the cert at issue time, so checking it needs no X.509 parser.
fn expiry_file(cert: &Path) -> PathBuf {
    cert.with_extension("expires")
}

fn expiring(cert: &Path) -> bool {
    let Some(expires) = fs::read_to_string(expiry_file(cert)).ok().and_then(|s| s.trim().parse::<i64>().ok()) else {
        return true;
    };
    expires - OffsetDateTime::now_utc().unix_timestamp() < RENEW_BEFORE_DAYS * 86_400
}

/// System CA bundles: macOS first; the Linux path keeps the test suite runnable in CI.
const SYSTEM_BUNDLES: [&str; 2] = ["/etc/ssl/cert.pem", "/etc/ssl/certs/ca-certificates.crt"];

pub fn cacert(paths: &Paths) -> PathBuf {
    dir(paths).join("cacert.pem")
}

/// D-008: PHP trusts the system bundle plus the Devid CA. Rewritten only when its content changes.
/// Windows keeps its roots in its Root store, not in a file, so there the bundle is the store's
/// certificates (D-066). Windows fetches some public roots only when a check first needs them, so
/// a root it has not fetched yet is not in the bundle.
pub fn write_cacert(paths: &Paths) -> io::Result<()> {
    let mut bundle = match cfg!(windows) {
        true => {
            let lf = pem::EncodeConfig::new().set_line_ending(pem::LineEnding::LF);
            let roots = crate::sys::root_certificates()?;
            roots.into_iter().map(|der| pem::encode_config(&pem::Pem::new("CERTIFICATE", der), lf)).collect()
        }
        false => {
            let source = SYSTEM_BUNDLES
                .iter()
                .find(|p| Path::new(p).is_file())
                .ok_or_else(|| err("no system CA bundle found"))?;
            fs::read_to_string(source)?
        }
    };
    if !bundle.ends_with('\n') {
        bundle.push('\n');
    }
    bundle.push_str(&format!("\n# {CA_NAME}\n"));
    bundle.push_str(&fs::read_to_string(ca_cert(paths))?);
    if fs::read_to_string(cacert(paths)).is_ok_and(|old| old == bundle) {
        return Ok(());
    }
    let tmp = cacert(paths).with_extension("tmp");
    fs::write(&tmp, bundle)?;
    fs::rename(tmp, cacert(paths))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn ca_and_site_certificates_verify() {
        let home = std::env::temp_dir().join(format!("devid-ca-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let paths = Paths { home: home.clone() };

        assert!(ensure_ca(&paths, "test").unwrap(), "created on first call");
        assert!(!ensure_ca(&paths, "test").unwrap(), "kept on the next call");
        #[cfg(unix)]
        let mode =
            |path: PathBuf| std::os::unix::fs::PermissionsExt::mode(&fs::metadata(path).unwrap().permissions()) & 0o777;
        #[cfg(unix)]
        assert_eq!(mode(ca_key(&paths)), 0o600, "CA key is private");

        assert!(ensure_site_cert(&paths, "blog.test").unwrap());
        assert!(!ensure_site_cert(&paths, "blog.test").unwrap(), "not reissued while valid");
        #[cfg(unix)]
        assert_eq!(mode(site_key(&paths, "blog.test")), 0o600);

        // An independent verifier: the leaf chains to the CA and is valid for its host and TLS servers.
        let out = Command::new("openssl")
            .args(["verify", "-purpose", "sslserver", "-CAfile"])
            .arg(ca_cert(&paths))
            .arg(site_cert(&paths, "blog.test"))
            .output()
            .expect("openssl is installed");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr)
        );
        let text = Command::new("openssl")
            .args(["x509", "-noout", "-text", "-in"])
            .arg(site_cert(&paths, "blog.test"))
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&text.stdout);
        assert!(text.contains("DNS:blog.test, DNS:*.blog.test"), "SANs: the host and its subdomains");
        assert!(text.contains("TLS Web Server Authentication"), "serverAuth EKU present");

        // Name constraints: the CA is only valid for *.test, so a leaf for a real domain fails
        // verification even though the same CA signed it.
        let ca_text =
            Command::new("openssl").args(["x509", "-noout", "-text", "-in"]).arg(ca_cert(&paths)).output().unwrap();
        assert!(String::from_utf8_lossy(&ca_text.stdout).contains("Permitted:"), "name constraints present");
        ensure_site_cert(&paths, "www.example.com").unwrap();
        let out = Command::new("openssl")
            .args(["verify", "-purpose", "sslserver", "-CAfile"])
            .arg(ca_cert(&paths))
            .arg(site_cert(&paths, "www.example.com"))
            .output()
            .unwrap();
        assert!(!out.status.success(), "a non-.test leaf must not verify");

        // A leaf from before D-065 (no names file) is reissued once, then kept.
        fs::remove_file(names_file(&site_cert(&paths, "blog.test"))).unwrap();
        assert!(ensure_site_cert(&paths, "blog.test").unwrap(), "reissued with the subdomains");
        assert!(!ensure_site_cert(&paths, "blog.test").unwrap(), "kept afterwards");

        // An expiring leaf is reissued.
        fs::write(expiry_file(&site_cert(&paths, "blog.test")), "0").unwrap();
        assert!(ensure_site_cert(&paths, "blog.test").unwrap());

        // Changing the TLD replaces the CA (and drops the old leaves).
        assert!(ensure_ca(&paths, "localhost").unwrap());
        assert!(!site_cert(&paths, "blog.test").exists());
        ensure_ca(&paths, "test").unwrap();

        // cacert.pem = system bundle + the Devid CA. Windows keeps its roots in a store, not in a
        // bundle file; W3c gives PHP a bundle there.
        #[cfg(unix)]
        {
            write_cacert(&paths).unwrap();
            let bundle = fs::read_to_string(cacert(&paths)).unwrap();
            assert!(bundle.ends_with(&fs::read_to_string(ca_cert(&paths)).unwrap()));
        }

        fs::remove_dir_all(&home).unwrap();
    }

    /// Windows (D-066): a leaf names the CRL, and the CRL the daemon serves is the CA's, current and
    /// with nothing revoked. openssl checks both, independently of rcgen.
    #[test]
    fn a_leaf_names_the_crl_and_the_crl_is_the_cas() {
        use std::net::{TcpListener, TcpStream};
        let home = std::env::temp_dir().join(format!("devid-crl-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let paths = Paths { home: home.clone() };
        ensure_ca(&paths, "test").unwrap();
        let openssl = |args: &[&str], file: &Path| {
            let out =
                Command::new("openssl").args(args).arg(file).arg("-noout").output().expect("openssl is installed");
            (
                out.status.success(),
                format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
            )
        };

        let url = "http://127.0.0.1:9081/devid-ca.crl";
        for crl in [Some(url.to_string()), None] {
            let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
            let names = site_names("shop.test");
            let leaf = leaf_params("shop.test", &names, crl.clone()).unwrap().signed_by(&key, &issuer(&paths).unwrap());
            let file = home.join("leaf.pem");
            fs::write(&file, leaf.unwrap().pem()).unwrap();
            let (ok, text) = openssl(&["x509", "-text", "-in"], &file);
            assert!(ok, "{text}");
            assert_eq!(text.contains("CRL Distribution Points"), crl.is_some(), "{text}");
            assert_eq!(text.contains(&format!("URI:{url}")), crl.is_some(), "{text}");
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server_paths = paths.clone();
        let server = std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                serve_crl(stream.unwrap(), &server_paths);
            }
        });
        let ask = |request: &str| {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut reply = Vec::new();
            stream.read_to_end(&mut reply).unwrap();
            let end = reply.windows(4).position(|w| w == b"\r\n\r\n").expect("a head") + 4;
            (String::from_utf8_lossy(&reply[..end]).to_string(), reply[end..].to_vec())
        };
        let (head, body) =
            ask("GET /devid-ca.crl HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: Microsoft-CryptoAPI/10.0\r\n\r\n");
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n") && head.contains("Content-Type: application/pkix-crl\r\n"));
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())), "{head}");
        let file = home.join("devid-ca.crl");
        fs::write(&file, &body).unwrap();
        let ca = ca_cert(&paths);
        let (ok, text) = openssl(&["crl", "-inform", "DER", "-text", "-CAfile", ca.to_str().unwrap(), "-in"], &file);
        assert!(ok && text.contains("verify OK"), "signed by the CA: {text}");
        assert!(text.contains("No Revoked Certificates") && text.contains("Next Update"), "{text}");
        let (head, body) = ask("HEAD /devid-ca.crl HTTP/1.1\r\n\r\n");
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n") && body.is_empty());
        let (head, _) = ask("GET / HTTP/1.1\r\n\r\n");
        assert!(head.starts_with("HTTP/1.1 404 Not Found\r\n"), "{head}");
        server.join().unwrap();
        fs::remove_dir_all(&home).unwrap();
    }
}
