//! Skyward's own releases on GitHub: which is the newest, and the zip in
//! it for one phone, as the release workflow names each phone's.

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

/// Where GitHub answers which release of Skyward is the newest: this
/// repository's own, whose releases carry the image for the Ace 3. Its
/// API lets an unauthenticated address ask only so often an hour, so
/// [`ask`] falls back to the site's own pages when it is turned down.
pub const LATEST: &str = "https://api.github.com/repos/caiwx86/skyward-astonc/releases/latest";

/// The version of GitHub's API the answer is read as.
const API_VERSION: &str = "2022-11-28";

/// GitHub's own site: asking for the newest release sends a browser to
/// the tag's page, and the release's own `SHA256SUMS` names its zips and
/// their digests. None of this spends the API's hourly allowance.
pub const LATEST_PAGE: &str = "https://github.com/caiwx86/skyward-astonc/releases/latest";
const DOWNLOADS: &str = "https://github.com/caiwx86/skyward-astonc/releases/download";
const SUMS: &str = "SHA256SUMS";

/// The two addresses the fallback needs, kept together so a test can
/// point them at a server of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pages<'a> {
    latest: &'a str,
    downloads: &'a str,
}

const PAGES: Pages<'static> = Pages { latest: LATEST_PAGE, downloads: DOWNLOADS };

/// The newest release, as the build of Skyward that asked sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newest {
    /// Its version, such as 0.1.4.
    pub version: String,
    /// It is newer than the build that asked.
    pub newer: bool,
    /// Its zip for the phone; none when it has none.
    pub build: Option<Build>,
}

/// A phone's zip in a release, which holds Skyward's image for the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    /// The zip's own name, such as
    /// skyward-v0.1.4-ishtar-OS3.0.308.0.WMACNXM.zip.
    pub name: String,
    /// Where GitHub's API hands it out, which [`locate`] asks for where the
    /// file itself is.
    pub url: String,
    /// The release's own link to it on github.com.
    pub link: String,
    pub size: u64,
    /// Its SHA-256 as GitHub gives it, in hex.
    pub sha256: String,
}

impl Build {
    /// Where to download the zip from, in the order to try: the file's own
    /// short-lived address, where GitHub's API gave one, then the release's
    /// link on github.com, which some networks do not reach.
    pub fn sources(&self, located: Option<String>) -> Vec<String> {
        located.into_iter().chain([self.link.clone()]).collect()
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    url: String,
    name: String,
    size: u64,
    /// The digest GitHub took of the file as it was uploaded, such as
    /// `sha256:` and the SHA-256 in hex.
    digest: Option<String>,
    browser_download_url: String,
}

/// Why GitHub turned a question down, as it says.
#[derive(Deserialize)]
struct Message {
    message: String,
}

/// The newest release that `answer`, GitHub's answer at [`LATEST`], tells
/// of, and its zip for the phone `codename` names, as the build of version
/// `running` sees it.
pub fn newest(answer: &str, codename: &str, running: &str) -> Result<Newest> {
    let release: Release = serde_json::from_str(answer).context("read GitHub's answer")?;
    let tag = release.tag_name;
    let version = tag.strip_prefix('v').with_context(|| format!("the newest release is tagged {tag}, which is not v and a version"))?;
    let newest = semver::Version::parse(version).with_context(|| format!("the newest release is tagged {tag}"))?;
    let this = semver::Version::parse(running).with_context(|| format!("this build's version is {running}"))?;
    // Each zip is named skyward-, the tag, the phone's codename, and the
    // stock build the image is made on.
    let start = format!("skyward-{tag}-{codename}-");
    let build = match release.assets.into_iter().find(|a| a.name.starts_with(&start) && a.name.ends_with(".zip")) {
        None => None,
        Some(a) => {
            let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).with_context(|| format!("GitHub gives no SHA-256 of {}", a.name))?;
            ensure!(sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()), "GitHub gives {} the SHA-256 {sha256}", a.name);
            Some(Build { sha256: sha256.to_lowercase(), name: a.name, url: a.url, link: a.browser_download_url, size: a.size })
        }
    };
    Ok(Newest { version: version.to_string(), newer: newest > this, build })
}

