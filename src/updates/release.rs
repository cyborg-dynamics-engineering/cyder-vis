// Adapted from JacaPlan's public updater, copyright (c) 2026 Ryan Marple.
// See ATTRIBUTION.md for licence details.
//! Public releases only. Never follow a URL from release notes or metadata.
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    StatusCode, Url,
    blocking::{Client, Response},
    header::{ACCEPT, LOCATION},
    redirect::Policy,
};
use semver::Version;
use serde::Deserialize;
use std::{io::Read, time::Duration};

const MAX_METADATA: u64 = 4 * 1024 * 1024;
const MAX_PACKAGE: u64 = 512 * 1024 * 1024;

pub(super) const REPOSITORY: &str = "cyborg-dynamics-engineering/cyder-vis";

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize, Clone, Debug)]
pub(super) struct Asset {
    pub name: String,
    pub id: u64,
    pub size: u64,
    state: String,
}

#[derive(Clone, Debug)]
pub(super) struct Package {
    pub binary: Asset,
    pub signature: Asset,
}

#[derive(Debug)]
pub(super) struct Release {
    pub version: Version,
    pub newer: bool,
    pub notes: String,
    pub page: String,
    pub package: Option<Package>,
}

pub(super) fn filename(version: &Version) -> String {
    use std::env::consts::{ARCH, EXE_SUFFIX, OS};
    format!("cydervis-{version}-{OS}-{ARCH}{EXE_SUFFIX}")
}

fn parse(input: impl Read, current: &Version) -> Result<Option<Release>> {
    let mut bytes = Vec::new();
    input.take(MAX_METADATA + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_METADATA,
        "Release details were too large."
    );
    let latest: Latest =
        serde_json::from_slice(&bytes).context("Invalid GitHub release details.")?;
    if latest.draft || latest.prerelease {
        return Ok(None);
    }
    let tag = latest.tag_name.as_str();
    ensure!(tag.len() <= 64, "Invalid release tag.");
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .context("The latest release does not have a valid version.")?;
    if !version.pre.is_empty() || version.cmp_precedence(current).is_lt() {
        return Ok(None);
    }
    let newer = version.cmp_precedence(current).is_gt();
    let name = filename(&version);
    let unique = |name: &str| {
        let mut matches = latest.assets.iter().filter(|asset| asset.name == name);
        let asset = matches.next()?;
        (matches.next().is_none() && asset.state == "uploaded" && asset.id != 0)
            .then_some(asset.clone())
    };
    let package = unique(&name)
        .zip(unique(&format!("{name}.sig")))
        .filter(|(file, sig)| {
            newer && (1..=MAX_PACKAGE).contains(&file.size) && sig.size == 64 && file.id != sig.id
        })
        .map(|(binary, signature)| Package { binary, signature });
    Ok(Some(Release {
        version,
        newer,
        notes: latest
            .body
            .unwrap_or_default()
            .chars()
            .take(32_768)
            .collect(),
        page: format!("https://github.com/{REPOSITORY}/releases/tag/{tag}"),
        package,
    }))
}

fn client() -> Result<Client> {
    Client::builder()
        .user_agent("CyderVis-Updater")
        .https_only(true)
        .connect_timeout(Duration::from_secs(6))
        .redirect(Policy::none())
        .build()
        .context("Could not start the update client.")
}

fn response(result: reqwest::Result<Response>) -> Result<Response> {
    // reqwest's error may include a signed asset URL. Keep it out of the UI and logs.
    let response = result.map_err(|_| {
        anyhow::anyhow!("Could not reach GitHub. Check your connection and try again.")
    })?;
    match response.status() {
        StatusCode::OK | StatusCode::FOUND | StatusCode::NOT_FOUND => Ok(response),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            bail!("GitHub declined the request or reached its rate limit. Try again later.")
        }
        code => bail!("GitHub returned {code}. Try again later."),
    }
}

fn request(client: &Client, path: &str, accept: &str, timeout: Duration) -> Result<Response> {
    let request = client
        .get(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases/{path}"
        ))
        .header(ACCEPT, accept)
        .timeout(timeout);
    response(request.send())
}

pub(super) fn check() -> Result<Option<Release>> {
    let response = request(
        &client()?,
        "latest",
        "application/vnd.github+json",
        Duration::from_secs(15),
    )?;
    // GitHub returns 404 before the first stable release is published.
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    ensure!(
        response.status().is_success(),
        "Unexpected redirect while checking for updates."
    );
    parse(response, &Version::parse(env!("CARGO_PKG_VERSION"))?)
}

