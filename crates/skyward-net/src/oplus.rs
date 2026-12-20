//! OPlus CN full OTA catalogs and expiring download addresses.
//!
//! Protocol reference: JerryTse-OSS/OPlus-Tracker at
//! bfc1e9780ece1bd17d8c43d592f5c32707b4c179 (GPL-3.0),
//! C16_transer.py, tomboy_pro.py and config.py, designed by Jerry Tse.
//! Catalog: https://roms.danielspringer.at/api/ota.php?help=1

use aes::cipher::{KeyIvInit, StreamCipher};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::{rngs::OsRng, RngCore};
use rsa::{pkcs8::DecodePublicKey, Oaep, RsaPublicKey};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;

use crate::release::Release;

/// PJE110/CN metadata mirror. Official download hosts are checked separately.
pub const CATALOG: &str = "https://ota.rkbkosp.cn/api/ota.php";
const OFFICIAL: &str = "https://component-ota-cn.allawntech.com/update/v3";
const CACHE_FOR: Duration = Duration::from_secs(900);
const CN_KEY: &str = "-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEApXYGXQpNL7gmMzzvajHa\noZIHQQvBc2cOEhJc7/tsaO4sT0unoQnwQKfNQCuv7qC1Nu32eCLuewe9LSYhDXr9\nKSBWjOcCFXVXteLO9WCaAh5hwnUoP/5/Wz0jJwBA+yqs3AaGLA9wJ0+B2lB1vLE4\nFZNE7exUfwUc03fJxHG9nCLKjIZlrnAAHjRCd8mpnADwfkCEIPIGhnwq7pdkbamZ\ncoZfZud1+fPsELviB9u447C6bKnTU4AaMcR9Y2/uI6TJUTcgyCp+ilgU0JxemrSI\nPFk3jbCbzamQ6Shkw/jDRzYoXpBRg/2QDkbq+j3ljInu0RHDfOeXf3VBfHSnQ66H\nCwIDAQAB\n-----END PUBLIC KEY-----";

/// The immutable selection; CDN links are deliberately not part of its identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub model: String,
    pub region: String,
    pub ota_version: String,
    pub source_url: String,
    pub previous_ota: Option<String>,
    pub build_timestamp: Option<String>,
    pub security_patch: Option<String>,
    pub changelog_url: Option<String>,
    pub is_latest: bool,
    /// Plain-text changelog fetched after the catalog was read.
    pub changelog: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    api_version: String,
    releases: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    model: String,
    region: String,
    version: String,
    ota_version: String,
    source_url: String,
    md5: Option<String>,
    size: Option<u64>,
    #[serde(default)]
    build_timestamp: Option<String>,
    #[serde(default)]
    security_patch: Option<String>,
    #[serde(default)]
    changelog_url: Option<String>,
    #[serde(default)]
    is_latest: bool,
}

fn model_code(model: &str) -> bool {
    !model.is_empty() && model.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn ota_timestamp(ota: &str, model: &str) -> Result<u64> {
    ensure!(
        ota.starts_with(&format!("{model}_")) && ota.bytes().all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b)),
        "OTA version does not match the selected model"
    );
    let stamp = ota.rsplit('_').next().unwrap_or_default();
    ensure!(stamp.len() == 12 || stamp.len() == 14, "OTA version has no full build timestamp");
    let value: u64 = stamp.parse().context("invalid OTA build timestamp")?;
    Ok(if stamp.len() == 12 { value * 100 } else { value })
}

pub fn valid_md5(md5: &str) -> bool {
    md5.len() == 32 && md5.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Only official HTTPS download hosts are accepted from the public catalog.
fn download_url(url: &str) -> Result<Url> {
    let parsed = Url::parse(url).context("invalid OPlus download address")?;
    let host = parsed.host_str().context("OPlus download has no host")?;
    ensure!(
        parsed.scheme() == "https" && parsed.username().is_empty() && parsed.password().is_none() && parsed.port_or_known_default() == Some(443),
        "OPlus download requires HTTPS without credentials"
    );
    ensure!(
        ["allawnfs.com", "allawntech.com", "allawnos.com"].iter().any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}"))),
        "OPlus download is not on an official host"
    );
    ensure!(parsed.fragment().is_none(), "OPlus download has a fragment");
    Ok(parsed)
}

