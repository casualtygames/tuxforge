//! Updates ForeverForge itself from signed Codeberg releases.
//!
//! release.sh uploads two assets per release: the AppImage and a
//! signature. The signature is Ed25519 over `foreverforge <version> <sha256>`,
//! made with a key that never leaves the developer's machine. The app only
//! installs a binary whose hash, version and signature all match, so neither
//! a changed upload nor an older release passed off as new is accepted.
use super::*;
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::Digest;

const LATEST: &str = "https://codeberg.org/api/v1/repos/casualty/forever-forge/releases/latest";
/// The release file for a version, as release.sh names it.
pub fn appimage(version: &str) -> String {
    format!("ForeverForge-{version}-x86_64.AppImage")
}
/// Public half of the release signing key (~/.config/foreverforge-release).
const PUBLIC_KEY: &str = "036c44f29ea0033e0f921691db67057ba7a8466ff93925d08334a413ff2f02e0";
// AppImages bundle WebKitGTK, so they are large.
const MAX: u64 = 256 << 20;

pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
fn client() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        // Release downloads may redirect, but only within Codeberg.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let codeberg = attempt.url().scheme() == "https"
                && attempt.url().host_str() == Some("codeberg.org");
            if attempt.previous().len() < 5 && codeberg {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()?)
}
fn hex(s: &str) -> Result<Vec<u8>> {
    ensure!(s.len() % 2 == 0, "Invalid hex");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(Into::into))
        .collect()
}
fn newer(tag: &str) -> Result<bool> {
    Ok(number(tag)? > number(current())?)
}
/// The exact bytes the release signature covers.
pub fn message(version: &str, sha256: &str) -> String {
    format!("foreverforge {version} {sha256}")
}
/// Checks an Ed25519 signature over a release, against `key`.
fn verify(key: &[u8], version: &str, sha256: &str, signature: &[u8]) -> Result<()> {
    let key = VerifyingKey::from_bytes(key.try_into().context("Invalid public key")?)?;
    let signature = Signature::from_slice(signature).context("Invalid signature")?;
    key.verify_strict(message(version, sha256).as_bytes(), &signature)
        .context("Signature does not match. Update refused.")
}

/// The latest release, and whether it is newer than this build.
pub fn check() -> Result<Value> {
    let response = client()?
        .get(LATEST)
        .header("Accept", "application/json")
        .send()?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        // No release published yet.
        return Ok(json!({"current":current(),"latest":current(),"newer":false,"notes":""}));
    }
    let r: Value = response.error_for_status()?.json()?;
    let tag = r["tag_name"].as_str().context("Release has no version")?;
    let version = tag.trim_start_matches('v');
    let file = appimage(version);
    let ready = [file.clone(), file + ".sig"].iter().all(|n| {
        r["assets"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x["name"] == *n))
    });
    Ok(json!({
        "current": current(),
        "latest": version,
        "newer": ready && newer(version)?,
        // Plain text: the frontend shows it as text, never as HTML.
        "notes": r["body"].as_str().unwrap_or("").chars().take(4000).collect::<String>(),
        "url": r["html_url"].as_str().filter(|u| u.starts_with("https://codeberg.org/")),
    }))
}
fn download(c: &reqwest::blocking::Client, url: &str, limit: u64) -> Result<Vec<u8>> {
    let u = reqwest::Url::parse(url)?;
    ensure!(
        u.scheme() == "https" && u.host_str() == Some("codeberg.org"),
        "Unexpected download origin"
    );
    let mut bytes = vec![];
    c.get(u)
        .send()?
        .error_for_status()?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    ensure!((bytes.len() as u64) <= limit, "Download too large");
    Ok(bytes)
}
/// Downloads, verifies and installs the latest release over the running
/// binary. Takes effect on the next start.
pub fn install() -> Result<Value> {
    let c = client()?;
    let r: Value = c
        .get(LATEST)
        .header("Accept", "application/json")
        .send()?
        .error_for_status()?
        .json()?;
    let version = r["tag_name"]
        .as_str()
        .context("Release has no version")?
        .trim_start_matches('v')
        .to_string();
    ensure!(newer(&version)?, "Already up to date");
    let asset = |name: &str| -> Result<String> {
        r["assets"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["name"] == name))
            .and_then(|x| x["browser_download_url"].as_str())
            .map(String::from)
            .with_context(|| format!("Release is missing {name}"))
    };
    let file = appimage(&version);
    let binary = download(&c, &asset(&file)?, MAX)?;
    let signature = download(&c, &asset(&(file + ".sig"))?, 1024)?;
    let sha256: String = sha2::Sha256::digest(&binary)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    verify(&hex(PUBLIC_KEY)?, &version, &sha256, &signature)?;
    // An ELF file with the type 2 AppImage magic at byte 8.
    ensure!(
        binary.starts_with(b"\x7fELF") && binary.get(8..11) == Some(b"AI\x02"),
        "Not an AppImage"
    );
    let exe = target()?;
    // Write beside it, then rename over it. The running process keeps its
    // old copy until it restarts.
    let dir = exe.parent().context("Unknown install folder")?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".foreverforge-update")
        .tempfile_in(dir)
        .context("Can't write to the install folder")?;
    tmp.write_all(&binary)?;
    tmp.as_file().sync_all()?;
    fs::set_permissions(
        tmp.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )?;
    tmp.persist(&exe)?;
    Ok(json!({"version": version}))
}
/// The file to replace. Inside an AppImage the running program is an
/// unpacked copy, so the AppImage runtime's $APPIMAGE names the real file.
/// Without it (a plain development build), the binary itself is replaced.
fn target() -> Result<std::path::PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(p) => {
            let p = std::path::PathBuf::from(p).canonicalize()?;
            ensure!(p.is_file(), "AppImage not found at {}", p.display());
            Ok(p)
        }
        None => Ok(std::env::current_exe()?.canonicalize()?),
    }
}

#[test]
fn signatures() {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(&[7; 32]);
    let public = key.verifying_key().to_bytes();
    let sha = "ab".repeat(32);
    let sig = key.sign(message("0.2.0", &sha).as_bytes()).to_bytes();
    assert!(verify(&public, "0.2.0", &sha, &sig).is_ok());
    // A different file, or the same file claimed as another version, fails.
    assert!(verify(&public, "0.2.0", &"cd".repeat(32), &sig).is_err());
    assert!(verify(&public, "0.3.0", &sha, &sig).is_err());
    assert!(verify(&public, "0.2.0", &sha, &sig[..63]).is_err());
    let other = SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes();
    assert!(verify(&other, "0.2.0", &sha, &sig).is_err());
    assert_eq!(hex(PUBLIC_KEY).unwrap().len(), 32);
}
#[test]
fn versions() {
    assert!(number("v0.10.0").unwrap() > number("0.9.1").unwrap());
    assert!(number("0.1.0").unwrap() == number("0.1").unwrap());
}
#[test]
fn openssl_signature_verifies() {
    // Made by release.sh's openssl command with the real signing key, over
    // `foreverforge 0.0.0 000…0`. Proves the two sides agree on the format.
    let sig = hex("871b1e900dd9cf51aac5d24ee08eb706ea30a940d35cd27a1dabba55a6d809f0ce9c568890fd67cb737313d0ce348628f2ee8534b9ed8eea81471729497f990f").unwrap();
    let key = hex(PUBLIC_KEY).unwrap();
    assert!(verify(&key, "0.0.0", &"0".repeat(64), &sig).is_ok());
    assert!(verify(&key, "0.0.1", &"0".repeat(64), &sig).is_err());
}
