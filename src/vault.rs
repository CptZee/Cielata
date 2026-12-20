use serde::{Deserialize, Deserializer, Serializer};
const PREFIX: &str = "dpapi-v1:";
pub fn serialize<S: Serializer>(base: &str, s: S) -> Result<S::Ok, S::Error> {
    if base.starts_with(PREFIX) {
        return s.serialize_str(base);
    }
    let data = super::library::session::seal("addon", base);
    if data.is_empty() {
        return Err(serde::ser::Error::custom("Cannot protect provider URL"));
    }
    let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
    s.serialize_str(&format!("{PREFIX}{hex}"))
}
pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = String::deserialize(d)?;
    let Some(hex) = value.strip_prefix(PREFIX) else {
        return Ok(value);
    };
    if hex.is_ascii()
        && hex.len() % 2 == 0
        && let Some(bytes) = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
            .collect::<Option<Vec<_>>>()
        && let Some((tag, base)) = super::library::session::open(&bytes)
        && tag == "addon"
    {
        return Ok(base);
    }
    // Preserve inaccessible ciphertext when a portable folder changes Windows accounts.
    Ok(value)
}
#[cfg(all(test, windows))]
#[test]
fn provider_migration() {
    let base = "https://example.org/private-token";
    let p = super::Provider::parse(
        base.into(),
        &serde_json::json!({"name":"Example","resources":["stream"],"types":["movie"]}),
    )
    .unwrap();
    let encoded = serde_json::to_string(&p).unwrap();
    assert!(!encoded.contains("private-token"));
    let mut loaded: super::Provider = serde_json::from_str(&encoded).unwrap();
    assert_eq!(loaded.base, base);
    loaded.denied.insert("stream".into());
    assert!(!loaded.accepts("movie", "tt123"));
}