/// Return newest first. Previous versions are based on vendor build times,
/// never the API's display-version order or the phone's current version.
pub fn catalog_releases(body: &str, model: &str, region: &str) -> Result<Vec<Release>> {
    ensure!(model_code(model) && region == "CN", "unsupported OPlus model or region");
    let catalog: Catalog = serde_json::from_str(body).context("read the OPlus catalog")?;
    ensure!(catalog.api_version == "1", "unsupported OPlus catalog API version");
    let mut entries = Vec::new();
    let mut ids = HashSet::new();
    let mut versions = HashSet::new();
    for entry in catalog.releases {
        ensure!(entry.model == model && entry.region == region, "catalog returned another model or region");
        ensure!(
            !entry.id.is_empty() && ids.insert(entry.id.clone()) && versions.insert(entry.ota_version.clone()),
            "catalog contains duplicate releases"
        );
        let timestamp = ota_timestamp(&entry.ota_version, model)?;
        ensure!(entry.version.starts_with(&format!("{model}_")), "catalog display version is for another model");
        download_url(&entry.source_url)?;
        if let Some(md5) = &entry.md5 {
            ensure!(valid_md5(md5), "catalog has an invalid MD5");
        }
        ensure!(entry.size != Some(0), "catalog has an empty package");
        entries.push((timestamp, entry));
    }
    entries.sort_by_key(|(timestamp, _)| *timestamp);
    let mut previous = None;
    let mut releases = Vec::new();
    for (_, entry) in entries {
        let source = Source {
            id: entry.id,
            model: entry.model,
            region: entry.region,
            ota_version: entry.ota_version.clone(),
            source_url: entry.source_url.clone(),
            previous_ota: previous,
            build_timestamp: entry.build_timestamp,
            security_patch: entry.security_patch,
            changelog_url: entry.changelog_url,
            is_latest: entry.is_latest,
            changelog: None,
        };
        previous = Some(entry.ota_version.clone());
        releases.push(Release {
            name: format!("{}-{}.zip", entry.ota_version, entry.md5.as_deref().unwrap_or("unverified").to_lowercase()),
            version: entry.version,
            urls: vec![entry.source_url],
            md5: entry.md5.unwrap_or_default().to_lowercase(),
            size: String::new(),
            length: entry.size,
            oplus: Some(Box::new(source)),
        });
    }
    releases.reverse();
    Ok(releases)
}

/// Fetch a ColorOS changelog page and turn it into plain text for the update page.
pub fn changelog(agent: &ureq::Agent, url: &str) -> Result<String> {
    download_url(url)?;
    let mut response = agent.get(url).call().with_context(|| format!("ask for changelog {url}"))?;
    let status = response.status();
    ensure!(status.is_success(), "changelog replied {status}");
    let body = response.body_mut().read_to_string().context("read changelog")?;
    Ok(html_text(&body))
}

fn html_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut i = 0;
    while i < html.len() {
        let rest = &html[i..];
        let Some(open) = rest.find('<') else { out.push_str(rest); break; };
        out.push_str(&rest[..open]);
        i += open;
        let rest = &html[i..];
        if rest.starts_with("<!--") {
            if let Some(end) = rest.find("-->") { i += end + 3; continue; }
            break;
        }
        let Some(end) = rest.find('>') else { break; };
        let tag = &rest[1..end];
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_ascii_lowercase();
        if !tag.starts_with('/') && matches!(name.as_str(), "script" | "style" | "title") {
            let close = format!("</{name}");
            if let Some(at) = lower[i + end + 1..].find(&close) {
                let after = i + end + 1 + at;
                if let Some(gt) = html[after..].find('>') { i = after + gt + 1; continue; }
            }
            break;
        }
        if matches!(name.as_str(), "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") { out.push('\n'); }
        i += end + 1;
    }
    let text = out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'");
    text.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
}

struct Cached {
    at: Instant,
    etag: Option<String>,
    releases: Vec<Release>,
}

/// Recovery-process cache; the catalog recommends at least 900 s between polls.
#[derive(Default)]
pub struct CatalogCache {
    entries: HashMap<String, Cached>,
}