/// Ask GitHub for Skyward's newest release, and its zip for the phone
/// `codename` names, as the build of version `running`. The API answers
/// with everything about the release, but an unauthenticated address may
/// ask it only sixty times an hour, shared with everyone else behind the
/// same address; where it is turned down, the site's own pages answer
/// without any such allowance.
pub fn ask(agent: &ureq::Agent, codename: &str, running: &str) -> Result<Newest> {
    ask_at(agent, codename, running, LATEST, &PAGES)
}

fn ask_at(agent: &ureq::Agent, codename: &str, running: &str, api: &str, pages: &Pages) -> Result<Newest> {
    match ask_api(agent, codename, running, api) {
        Ok(newest) => Ok(newest),
        Err(api) => without_api(agent, codename, running, pages)
            .with_context(|| format!("{api:#}; GitHub's own pages did not answer either")),
    }
}

fn ask_api(agent: &ureq::Agent, codename: &str, running: &str, url: &str) -> Result<Newest> {
    let mut response = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", API_VERSION)
        .header("User-Agent", format!("Skyward/{running}"))
        .call()
        .with_context(|| format!("ask {url}"))?;
    let status = response.status();
    let body = response.body_mut().read_to_string().with_context(|| format!("read the answer of {url}"))?;
    if !status.is_success() {
        bail!(refusal(status, &body));
    }
    newest(&body, codename, running)
}

/// The tag GitHub's own site sends a browser asking for the newest
/// release to. No API is asked, so no hourly allowance is spent.
fn latest_tag(agent: &ureq::Agent, url: &str) -> Result<String> {
    let response = agent
        .get(url)
        .header("User-Agent", "Skyward")
        .config()
        .max_redirects(0)
        .build()
        .call()
        .with_context(|| format!("ask {url}"))?;
    let status = response.status();
    ensure!(status.is_redirection(), "GitHub's own site answered {status} where it sends a browser to the newest release");
    let location = response
        .headers()
        .get(ureq::http::header::LOCATION)
        .with_context(|| format!("GitHub answered {status} and names no release"))?
        .to_str()
        .context("GitHub names a release that is not text")?;
    let tag = location
        .rsplit_once("/releases/tag/")
        .map(|(_, tag)| tag.trim_end_matches('/'))
        .with_context(|| format!("GitHub sends a browser to {location}, not to a release's tag"))?;
    ensure!(
        !tag.is_empty() && tag.starts_with('v') && !tag.contains(['/', '?', '#']),
        "GitHub sends a browser to {location}, which is not a release's tag"
    );
    Ok(tag.to_string())
}

/// The zip for `codename` and its SHA-256, as the release's own
/// `SHA256SUMS` gives them. The workflow uploads it next to every zip.
fn sums(agent: &ureq::Agent, pages: &Pages, tag: &str, codename: &str) -> Result<Option<(String, String)>> {
    let url = format!("{}/{tag}/{SUMS}", pages.downloads);
    let mut response = agent.get(&url).header("User-Agent", "Skyward").call().with_context(|| format!("ask {url}"))?;
    let status = response.status();
    let body = response.body_mut().read_to_string().with_context(|| format!("read the answer of {url}"))?;
    ensure!(status.is_success(), "{}", refusal(status, &body));
    let start = format!("skyward-{tag}-{codename}-");
    for line in body.lines() {
        let mut parts = line.split_whitespace();
        let (Some(sum), Some(name)) = (parts.next(), parts.next()) else { continue };
        if name.starts_with(&start) && name.ends_with(".zip") && !name.contains('/') && sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(Some((name.to_string(), sum.to_lowercase())));
        }
    }
    Ok(None)
}

