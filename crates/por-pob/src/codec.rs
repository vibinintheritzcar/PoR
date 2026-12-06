use std::io::{Read, Write};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::PobError;

/// Decode a Path of Building 2 share code (URL-safe base64 + zlib) into its raw XML string.
pub fn decode_pob_code(code: &str) -> Result<String, PobError> {
    let trimmed: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if trimmed.is_empty() {
        return Err(PobError::EmptyInput);
    }

    // PoB uses URL-safe base64 (`-` and `_`), sometimes with and sometimes without `=` padding.
    let compressed = URL_SAFE
        .decode(&trimmed)
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed.trim_end_matches('=')))
        .or_else(|_| STANDARD.decode(&trimmed))?;

    let mut decoder = ZlibDecoder::new(&compressed[..]);
    let mut xml_bytes = Vec::new();
    decoder.read_to_end(&mut xml_bytes)?;

    Ok(String::from_utf8(xml_bytes)?)
}

/// Encode raw Path of Building 2 XML into a PoB share code (zlib + URL-safe base64).
pub fn encode_pob_code(xml: &str) -> Result<String, PobError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(xml.as_bytes())?;
    let compressed = encoder.finish()?;
    Ok(URL_SAFE.encode(compressed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_pob_code() {
        let sample_xml = r#"<?xml version="1.0" encoding="UTF-8"?><PathOfBuilding2><Build level="92" className="Ranger" ascendClassName="Deadeye"/></PathOfBuilding2>"#;
        let code = encode_pob_code(sample_xml).expect("encode should succeed");
        let decoded = decode_pob_code(&code).expect("decode should succeed");
        assert_eq!(decoded, sample_xml);

        // Also works without trailing `=` padding and with embedded newlines.
        let unpadded = format!("  {}\n", code.trim_end_matches('='));
        let decoded2 = decode_pob_code(&unpadded).expect("unpadded decode should succeed");
        assert_eq!(decoded2, sample_xml);
    }
}