impl CatalogCache {
    pub fn ask(&mut self, agent: &ureq::Agent, server: &str, model: &str, region: &str) -> Result<Vec<Release>> {
        ensure!(model_code(model) && region == "CN", "unsupported OPlus model or region");
        let mut url = Url::parse(server).context("invalid catalog address")?;
        ensure!(
            url.scheme() == "https" && url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none(),
            "catalog requires an HTTPS endpoint without query parameters"
        );
        url.query_pairs_mut().append_pair("model", model).append_pair("region", region);
        let key = url.to_string();
        let cached = self.entries.get(&key);
        if let Some(cached) = cached.filter(|c| c.at.elapsed() < CACHE_FOR) {
            return Ok(cached.releases.clone());
        }
        let mut request = agent.get(&key);
        if let Some(etag) = cached.and_then(|c| c.etag.as_deref()) {
            request = request.header("If-None-Match", etag);
        }
        let mut response = request.call().context("ask the OPlus catalog")?;
        if response.status().as_u16() == 304 {
            let cached = self.entries.get_mut(&key).context("catalog returned 304 without a cached answer")?;
            cached.at = Instant::now();
            return Ok(cached.releases.clone());
        }
        ensure!(response.status().as_u16() == 200, "catalog answered {}", response.status());
        let etag = response.headers().get("ETag").and_then(|v| v.to_str().ok()).map(str::to_string);
        let body = response.body_mut().read_to_string().context("read the catalog response")?;
        let releases = catalog_releases(&body, model, region)?;
        self.entries.insert(key, Cached { at: Instant::now(), etag, releases: releases.clone() });
        Ok(releases)
    }
}

pub fn catalog(agent: &ureq::Agent, server: &str, model: &str, region: &str) -> Result<Vec<Release>> {
    static CACHE: OnceLock<Mutex<CatalogCache>> = OnceLock::new();
    CACHE
        .get_or_init(|| Mutex::new(CatalogCache::default()))
        .lock()
        .map_err(|_| anyhow::anyhow!("catalog cache is unavailable"))?
        .ask(agent, server, model, region)
}

/// Resolve the gate with redirects disabled, so no OTA file is downloaded here.
/// PKI/keybox-only `/download` gates require device attestation and are refused.
pub fn resolve(agent: &ureq::Agent, source: &str) -> Result<String> {
    let parsed = download_url(source)?;
    if parsed.path().ends_with(".zip") {
        return Ok(parsed.to_string());
    }
    ensure!(parsed.path() == "/downloadCheck", "unsupported OPlus gate; device attestation may be required");
    let response = agent
        .get(source)
        .header("userId", "oplus-ota|00000001")
        .header("Range", "bytes=0-")
        .config()
        .max_redirects(0)
        .build()
        .call()
        .context("resolve the OPlus download gate")?;
    ensure!(response.status().as_u16() == 302, "OPlus gate answered {}", response.status());
    let location = response.headers().get("Location").context("OPlus gate has no Location")?.to_str().context("invalid OPlus Location")?;
    let direct = download_url(location)?;
    ensure!(direct.path().ends_with(".zip"), "OPlus gate did not return a ZIP address");
    if let Some((_, expires)) = direct.query_pairs().find(|(key, _)| key == "Expires") {
        let expires: u64 = expires.parse().context("invalid CDN expiry time")?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).context("clock is before the Unix epoch")?.as_secs();
        ensure!(expires > now + 30, "OPlus gate returned an expired CDN address");
    }
    Ok(direct.to_string())
}

#[derive(Debug)]
pub struct Official {
    pub ota_version: String,
    pub version: String,
    pub md5: String,
    pub length: u64,
    pub source_url: String,
}

#[derive(Debug)]
pub struct TargetChanged;

impl std::fmt::Display for TargetChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OPlus no longer offers the selected target package")
    }
}

impl std::error::Error for TargetChanged {}

fn crypt(data: &mut [u8], key: &[u8; 32], iv: &[u8; 16]) {
    ctr::Ctr128BE::<aes::Aes256>::new(key.into(), iv.into()).apply_keystream(data);
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "responseCode")]
    code: u32,
    body: Option<String>,
}