/// How many bytes the zip is, as GitHub's own site says on a HEAD; the
/// page only shows a rounded size, so this is asked of the file itself.
fn length_of(agent: &ureq::Agent, url: &str) -> Option<u64> {
    let response = agent.head(url).call().ok()?;
    crate::download::content_length(response.headers())
}

/// The newest release as the site's own pages tell of it: the tag, then
/// the zip and its digest from `SHA256SUMS`. There is no API asset
/// address to [`locate`], so the release's own link is used to download.
fn without_api(agent: &ureq::Agent, codename: &str, running: &str, pages: &Pages) -> Result<Newest> {
    let tag = latest_tag(agent, pages.latest)?;
    let version = tag.strip_prefix('v').with_context(|| format!("the newest release is tagged {tag}, which is not v and a version"))?;
    let newest = semver::Version::parse(version).with_context(|| format!("the newest release is tagged {tag}"))?;
    let this = semver::Version::parse(running).with_context(|| format!("this build's version is {running}"))?;
    let build = match sums(agent, pages, &tag, codename)? {
        None => None,
        Some((name, sha256)) => {
            let link = format!("{}/{tag}/{name}", pages.downloads);
            Some(Build { url: String::new(), name, size: length_of(agent, &link).unwrap_or(0), link, sha256 })
        }
    };
    Ok(Newest { version: version.to_string(), newer: newest > this, build })
}

/// Where the file a build's `url` hands out is now, as GitHub's API sends
/// the build of version `running` that asks for it on: a short-lived
/// address of the file itself, away from github.com.
pub fn locate(agent: &ureq::Agent, url: &str, running: &str) -> Result<String> {
    let mut response = agent
        .get(url)
        .header("Accept", "application/octet-stream")
        .header("X-GitHub-Api-Version", API_VERSION)
        .header("User-Agent", format!("Skyward/{running}"))
        .config()
        .max_redirects(0)
        .build()
        .call()
        .with_context(|| format!("ask {url}"))?;
    let status = response.status();
    if status.is_redirection() {
        let location = response.headers().get(ureq::http::header::LOCATION).with_context(|| format!("GitHub answered {status}, and names no address"))?;
        return Ok(location.to_str().context("GitHub names an address that is not text")?.to_string());
    }
    ensure!(!status.is_success(), "GitHub sends the file itself in its answer, at no address of its own");
    let body = response.body_mut().read_to_string().with_context(|| format!("read the answer of {url}"))?;
    bail!(refusal(status, &body))
}

