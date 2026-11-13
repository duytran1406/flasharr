//! Parsing of the Fshare folder API responses (task M3-4 part B).
//!
//! A page is JSON when it starts with `{` or `[`, else XML (rule 37). The XML
//! form uses `<item>` blocks with simple tags.

use flasharr_core::domain::CoreError;
use serde_json::Value;

use super::model::FolderApiItem;

/// Parses a folder page: JSON when it starts with `{` or `[`, else XML (rule 37).
pub(crate) fn parse_folder_response(text: &str) -> Result<(Vec<FolderApiItem>, bool), CoreError> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        parse_json_folder(text)
    } else {
        Ok(parse_xml_folder(text))
    }
}

fn parse_json_folder(text: &str) -> Result<(Vec<FolderApiItem>, bool), CoreError> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| CoreError::permanent("fshare: the folder page is not valid JSON"))?;
    let items: Vec<FolderApiItem> = value
        .get("items")
        .and_then(Value::as_array)
        .map(|entries| entries.iter().map(json_item).collect())
        .unwrap_or_default();
    let has_next = value.pointer("/_links/next").is_some_and(|v| !v.is_null());
    Ok((items, has_next))
}

fn json_item(raw: &Value) -> FolderApiItem {
    let text = |key: &str| {
        raw.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let number = |key: &str| {
        raw.get(key).and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        })
    };
    FolderApiItem {
        linkcode: text("linkcode"),
        name: text("name"),
        item_type: raw
            .get("type")
            .map(|v| match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            })
            .unwrap_or_default(),
        size: number("size").unwrap_or(0),
        mimetype: text("mimetype"),
        path: text("path"),
        modified: raw.get("modified").and_then(Value::as_i64),
    }
}

/// The XML form of the folder page: `<item>` blocks with simple tags.
fn parse_xml_folder(text: &str) -> (Vec<FolderApiItem>, bool) {
    let mut items = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<item>") {
        let after = &rest[start + "<item>".len()..];
        let Some(end) = after.find("</item>") else {
            break;
        };
        let block = &after[..end];
        let tag = |name: &str| tag_value(block, name).unwrap_or_default();
        items.push(FolderApiItem {
            linkcode: tag("linkcode"),
            name: tag("name"),
            item_type: tag("type"),
            size: tag("size").parse().unwrap_or(0),
            mimetype: tag("mimetype"),
            path: tag("path"),
            modified: tag("modified").parse().ok(),
        });
        rest = &after[end + "</item>".len()..];
    }
    let has_next = text.contains("<next>") && !text.contains("<next/>");
    (items, has_next)
}

fn tag_value(block: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = block.find(&open)? + open.len();
    let end = block.find(&close)?;
    (end > start).then(|| block[start..end].to_owned())
}

pub(crate) fn parse_file_response(text: &str) -> Result<FolderApiItem, CoreError> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| CoreError::permanent("fshare: the file response is not valid JSON"))?;
    if value.get("status").and_then(Value::as_i64) == Some(404) {
        return Err(CoreError::not_found("fshare: file not found"));
    }
    let current = value
        .get("current")
        .ok_or_else(|| CoreError::permanent("fshare: the file response has no current object"))?;
    Ok(json_item(current))
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
