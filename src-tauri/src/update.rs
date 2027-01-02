//! Is there a newer AmpLens? Asks GitHub for the latest release and compares its tag with this
//! build's version. With betas on, pre-releases count too. Nothing is downloaded or installed:
//! the window offers a link to the release page.

use serde::Serialize;
use std::cmp::Ordering;
use std::time::Duration;

const API: &str = "https://api.github.com/repos/Shayshez/AmpLens/releases";

#[derive(Serialize, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub newer: bool,
    pub beta: bool,
}

/// "v0.3.10-beta.2" as ([0, 3, 10], ["beta", "2"]). No suffix = a full release.
fn parse(v: &str) -> (Vec<u64>, Vec<String>) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split('+').next().unwrap_or("");
    let (base, pre) = match v.split_once('-') {
        Some((b, p)) => (b, p.split('.').map(|s| s.to_string()).collect()),
        None => (v, Vec::new()),
    };
    let mut nums: Vec<u64> = base.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    nums.resize(nums.len().max(3), 0);
    (nums, pre)
}

/// Orders versions like semver: 0.3.2-beta.3 < 0.3.2 < 0.3.3-beta.1 < 0.3.3.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (mut an, ap) = parse(a);
    let (mut bn, bp) = parse(b);
    let n = an.len().max(bn.len());
    an.resize(n, 0);
    bn.resize(n, 0);
    an.cmp(&bn).then_with(|| match (ap.is_empty(), bp.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (x, y) in ap.iter().zip(bp.iter()) {
                let o = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(i), Ok(j)) => i.cmp(&j),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    _ => x.cmp(y),
                };
                if o != Ordering::Equal {
                    return o;
                }
            }
            ap.len().cmp(&bp.len())
        }
    })
}

/// True when `latest` is a higher version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    !latest.trim().is_empty() && compare(latest, current) == Ordering::Greater
}

fn get(url: &str, current: &str) -> Result<serde_json::Value, String> {
    let resp = ureq::get(url)
        .set("User-Agent", &format!("AmpLens/{current}"))
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "No release found.".to_string(),
            ureq::Error::Status(code, _) => format!("GitHub answered {code}."),
            _ => "Couldn't reach GitHub. Check the internet connection.".to_string(),
        })?;
    let body = resp.into_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

/// The newest release: the latest full release, or with `betas` the highest version among
/// the recent releases, pre-releases included.
pub fn check(current: &str, betas: bool) -> Result<Update, String> {
    let release = if betas {
        let list = get(&format!("{API}?per_page=20"), current)?;
        list.as_array()
            .into_iter()
            .flatten()
            .filter(|r| !r["draft"].as_bool().unwrap_or(false) && r["tag_name"].as_str().is_some())
            .max_by(|a, b| compare(a["tag_name"].as_str().unwrap_or(""), b["tag_name"].as_str().unwrap_or("")))
            .cloned()
            .ok_or("No release found.")?
    } else {
        get(&format!("{API}/latest"), current)?
    };
    let tag = release["tag_name"].as_str().unwrap_or("").to_string();
    if tag.is_empty() {
        return Err("GitHub's answer had no version.".into());
    }
    let url = release["html_url"].as_str().filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or("https://github.com/Shayshez/AmpLens/releases").to_string();
    Ok(Update {
        newer: is_newer(&tag, current),
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        url,
        beta: release["prerelease"].as_bool().unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.3.3", "0.3.2"));
        assert!(is_newer("v0.4.0", "0.3.9"));
        assert!(is_newer("v0.3.10", "0.3.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.3.2", "0.3.2"));
        assert!(!is_newer("v0.3.1", "0.3.2"));
        assert!(!is_newer("", "0.3.2"));
        // Betas: a beta of the next version is newer, a beta of this one isn't.
        assert!(is_newer("v0.3.3-beta.1", "0.3.2"));
        assert!(!is_newer("v0.3.2-beta.3", "0.3.2"));
        assert!(is_newer("v0.3.3", "0.3.3-beta.2"));
        assert!(is_newer("v0.3.3-beta.10", "0.3.3-beta.9"));
        assert!(!is_newer("v0.3.3-beta.2", "0.3.3-beta.2"));
    }
}