/// Why GitHub turned a question down, as it says, as when too many questions
/// came from the address that asked.
fn refusal(status: ureq::http::StatusCode, body: &str) -> String {
    match serde_json::from_str::<Message>(body) {
        Ok(m) => format!("GitHub answered {status}: {}", m.message),
        Err(_) => format!("GitHub answered {status}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What GitHub answered of the newest release on 2026-11-07, with the
    /// parts that do not matter here left out.
    const ANSWERED_013: &str = r#"{"url":"https://api.github.com/repos/kirklin/skyward/releases/437365758","tag_name":"v0.1.3","name":"v0.1.3","draft":false,"prerelease":false,"assets":[{"url":"https://api.github.com/repos/kirklin/skyward/releases/assets/719751468","id":719751468,"name":"SHA256SUMS","label":"","content_type":"application/octet-stream","state":"uploaded","size":2337,"digest":"sha256:052f9ca757baeb2eac78c8e546bcc54178f6bb9bf9e5bde53fa81b3f48448957","browser_download_url":"https://github.com/kirklin/skyward/releases/download/v0.1.3/SHA256SUMS"},{"url":"https://api.github.com/repos/kirklin/skyward/releases/assets/719751598","id":719751598,"name":"skyward-v0.1.3-ishtar-OS3.0.308.0.WMACNXM.zip","label":"Xiaomi 13 Ultra (ishtar)","content_type":"application/zip","state":"uploaded","size":42739608,"digest":"sha256:62b66f7d13a0eb6c9af3359b5ec6f9c223fd9a86b1f8abab3e9d2646cb2ce534","browser_download_url":"https://github.com/kirklin/skyward/releases/download/v0.1.3/skyward-v0.1.3-ishtar-OS3.0.308.0.WMACNXM.zip"},{"url":"https://api.github.com/repos/kirklin/skyward/releases/assets/719751747","id":719751747,"name":"skyward-v0.1.3-nezha-OS4.0.4.0.XPACNXM.zip","label":"Xiaomi 17 Ultra (nezha)","content_type":"application/zip","state":"uploaded","size":43145196,"digest":"sha256:9f6165079529418d8f6635beddfdd9abf9a70c89d69eb467a9922b0db69bfaf1","browser_download_url":"https://github.com/kirklin/skyward/releases/download/v0.1.3/skyward-v0.1.3-nezha-OS4.0.4.0.XPACNXM.zip"}]}"#;

    #[test]
    fn the_newest_release_gives_the_zip_for_the_phone() {
        let n = newest(ANSWERED_013, "ishtar", "0.1.2").unwrap();
        assert_eq!(n.version, "0.1.3");
        assert!(n.newer);
        assert_eq!(
            n.build,
            Some(Build {
                name: "skyward-v0.1.3-ishtar-OS3.0.308.0.WMACNXM.zip".into(),
                url: "https://api.github.com/repos/kirklin/skyward/releases/assets/719751598".into(),
                link: "https://github.com/kirklin/skyward/releases/download/v0.1.3/skyward-v0.1.3-ishtar-OS3.0.308.0.WMACNXM.zip".into(),
                size: 42739608,
                sha256: "62b66f7d13a0eb6c9af3359b5ec6f9c223fd9a86b1f8abab3e9d2646cb2ce534".into(),
            })
        );
        assert_eq!(newest(ANSWERED_013, "nezha", "0.1.2").unwrap().build.unwrap().size, 43145196);
    }

    #[test]
    fn a_zip_is_downloaded_from_where_github_sends_it_then_from_its_link() {
        let build = newest(ANSWERED_013, "ishtar", "0.1.2").unwrap().build.unwrap();
        let link = "https://github.com/kirklin/skyward/releases/download/v0.1.3/skyward-v0.1.3-ishtar-OS3.0.308.0.WMACNXM.zip";
        assert_eq!(build.sources(Some("https://release-assets.githubusercontent.com/a?sig=1".into())), ["https://release-assets.githubusercontent.com/a?sig=1", link]);
        assert_eq!(build.sources(None), [link], "where GitHub's API gave no address");
    }

    /// A server that answers the API, the "latest" page, the release's
    /// SHA256SUMS and a HEAD of its zip, in whatever order they come.
    fn site(api: &str, redirect: &str, sums: &str, size: u64) -> (String, Pages<'static>, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let latest = format!("HTTP/1.1 302 Found\r\nLocation: {base}{redirect}\r\nContent-Length: 0\r\n\r\n");
        let api = format!("HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{api}", api.len());
        let sums = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{sums}", sums.len());
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n");
        let pages = Pages {
            latest: Box::leak(format!("{base}/latest").into_boxed_str()),
            downloads: Box::leak(format!("{base}/download").into_boxed_str()),
        };
        let held = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for _ in 0..4 {
                let (mut s, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut chunk = [0u8; 512];
                while !request.ends_with(b"\r\n\r\n") {
                    let n = s.read(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                }
                let text = String::from_utf8_lossy(&request);
                let first = text.lines().next().unwrap_or_default().to_string();
                seen.push(first.clone());
                let answer = if first.starts_with("HEAD ") {
                    &head
                } else if first.contains("/latest") {
                    &latest
                } else if first.contains("SHA256SUMS") {
                    &sums
                } else {
                    &api
                };
                s.write_all(answer.as_bytes()).unwrap();
            }
            seen
        });
        (format!("{base}/api"), pages, held)
    }

    const TAG: &str = "v0.6.1";
    const ZIP: &str = "skyward-v0.6.1-astonc-PJE110_17.0.1.200_CN01.zip";
    const SUM: &str = "fce037fa5c3e2e07552880dc2fe941bb368a24b028c4196f094b063b88581626";

    #[test]
    fn the_site_s_own_pages_answer_when_the_api_is_rate_limited() {
        let agent = crate::http::agent(Default::default());
        let limited = r#"{"message":"API rate limit exceeded for 66.90.99.214"}"#;
        let (api, pages, held) = site(limited, "/releases/tag/v0.6.1", &format!("{SUM}  {ZIP}\n"), 83_611_543);
        let got = ask_at(&agent, "astonc", "0.6.0", &api, &pages).unwrap();
        assert_eq!(got.version, "0.6.1");
        assert!(got.newer);
        assert_eq!(
            got.build,
            Some(Build {
                name: ZIP.into(),
                url: String::new(),
                link: format!("{}/{TAG}/{ZIP}", pages.downloads),
                size: 83_611_543,
                sha256: SUM.into(),
            })
        );
        let seen = held.join().unwrap();
        assert_eq!(seen.len(), 4, "API, latest page, SHA256SUMS and a HEAD: {seen:?}");
        assert!(seen[1].contains("/latest"), "{seen:?}");
        assert!(seen[2].contains("SHA256SUMS"), "{seen:?}");
        assert!(seen[3].starts_with("HEAD "), "{seen:?}");
        assert_eq!(got.build.unwrap().sources(None).len(), 1, "no API address to locate");
    }

    #[test]
    fn a_release_with_no_zip_for_this_phone_is_still_answered() {
        let agent = crate::http::agent(Default::default());
        let (_api, pages, held) = site("{}", "/releases/tag/v0.6.1", &format!("{SUM}  skyward-v0.6.1-nezha-X.zip\n"), 1);
        let got = without_api(&agent, "astonc", "0.6.0", &pages).unwrap();
        assert_eq!(got.version, "0.6.1");
        assert_eq!(got.build, None, "another phone's zip is not this phone's");
        drop(held);
    }

    #[test]
    fn a_redirect_that_is_not_a_release_tag_is_refused() {
        let agent = crate::http::agent(Default::default());
        let (url, held) = server("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".into());
        assert!(latest_tag(&agent, &url).unwrap_err().to_string().contains("answered 200"), "no redirection");
        let (url, _) = server("HTTP/1.1 302 Found\r\nLocation: https://github.com/caiwx86/skyward-astonc\r\nContent-Length: 0\r\n\r\n".into());
        assert!(latest_tag(&agent, &url).unwrap_err().to_string().contains("not to a release's tag"));
        drop(held);
    }

    #[test]
    fn a_sum_that_is_not_a_digest_or_a_name_with_a_path_is_not_trusted() {
        let agent = crate::http::agent(Default::default());
        let bad = format!("not-a-sum  {ZIP}\n{SUM}  ../{ZIP}\n{SUM}  skyward-v0.6.1-astonc.zip\n");
        let (_api, pages, held) = site("{}", "/releases/tag/v0.6.1", &bad, 1);
        assert_eq!(without_api(&agent, "astonc", "0.6.0", &pages).unwrap().build, None);
        drop(held);
    }

    #[test]
    fn a_limited_api_still_gets_the_tag_when_the_release_has_no_zip() {
        let agent = crate::http::agent(Default::default());
        let (api, pages, held) = site(r#"{"message":"API rate limit exceeded"}"#, "/releases/tag/v0.6.1", "", 1);
        let got = ask_at(&agent, "astonc", "0.6.0", &api, &pages).unwrap();
        assert_eq!(got.version, "0.6.1");
        assert!(got.build.is_none());
        drop(held);
    }

    /// A server on this computer that answers one request with `answer`,
    /// and gives the request it had.
    fn server(answer: String) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/repos/kirklin/skyward/releases/assets/719751598", listener.local_addr().unwrap());
        let held = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 512];
            while !request.ends_with(b"\r\n\r\n") {
                let n = s.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..n]);
            }
            s.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(request).unwrap()
        });
        (url, held)
    }

    #[test]
    fn github_s_api_sends_a_zip_on_to_where_the_file_is() {
        let agent = crate::http::agent(Default::default());
        let sent_on = "HTTP/1.1 302 Found\r\nLocation: https://release-assets.githubusercontent.com/a?sig=1\r\nContent-Length: 0\r\n\r\n";
        let (url, held) = server(sent_on.into());
        assert_eq!(locate(&agent, &url, "0.1.2").unwrap(), "https://release-assets.githubusercontent.com/a?sig=1", "the address, not followed");
        let request = held.join().unwrap().to_lowercase();
        assert!(request.contains("accept: application/octet-stream\r\n"), "asked for the file itself: {request}");
        assert!(request.contains("user-agent: skyward/0.1.2\r\n"), "{request}");
        let why = r#"{"message":"API rate limit exceeded for 203.0.113.7"}"#;
        let (url, _) = server(format!("HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{why}", why.len()));
        assert_eq!(locate(&agent, &url, "0.1.2").unwrap_err().to_string(), "GitHub answered 403 Forbidden: API rate limit exceeded for 203.0.113.7");
        let (url, _) = server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nPK".into());
        assert!(locate(&agent, &url, "0.1.2").is_err(), "the file itself, with no address to download it from again");
    }

    #[test]
    fn a_release_is_newer_only_than_an_older_build() {
        assert!(!newest(ANSWERED_013, "ishtar", "0.1.3").unwrap().newer, "the same version");
        assert!(!newest(ANSWERED_013, "ishtar", "0.2.0").unwrap().newer, "a build ahead of every release");
        assert!(newest(ANSWERED_013, "ishtar", "0.1.3-rc.1").unwrap().newer, "a build before the release it led to");
        assert!(newest(ANSWERED_013, "ishtar", "0.1").is_err(), "a version this build cannot have");
    }

    #[test]
    fn a_phone_is_found_by_its_whole_codename() {
        assert_eq!(newest(ANSWERED_013, "fuxi", "0.1.2").unwrap().build, None, "a phone the release has no zip for");
        assert_eq!(newest(ANSWERED_013, "ish", "0.1.2").unwrap().build, None, "the start of another phone's codename");
        assert_eq!(newest(ANSWERED_013, "SHA256SUMS", "0.1.2").unwrap().build, None);
    }

    #[test]
    fn a_zip_needs_its_sha256_and_a_release_its_version() {
        let unsummed = ANSWERED_013.replace("\"digest\":\"sha256:62b66f7d13a0eb6c9af3359b5ec6f9c223fd9a86b1f8abab3e9d2646cb2ce534\"", "\"digest\":null");
        let e = newest(&unsummed, "ishtar", "0.1.2").unwrap_err();
        assert_eq!(e.to_string(), "GitHub gives no SHA-256 of skyward-v0.1.3-ishtar-OS3.0.308.0.WMACNXM.zip");
        assert!(newest(&unsummed, "nezha", "0.1.2").is_ok(), "another phone's zip has its own");
        let untagged = ANSWERED_013.replace("\"tag_name\":\"v0.1.3\"", "\"tag_name\":\"nightly\"");
        assert!(newest(&untagged, "ishtar", "0.1.2").is_err());
        assert!(newest("{}", "ishtar", "0.1.2").is_err());
    }
}
