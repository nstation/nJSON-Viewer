use crate::language::Language;
use encoding_rs::{UTF_16BE, UTF_16LE};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct JsonDocument {
    pub name: String,
    pub source: String,
    pub value: Value,
    pub warning: Option<String>,
    pub path: Option<PathBuf>,
}

pub fn parse_text(
    name: impl Into<String>,
    source: String,
    language: Language,
) -> Result<JsonDocument, String> {
    const MAX_BYTES: usize = 10 * 1024 * 1024;
    if source.len() > MAX_BYTES {
        return Err(format!(
            "{}: {:.1} MB",
            language.text(
                "入力サイズが上限（10MB）を超えています",
                "Input exceeds the 10 MB limit",
            ),
            source.len() as f64 / 1024.0 / 1024.0
        ));
    }
    let name = name.into();
    match serde_json::from_str::<Value>(&source) {
        Ok(value) => Ok(JsonDocument {
            name,
            source,
            value,
            warning: None,
            path: None,
        }),
        Err(strict_error) => {
            let mut relaxed = source.clone();
            json_strip_comments::strip(&mut relaxed).map_err(|error| {
                format!(
                    "{}: {error}",
                    language.text("JSONの前処理に失敗しました", "Could not preprocess JSON")
                )
            })?;
            match serde_json::from_str::<Value>(&relaxed) {
                Ok(value) => Ok(JsonDocument {
                    name,
                    source,
                    value,
                    warning: Some(
                        language
                            .text(
                                "コメントまたは末尾カンマを含む非標準JSONとして読み込みました。",
                                "Loaded non-standard JSON containing comments or trailing commas.",
                            )
                            .to_owned(),
                    ),
                    path: None,
                }),
                Err(_) => Err(format_json_error(&strict_error, language)),
            }
        }
    }
}

pub fn load_file(path: &Path, language: Language) -> Result<JsonDocument, String> {
    let metadata = fs::metadata(path).map_err(|error| {
        format!(
            "{}: {error}",
            language.text(
                "ファイル情報を取得できません",
                "Could not read file information"
            )
        )
    })?;
    const MAX_BYTES: u64 = 10 * 1024 * 1024;
    if metadata.len() > MAX_BYTES {
        return Err(format!(
            "{}: {:.1} MB",
            language.text(
                "ファイルサイズが上限（10MB）を超えています",
                "File exceeds the 10 MB limit",
            ),
            metadata.len() as f64 / 1024.0 / 1024.0
        ));
    }

    let bytes = fs::read(path).map_err(|error| {
        format!(
            "{}: {error}",
            language.text("ファイルを読み込めません", "Could not read the file")
        )
    })?;
    let source = decode_json_bytes(&bytes, language)?;
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("JSON")
        .to_owned();
    let mut document = parse_text(name, source, language)?;
    document.path = Some(path.to_owned());
    Ok(document)
}

fn decode_json_bytes(bytes: &[u8], language: Language) -> Result<String, String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (text, _, had_errors) = UTF_16LE.decode(&bytes[2..]);
        return (!had_errors).then(|| text.into_owned()).ok_or_else(|| {
            language
                .text(
                    "UTF-16 LEの文字コードを正しく読み込めません。",
                    "Could not decode the input as UTF-16 LE.",
                )
                .to_owned()
        });
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (text, _, had_errors) = UTF_16BE.decode(&bytes[2..]);
        return (!had_errors).then(|| text.into_owned()).ok_or_else(|| {
            language
                .text(
                    "UTF-16 BEの文字コードを正しく読み込めません。",
                    "Could not decode the input as UTF-16 BE.",
                )
                .to_owned()
        });
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(bytes.to_vec()).map_err(|error| {
        format!(
            "{}: {error}",
            language.text(
                "UTF-8、UTF-8 BOM付き、またはUTF-16として読み込めません",
                "Could not decode the input as UTF-8 or UTF-16",
            )
        )
    })
}

fn format_json_error(error: &serde_json::Error, language: Language) -> String {
    let (line, column) = (error.line(), error.column());
    match language {
        Language::Japanese => {
            format!("JSONの構文が正しくありません（行 {line}、列 {column}）: {error}")
        }
        Language::English => format!("Invalid JSON (line {line}, column {column}): {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_json() {
        let document = parse_text("test", r#"{"a":1}"#.to_owned(), Language::Japanese).unwrap();
        assert_eq!(document.value["a"], 1);
        assert!(document.warning.is_none());
    }

    #[test]
    fn parses_comments_and_trailing_commas_with_warning() {
        for (language, warning_fragment) in [
            (Language::Japanese, "非標準JSON"),
            (Language::English, "non-standard JSON"),
        ] {
            let document =
                parse_text("test", "{ // note\n \"a\": 1, }".to_owned(), language).unwrap();
            assert_eq!(document.value["a"], 1);
            assert!(document.warning.unwrap().contains(warning_fragment));
        }
    }

    #[test]
    fn reports_position_for_invalid_json() {
        for (language, location) in [
            (Language::Japanese, "行 2、列 8"),
            (Language::English, "line 2, column 8"),
        ] {
            let error = parse_text("test", "{\n  \"a\": }".to_owned(), language).unwrap_err();
            assert!(error.contains(location), "{error}");
        }
    }
}
