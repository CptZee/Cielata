use crate::{Reply, Value};
use std::io::{Cursor, Read};
const LIMIT: u64 = 4_000_000;
fn get(url: &str) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(0)
        .timeout(std::time::Duration::from_secs(14))
        .build()
        .get(url)
        .set("User-Agent", "CielataDesktop/0.3")
        .call()
        .map_err(|_| "YTS is unavailable for this title.")?
        .into_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Incomplete YTS response")?;
    if data.len() as u64 > LIMIT {
        return Err("YTS response too large".into());
    }
    Ok(data)
}
fn valid(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() < 300
        && slug
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn parse(html: &str) -> Value {
    let mut rows = vec![];
    for row in html.split("</tr>") {
        let Some((_, s)) = row.split_once("class=\"sub-lang\">") else {
            continue;
        };
        let Some((lang, _)) = s.split_once('<') else {
            continue;
        };
        let Some((slug, _)) = s
            .split_once("href=\"/subtitles/")
            .and_then(|(_, v)| v.split_once('"'))
        else {
            continue;
        };
        if !valid(slug) || lang.trim().is_empty() {
            continue;
        }
        let uploader = s
            .split_once("class=\"uploader-cell\">")
            .and_then(|(_, v)| v.split_once('<'))
            .map(|v| v.0)
            .unwrap_or("");
        let label = format!(
            "YTS  ·  {}  ·  {}",
            uploader,
            slug.rsplit('-').next().unwrap_or("")
        );
        rows.push(serde_json::json!({"lang":lang.trim(),"url":slug,"subtitleFileName":label}));
        if rows.len() >= 500 {
            break;
        }
    }
    serde_json::json!({"subtitles":rows})
}
pub(super) fn search(id: &str) -> Reply {
    if !id
        .strip_prefix("tt")
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("YTS supports movies only.".into());
    }
    let bytes = get(&format!("https://yts-subs.com/movie-imdb/{id}"))?;
    Ok(parse(&String::from_utf8_lossy(&bytes)))
}
fn extract(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Invalid YTS archive")?;
    for i in 0..archive.len().min(30) {
        let Ok(file) = archive.by_index(i) else {
            continue;
        };
        if !file.is_file() || !file.name().to_lowercase().ends_with(".srt") || file.size() > LIMIT {
            continue;
        }
        // Never use paths from the archive. Only copy bounded caption data.
        let mut data = vec![];
        file.take(LIMIT + 1)
            .read_to_end(&mut data)
            .map_err(|_| "Incomplete YTS subtitle")?;
        if data.len() as u64 <= LIMIT && data.windows(3).any(|w| w == b"-->") {
            return Ok(data);
        }
    }
    Err("No usable SRT in this release.".into())
}
pub(super) fn download(slug: String, path: std::path::PathBuf) -> Reply {
    if !valid(&slug) {
        return Err("Invalid YTS release".into());
    }
    let data = extract(get(&format!(
        "https://subtitles.yts-subs.com/subtitles/{slug}.zip"
    ))?)?;
    std::fs::write(&path, data).map_err(|_| "Cannot save temporary subtitle")?;
    Ok(Value::String(path.to_string_lossy().into_owned()))
}
#[test]
fn movie_rows() {
    let html =
        r#"<tr><span class="sub-lang">English</span><a href="/subtitles/title-yify-123"></a></tr>"#;
    assert_eq!(parse(html)["subtitles"][0]["lang"], "English");
    assert!(!valid("../bad"));
    assert!(search("tt123:1:1").is_err());
}
#[test]
#[ignore = "requires YTS"]
fn live_yts() {
    let list = search("tt0133093").unwrap();
    let first = list["subtitles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["lang"] == "English")
        .unwrap();
    let temp = tempfile::tempdir().unwrap();
    download(
        crate::field(first, "url").into(),
        temp.path().join("test.srt"),
    )
    .unwrap();
}