#[derive(Deserialize)]
struct Sealed {
    cipher: String,
    iv: String,
}

fn official_answer(body: &str, key: &[u8; 32]) -> Result<Official> {
    let sealed: Sealed = serde_json::from_str(body).context("read the sealed OPlus answer")?;
    let iv: [u8; 16] = B64.decode(sealed.iv).context("invalid OPlus IV")?.try_into().map_err(|_| anyhow::anyhow!("invalid OPlus IV length"))?;
    let mut clear = B64.decode(sealed.cipher).context("invalid OPlus ciphertext")?;
    crypt(&mut clear, key, &iv);
    let value: serde_json::Value = serde_json::from_slice(&clear).context("open the OPlus answer")?;
    let text = |v: &serde_json::Value, name: &str| -> Result<String> {
        v.get(name).and_then(|v| v.as_str()).map(str::to_string).with_context(|| format!("OPlus answer has no {name}"))
    };
    let ota_version = text(&value, "realOtaVersion").or_else(|_| text(&value, "otaVersion"))?;
    let version = text(&value, "realVersionName").or_else(|_| text(&value, "versionName"))?;
    let components = value["components"].as_array().context("OPlus answer has no components")?;
    // Full OTA queries send no component baselines. Do not turn a modular or
    // ambiguous multi-component answer into an installable full-system package.
    // PJE110 identifies its full OTA as my_manifest; other OPlus releases
    // use System. The selected catalog's OTA identity, hash and size are
    // checked separately before any returned address can be used.
    ensure!(
        components.len() == 1 && matches!(components[0]["componentName"].as_str(), Some("System" | "my_manifest")),
        "OPlus answer is not one full-system package"
    );
    let component_version = text(&components[0], "componentVersion")?;
    // my_manifest appends a revision and digest (e.g. .97.49bba3bb) to
    // the package OTA version. Require the complete OTA prefix boundary.
    let suffix = component_version.strip_prefix(&ota_version);
    ensure!(
        suffix.is_some_and(|s| s.is_empty() || (s.starts_with('.') && s.len() > 1 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'))),
        "OPlus component does not belong to the release"
    );
    let packet = &components[0]["componentPackets"];
    let md5 = text(packet, "md5")?.to_lowercase();
    ensure!(valid_md5(&md5), "OPlus answer has no valid package MD5");
    let length =
        packet["size"].as_u64().or_else(|| packet["size"].as_str().and_then(|v| v.parse().ok())).context("OPlus answer has no package size")?;
    ensure!(length > 0, "OPlus answer has an empty package");
    let source_url =
        text(packet, "manualUrl")?.replace("https://gauss-otacostauto-cn.allawnfs.com/", "https://gauss-componentotacostmanual-cn.allawnfs.com/");
    download_url(&source_url)?;
    Ok(Official { ota_version, version, md5, length, source_url })
}

/// Query the official CN server using a complete earlier OTA version. The
/// response is not assumed to be its immediate successor; callers pin it.
pub fn query(agent: &ureq::Agent, model: &str, previous_ota: &str) -> Result<Official> {
    ensure!(model_code(model), "invalid OPlus model");
    ota_timestamp(previous_ota, model)?;
    let public_key = RsaPublicKey::from_public_key_pem(CN_KEY).context("read the OPlus CN public key")?;
    for mode in ["manual", "taste"] {
        let mut key = [0u8; 32];
        let mut iv = [0u8; 16];
        let mut device = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        OsRng.fill_bytes(&mut iv);
        OsRng.fill_bytes(&mut device);
        let device_id: String = device.iter().map(|b| format!("{b:02X}")).collect();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).context("clock is before the Unix epoch")?;
        let protected = B64
            .encode(public_key.encrypt(&mut OsRng, Oaep::new::<sha1::Sha1>(), B64.encode(key).as_bytes()).context("protect the OPlus session key")?);
        let protection = serde_json::json!({"SCENE_1": {"protectedKey": protected, "version": (now.as_nanos() + 86_400_000_000_000u128).to_string(), "negotiationVersion": "1615879139745"}}).to_string();
        let mut body = serde_json::to_vec(
            &serde_json::json!({"mode":"0", "time":now.as_millis() as u64, "isRooted":"0", "isLocked":true, "type":"0", "deviceId":"0".repeat(64), "opex":{"check":true}, "isSuportPki":false}),
        )?;
        crypt(&mut body, &key, &iv);
        let payload = serde_json::json!({"params": serde_json::json!({"cipher":B64.encode(body), "iv":B64.encode(iv)}).to_string()}).to_string();
        let mut response = agent
            .post(OFFICIAL)
            .header("language", "zh-CN")
            .header("newLanguage", "zh-CN")
            .header("androidVersion", "unknown")
            .header("colorOSVersion", "unknown")
            .header("romVersion", "unknown")
            .header("infVersion", "1")
            .header("otaVersion", previous_ota)
            .header("model", model)
            .header("mode", mode)
            .header("nvCarrier", "10010111")
            .header("pipelineKey", "ALLNET")
            .header("operator", "ALLNET")
            .header("companyId", "")
            .header("version", "2")
            .header("deviceId", &device_id)
            .header("protectedKey", &protection)
            .header("Content-Type", "application/json; charset=utf-8")
            .send(payload.as_bytes())
            .context("query the official OPlus server")?;
        ensure!(response.status().as_u16() == 200, "OPlus query HTTP status {}", response.status());
        let envelope: Envelope = serde_json::from_str(&response.body_mut().read_to_string().context("read the official OPlus response")?)
            .context("read the OPlus envelope")?;
        if envelope.code == 2004 && mode == "manual" {
            continue;
        }
        ensure!(envelope.code == 200, "OPlus query response code {}", envelope.code);
        return official_answer(envelope.body.as_deref().context("OPlus response has no body")?, &key);
    }
    bail!("OPlus has no package after the submitted version")
}

/// Refuse a refresh that would resume a different package, even if the official
/// server has advanced beyond the catalog entry the user selected.
pub fn check_refresh(selected: &Release, fresh: &Official) -> Result<()> {
    let source = selected.oplus.as_ref().context("release has no OPlus identity")?;
    ensure!(source.ota_version == fresh.ota_version && selected.version == fresh.version, TargetChanged);
    ensure!(valid_md5(&selected.md5) && selected.md5.eq_ignore_ascii_case(&fresh.md5), TargetChanged);
    ensure!(selected.length.is_none_or(|length| length == fresh.length), TargetChanged);
    Ok(())
}

/// Obtain a fresh CDN link immediately before downloading, and once more on
/// refusal. If the catalog's gate has expired, try the preceding catalog OTA.
pub fn locate(agent: &ureq::Agent, selected: &Release) -> Result<Vec<String>> {
    locate_with(selected, &mut |url| resolve(agent, url), &mut |model, previous| query(agent, model, previous))
}

fn locate_with(
    selected: &Release,
    resolve: &mut dyn FnMut(&str) -> Result<String>,
    query: &mut dyn FnMut(&str, &str) -> Result<Official>,
) -> Result<Vec<String>> {
    let source = selected.oplus.as_ref().context("release has no OPlus identity")?;
    ensure!(source.region == "CN" && valid_md5(&selected.md5), "this catalog release has no verified package MD5");
    if let Ok(direct) = resolve(&source.source_url) {
        return Ok(vec![direct]);
    }
    let previous = source.previous_ota.as_deref().context("gate unavailable and catalog has no preceding OTA version")?;
    let fresh = query(&source.model, previous)?;
    check_refresh(selected, &fresh)?;
    Ok(vec![resolve(&fresh.source_url)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(version: u32, timestamp: &str) -> serde_json::Value {
        json!({"id":format!("release-{version}"), "model":"PJE110", "region":"CN",
            "version":format!("PJE110_16.0.5.{version}(CN01)"),
            "ota_version":format!("PJE110_11.F.32_{version}_{timestamp}"),
            "source_url":"https://component-ota-cn.allawntech.com/downloadCheck?test=1",
            "md5":"e24f761bbadffeab86ecf56ce42b1434", "size":8286646646u64,
            "build_timestamp":"2026-10-19T15:34:00", "security_patch":"2026-10-05",
            "changelog_url":"https://gauss-compotacostauto-cn.allawnfs.com/remove-x/component-ota/c.html",
            "is_latest": true})
    }

    fn catalog(entries: Vec<serde_json::Value>) -> String {
        json!({"api_version":"1", "releases":entries}).to_string()
    }

    fn selected() -> Release {
        catalog_releases(&catalog(vec![entry(1002, "202607172126"), entry(1301, "202610191534")]), "PJE110", "CN").unwrap().remove(0)
    }

    #[test]
    fn catalog_carries_build_metadata_for_choosing_a_release() {
        let releases = catalog_releases(&catalog(vec![entry(1301, "202610191534")]), "PJE110", "CN").unwrap();
        let source = releases[0].oplus.as_ref().unwrap();
        assert_eq!(source.build_timestamp.as_deref(), Some("2026-10-19T15:34:00"));
        assert_eq!(source.security_patch.as_deref(), Some("2026-10-05"));
        assert_eq!(source.changelog_url.as_deref(), Some("https://gauss-compotacostauto-cn.allawnfs.com/remove-x/component-ota/c.html"));
        assert!(source.is_latest);
    }

    #[test]
    fn changelog_html_is_reduced_to_readable_text() {
        assert_eq!(html_text("<style>x</style><p>Hello &amp; 世界</p><script>x</script><br>next"), "Hello & 世界\nnext");
    }

    #[test]
    fn catalog_pins_identity_and_previous_build_even_when_display_order_differs() {
        let releases = catalog_releases(&catalog(vec![entry(9, "202610191534"), entry(1000, "20260717212600")]), "PJE110", "CN").unwrap();
        assert!(releases[0].version.contains(".9("), "vendor timestamp determines latest");
        assert_eq!(releases[0].oplus.as_ref().unwrap().previous_ota.as_deref(), Some("PJE110_11.F.32_1000_20260717212600"));
        assert!(releases[1].oplus.as_ref().unwrap().previous_ota.is_none());
        assert!(!releases[0].name.contains('?'));
    }

    #[test]
    fn missing_hash_is_visible_but_not_downloadable() {
        let mut old = entry(300, "202511171936");
        old.as_object_mut().unwrap().remove("md5");
        old.as_object_mut().unwrap().remove("size");
        let r = catalog_releases(&catalog(vec![old]), "PJE110", "CN").unwrap().remove(0);
        assert!(!r.downloadable());
        assert_eq!(r.length, None);
    }

    #[test]
    fn catalog_rejects_wrong_models_regions_duplicates_and_invalid_metadata() {
        let good = entry(1301, "202610191534");
        let mut variants = Vec::new();
        for (key, value) in [
            ("model", json!("PJZ110")),
            ("region", json!("EU")),
            ("md5", json!("broken")),
            ("size", json!(0)),
            ("ota_version", json!("PJZ110_11.F.32_2320_202610191534")),
            ("source_url", json!("http://component-ota-cn.allawntech.com/downloadCheck")),
            ("source_url", json!("https://allawnfs.com.example.org/package.zip")),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            variants.push(bad);
        }
        for bad in variants {
            assert!(catalog_releases(&catalog(vec![bad]), "PJE110", "CN").is_err());
        }
        assert!(catalog_releases(&catalog(vec![good.clone(), good]), "PJE110", "CN").is_err());
    }

    #[test]
    fn a_refresh_cannot_silently_change_the_selected_package() {
        let selected = selected();
        let mut fresh = Official {
            ota_version: selected.oplus.as_ref().unwrap().ota_version.clone(),
            version: selected.version.clone(),
            md5: selected.md5.clone(),
            length: selected.length.unwrap(),
            source_url: "unused".into(),
        };
        check_refresh(&selected, &fresh).unwrap();
        fresh.md5 = "a".repeat(32);
        assert!(check_refresh(&selected, &fresh).unwrap_err().is::<TargetChanged>());
        fresh.md5 = selected.md5.clone();
        fresh.length += 1;
        assert!(check_refresh(&selected, &fresh).is_err());
        fresh.length -= 1;
        fresh.ota_version = "PJE110_11.F.99_9999_202611100000".into();
        assert!(check_refresh(&selected, &fresh).is_err());
    }

    fn hex<const N: usize>(text: &str) -> [u8; N] {
        std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
    }

    #[test]
    fn aes_ctr_matches_nist_sp800_38a_f5_5() {
        let key = hex("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4");
        let iv = hex("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff");
        let mut block = hex::<16>("6bc1bee22e409f96e93d7e117393172a");
        crypt(&mut block, &key, &iv);
        assert_eq!(block, hex("601ec313775789a5b7a7f504bbf3d228"));
        assert_eq!(
            RsaPublicKey::from_public_key_pem(CN_KEY)
                .unwrap()
                .encrypt(&mut OsRng, Oaep::new::<sha1::Sha1>(), B64.encode(key).as_bytes())
                .unwrap()
                .len(),
            256
        );
    }

    fn sealed(value: &serde_json::Value, key: &[u8; 32]) -> String {
        let iv = [7; 16];
        let mut bytes = serde_json::to_vec(value).unwrap();
        crypt(&mut bytes, key, &iv);
        json!({"cipher": B64.encode(bytes), "iv": B64.encode(iv)}).to_string()
    }

    #[test]
    fn official_answer_requires_one_identified_full_system_package() {
        let selected = selected();
        let ota = selected.oplus.as_ref().unwrap().ota_version.clone();
        let mut value = json!({"otaVersion":ota, "versionName":selected.version, "components":[{"componentName":"my_manifest", "componentVersion":format!("{ota}.97.49bba3bb"), "componentPackets":{"manualUrl":"https://component-ota-cn.allawntech.com/downloadCheck?test=1", "size":"8286646646", "md5":selected.md5}}]});
        let key = [5; 32];
        let fresh = official_answer(&sealed(&value, &key), &key).unwrap();
        check_refresh(&selected, &fresh).unwrap();
        let component = value["components"][0].clone();
        value["components"].as_array_mut().unwrap().push(component);
        assert!(official_answer(&sealed(&value, &key), &key).is_err());
        value["components"].as_array_mut().unwrap().pop();
        value["components"][0]["componentVersion"] = json!(format!("{ota}0.97.49bba3bb"));
        assert!(official_answer(&sealed(&value, &key), &key).is_err());
        value["components"][0]["componentVersion"] = json!(ota);
        value["components"][0]["componentName"] = json!("Modem");
        assert!(official_answer(&sealed(&value, &key), &key).is_err());
        assert!(official_answer(&sealed(&value, &key), &[9; 32]).is_err());
    }

    #[test]
    fn an_expired_gate_queries_the_preceding_ota_and_resolves_only_the_pinned_target() {
        let selected = selected();
        let source = selected.oplus.as_ref().unwrap();
        let mut resolved = Vec::new();
        let mut resolve = |url: &str| {
            resolved.push(url.to_string());
            if url == source.source_url {
                bail!("expired gate")
            }
            Ok("https://gauss-compota-c-cn.allawnfs.com/fresh.zip?Expires=9999999999".into())
        };
        let mut queried = Vec::new();
        let mut query = |model: &str, previous: &str| {
            queried.push((model.to_string(), previous.to_string()));
            Ok(Official {
                ota_version: source.ota_version.clone(),
                version: selected.version.clone(),
                md5: selected.md5.clone(),
                length: selected.length.unwrap(),
                source_url: "fresh-gate".into(),
            })
        };
        let urls = locate_with(&selected, &mut resolve, &mut query).unwrap();
        assert_eq!(urls.len(), 1);
        assert_eq!(queried, [("PJE110".into(), "PJE110_11.F.32_1002_202607172126".into())]);
        assert_eq!(resolved, [source.source_url.clone(), "fresh-gate".into()]);

        let mut resolve = |_: &str| Err(anyhow::anyhow!("expired gate"));
        let mut changed = |_: &str, _: &str| {
            Ok(Official {
                ota_version: "PJE110_11.F.99_9999_202611100000".into(),
                version: "another release".into(),
                md5: selected.md5.clone(),
                length: selected.length.unwrap(),
                source_url: "must-not-resolve".into(),
            })
        };
        assert!(locate_with(&selected, &mut resolve, &mut changed).unwrap_err().is::<TargetChanged>());
    }
}
