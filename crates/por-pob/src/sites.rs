use std::sync::OnceLock;

use regex::Regex;

use crate::PobError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildSite {
    PobBin,
    Maxroll,
    PoeNinja,
    Poe2Db,
    Pastebin,
    PastebinProxy,
    Rentry,
}

impl BuildSite {
    pub fn label(self) -> &'static str {
        match self {
            BuildSite::PobBin => "pobb.in",
            BuildSite::Maxroll => "Maxroll",
            BuildSite::PoeNinja => "poe.ninja",
            BuildSite::Poe2Db => "poe2db.tw",
            BuildSite::Pastebin => "Pastebin",
            BuildSite::PastebinProxy => "PastebinP",
            BuildSite::Rentry => "Rentry",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildLink {
    pub site: BuildSite,
    pub original_url: String,
    pub download_url: String,
}

fn link_patterns() -> &'static [(BuildSite, Regex, &'static str)] {
    static PATTERNS: OnceLock<Vec<(BuildSite, Regex, &'static str)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        vec![
            (
                BuildSite::PobBin,
                Regex::new(r"https?://(?:www\.)?pobb\.in/(?:pob/)?([A-Za-z0-9_\-]+)").unwrap(),
                "https://pobb.in/pob/{id}",
            ),
            (
                BuildSite::Maxroll,
                Regex::new(r"https?://(?:www\.)?maxroll\.gg/poe2/pob/([A-Za-z0-9_\-]+)").unwrap(),
                "https://maxroll.gg/poe2/api/pob/{id}",
            ),
            (
                BuildSite::PoeNinja,
                Regex::new(r"https?://(?:www\.)?poe2?\.ninja/(?:poe2/)?pob/([A-Za-z0-9_\-]+)")
                    .unwrap(),
                "https://poe.ninja/poe2/pob/raw/{id}",
            ),
            (
                BuildSite::Poe2Db,
                Regex::new(r"https?://(?:www\.)?poe2db\.tw/pob/([A-Za-z0-9_\-]+)").unwrap(),
                "https://poe2db.tw/pob/{id}/raw",
            ),
            (
                BuildSite::Pastebin,
                Regex::new(r"https?://(?:www\.)?pastebin\.com/(?:raw/)?([A-Za-z0-9]+)").unwrap(),
                "https://pastebin.com/raw/{id}",
            ),
            (
                BuildSite::PastebinProxy,
                Regex::new(r"https?://(?:www\.)?pastebinp\.com/(?:raw/)?([A-Za-z0-9]+)").unwrap(),
                "https://pastebinp.com/raw/{id}",
            ),
            (
                BuildSite::Rentry,
                Regex::new(r"https?://(?:www\.)?rentry\.co/(?:paste/)?([A-Za-z0-9_\-]+)").unwrap(),
                "https://rentry.co/paste/{id}/raw",
            ),
        ]
    })
}

/// Extract all recognized PoB2 build links from a message (e.g. Discord chat message).
pub fn extract_build_links(text: &str) -> Vec<BuildLink> {
    let mut results = Vec::new();
    for (site, re, template) in link_patterns() {
        for caps in re.captures_iter(text) {
            let full = caps.get(0).unwrap().as_str().to_string();
            let id = caps.get(1).unwrap().as_str();
            let download_url = template.replace("{id}", id);
            if !results
                .iter()
                .any(|existing: &BuildLink| existing.download_url == download_url)
            {
                results.push(BuildLink {
                    site: *site,
                    original_url: full,
                    download_url,
                });
            }
        }
    }
    results
}

/// Convert a single build URL into its raw PoB code download URL.
pub fn download_url_for(url: &str) -> Option<String> {
    extract_build_links(url)
        .into_iter()
        .next()
        .map(|l| l.download_url)
}

/// Fetch a PoB2 code from a URL or return the input directly if it already looks like a raw code.
pub async fn fetch_pob_code(input: &str) -> Result<String, PobError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(PobError::EmptyInput);
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let download_url = download_url_for(trimmed)
            .ok_or_else(|| PobError::UnsupportedLink(trimmed.to_string()))?;

        let client = reqwest::Client::builder()
            .user_agent("PoR/0.1 (Path of Rust PoE2)")
            .build()?;

        let body = client
            .get(&download_url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;

        Ok(body.trim().to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_supported_sites() {
        let msg = "Check out my Deadeye https://pobb.in/abc123_XYZ and compare with https://maxroll.gg/poe2/pob/deadeye99 or https://pastebin.com/AbCd1234!";
        let links = extract_build_links(msg);
        assert_eq!(links.len(), 3);
        assert_eq!(links[0].site, BuildSite::PobBin);
        assert_eq!(links[0].download_url, "https://pobb.in/pob/abc123_XYZ");
        assert_eq!(links[1].site, BuildSite::Maxroll);
        assert_eq!(
            links[1].download_url,
            "https://maxroll.gg/poe2/api/pob/deadeye99"
        );
        assert_eq!(links[2].site, BuildSite::Pastebin);
        assert_eq!(links[2].download_url, "https://pastebin.com/raw/AbCd1234");
    }
}