fn trusted_redirect(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some(
                "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
}

pub(super) fn download(asset: &Asset) -> Result<Response> {
    let client = client()?;
    let timeout = Duration::from_secs(300);
    let mut data = request(
        &client,
        &format!("assets/{}", asset.id),
        "application/octet-stream",
        timeout,
    )?;
    if data.status() == StatusCode::FOUND {
        let url = data
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| Url::parse(v).ok())
            .filter(trusted_redirect)
            .context("GitHub returned an unexpected download location.")?;
        // Only the validated asset host may receive the redirected request.
        data = response(client.get(url).timeout(timeout).send())?;
    }
    ensure!(
        data.status() != StatusCode::NOT_FOUND,
        "This download is no longer available. Check for updates again."
    );
    ensure!(
        data.status() == StatusCode::OK && data.content_length().is_none_or(|v| v == asset.size),
        "Unexpected update download response."
    );
    Ok(data)
}

#[cfg(test)]
pub(super) fn example() -> Release {
    let version = Version::new(1, 10, 0);
    let name = filename(&version);
    let json = serde_json::json!({
        "tag_name": "v1.10.0", "draft":false, "prerelease":false,
        "body":"Updated CAN tools", "assets":[
            {"id":5,"state":"uploaded","name":name,"size":8},
            {"id":6,"state":"uploaded","name":format!("{name}.sig"),"size":64}
        ]
    });
    parse(json.to_string().as_bytes(), &Version::new(1, 9, 0))
        .unwrap()
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_only_newer_stable_versions_and_exact_platform_assets() {
        let release = example();
        assert_eq!(release.version, Version::new(1, 10, 0));
        let package = release.package.unwrap();
        assert_eq!(package.binary.id, 5);
        #[cfg(all(windows, target_arch = "x86_64"))]
        assert_eq!(package.binary.name, "cydervis-1.10.0-windows-x86_64.exe");
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        assert_eq!(package.binary.name, "cydervis-1.10.0-linux-x86_64");
        assert_eq!(
            package.signature.name,
            format!("{}.sig", package.binary.name)
        );
        let current = Version::new(1, 9, 0);
        let info = |tag: &str, draft: bool, prerelease: bool| {
            let body = json!({
                "tag_name":tag,"draft":draft,"prerelease":prerelease,
                "html_url":"https://example.org/","assets":[
                    {"name":"cydervis-2.0.0-unknown","state":"uploaded","id":1,"size":12}
                ]
            });
            parse(body.to_string().as_bytes(), &current)
        };
        for tag in ["v1.8.5", "v2.0.0-rc.1"] {
            assert!(info(tag, false, false).unwrap().is_none());
        }
        for tag in ["v1.9.0", "1.9.0+other"] {
            let current = info(tag, false, false).unwrap().unwrap();
            assert!(!current.newer && current.package.is_none());
        }
        assert!(info("2.0.0", true, false).unwrap().is_none());
        assert!(info("2.0.0", false, true).unwrap().is_none());
        assert!(info("v2.0.0/../../x", false, false).is_err());
        let release = info("2.0.0", false, false).unwrap().unwrap();
        assert!(release.package.is_none());
        assert_eq!(
            release.page,
            "https://github.com/cyborg-dynamics-engineering/cyder-vis/releases/tag/2.0.0"
        );
    }

    #[test]
    fn incomplete_duplicate_or_overlarge_assets_cannot_be_installed() {
        let name = filename(&Version::new(2, 0, 0));
        let binary = json!({"name": name, "id":1, "size":8, "state":"uploaded"});
        let signature =
            json!({"name": format!("{name}.sig"), "id":2, "size":64, "state":"uploaded"});
        let mut too_large = binary.clone();
        too_large["size"] = json!(MAX_PACKAGE + 1);
        let mut incomplete = binary.clone();
        incomplete["state"] = json!("starter");
        let mut bad_signature = signature.clone();
        bad_signature["size"] = json!(63);
        let mut reused_id = signature.clone();
        reused_id["id"] = binary["id"].clone();
        for assets in [
            json!([binary]),
            json!([binary, signature, signature]),
            json!([binary, bad_signature]),
            json!([binary, reused_id]),
            json!([signature, binary, binary]),
            json!([signature, too_large]),
            json!([signature, incomplete]),
        ] {
            let source =
                json!({"tag_name":"v2.0.0","draft":false,"prerelease":false,"assets":assets});
            let release = parse(source.to_string().as_bytes(), &Version::new(1, 0, 0))
                .unwrap()
                .unwrap();
            assert!(release.package.is_none());
        }
        assert!(parse(std::io::repeat(0), &Version::new(1, 0, 0)).is_err());
    }

    #[test]
    fn downloads_only_follow_github_asset_redirects() {
        for link in [
            "https://github.com/asset",
            "http://release-assets.githubusercontent.com/file",
            "https://objects.githubusercontent.com.evil.test/",
            "https://user@objects.githubusercontent.com/file",
            "https://release-assets.githubusercontent.com:8443/file",
        ] {
            assert!(!trusted_redirect(&Url::parse(link).unwrap()));
        }
        assert!(trusted_redirect(
            &Url::parse("https://release-assets.githubusercontent.com/file?sig=example").unwrap()
        ));
    }
}
