pub mod codec;
pub mod item_text;
pub mod sites;
pub mod xml;

use thiserror::Error;

pub use codec::{decode_pob_code, encode_pob_code};
pub use item_text::{ItemRarity, ModLine, ModSource, ParsedItem, parse_item_text};
pub use sites::{BuildLink, BuildSite, download_url_for, extract_build_links, fetch_pob_code};
pub use xml::{
    BuildDocument, BuildInfo, ConfigSet, ConfigValue, GemSpec, ItemEntry, ItemSet, SkillGroup,
    SkillSet, TreeSpec, parse_pob_xml,
};

#[derive(Debug, Error)]
pub enum PobError {
    #[error("base64 decode failed: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("zlib decompression/compression failed: {0}")]
    Zlib(#[from] std::io::Error),
    #[error("invalid UTF-8 in decompressed PoB XML: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
    #[error("XML parse error: {0}")]
    Xml(String),
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("unsupported or invalid build link: {0}")]
    UnsupportedLink(String),
    #[error("empty build input")]
    EmptyInput,
}

/// Convenience helper: decode a raw PoB2 base64 code directly into a [`BuildDocument`].
pub fn decode_build(pob_code: &str) -> Result<BuildDocument, PobError> {
    let xml = decode_pob_code(pob_code)?;
    parse_pob_xml(&xml)
}

/// Convenience helper: resolve either a supported URL (pobb.in, maxroll, pastebin, etc.)
/// or a raw PoB2 code into a [`BuildDocument`].
pub async fn load_build(input: &str) -> Result<BuildDocument, PobError> {
    let code = fetch_pob_code(input).await?;
    decode_build(&code)
}
