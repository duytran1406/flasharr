//! The file list of a .torrent, parsed from bencode.
//!
//! Ported from `utils/../torrent/metainfo.rs` (the pure parser; the legacy
//! file has no I/O). It feeds the evidence analysis and the engine's file
//! selection. Bounds: 10 MiB input, 10,000 files, 128 nesting levels,
//! 100,000 nodes.

const MAX_DEPTH: usize = 128;
const MAX_FILE_COUNT: usize = 10_000;
const MAX_INPUT_SIZE: usize = 10 * 1024 * 1024;
const MAX_NODES: usize = 100_000;

/// Whether the path ends in a media extension.
pub fn is_media_path(path: &str) -> bool {
    matches!(
        path.rsplit('.')
            .next()
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("mkv" | "mp4" | "avi" | "mov" | "wmv" | "m4v" | "ts" | "m2ts" | "webm")
    )
}

/// One file of a torrent.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct MetainfoFile {
    pub path_components: Vec<String>,
    pub path: String,
    pub length: u64,
    pub index: usize,
}

/// A torrent's content, after safety checks.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Metainfo {
    pub root_name: String,
    pub files: Vec<MetainfoFile>,
    pub total_size: u64,
    pub file_count: usize,
    pub media_file_count: usize,
}

enum Value<'a> {
    Bytes(&'a [u8]),
    Integer(u64),
    List(Vec<Value<'a>>),
    Dict(Vec<(&'a [u8], Value<'a>)>),
}

struct Parser<'a> {
    input: &'a [u8],
    offset: usize,
    nodes: usize,
}

impl<'a> Parser<'a> {
    fn bytes(&mut self) -> Result<&'a [u8], String> {
        let start = self.offset;
        while self.input.get(self.offset).is_some_and(u8::is_ascii_digit) {
            self.offset += 1;
        }
        if self.offset == start || self.input.get(self.offset) != Some(&b':') {
            return Err("invalid byte string".into());
        }
        if self.offset - start > 1 && self.input[start] == b'0' {
            return Err("invalid byte string length".into());
        }
        let length = std::str::from_utf8(&self.input[start..self.offset])
            .map_err(|_| "invalid byte string length")?
            .parse::<usize>()
            .map_err(|_| "byte string length overflow")?;
        self.offset += 1;
        let end = self
            .offset
            .checked_add(length)
            .ok_or("byte string length overflow")?;
        let value = self
            .input
            .get(self.offset..end)
            .ok_or("truncated byte string")?;
        self.offset = end;
        Ok(value)
    }

    fn value(&mut self, depth: usize) -> Result<Value<'a>, String> {
        if depth > MAX_DEPTH {
            return Err("maximum bencode depth exceeded".into());
        }
        self.nodes = self.nodes.checked_add(1).ok_or("node budget exceeded")?;
        if self.nodes > MAX_NODES {
            return Err("node budget exceeded".into());
        }
        match self.input.get(self.offset).copied() {
            Some(b'0'..=b'9') => Ok(Value::Bytes(self.bytes()?)),
            Some(b'i') => {
                self.offset += 1;
                let start = self.offset;
                while self.input.get(self.offset) != Some(&b'e') {
                    match self.input.get(self.offset) {
                        Some(b'0'..=b'9') => self.offset += 1,
                        _ => return Err("invalid integer".into()),
                    }
                }
                if self.offset == start || (self.offset - start > 1 && self.input[start] == b'0') {
                    return Err("invalid integer".into());
                }
                let integer = std::str::from_utf8(&self.input[start..self.offset])
                    .map_err(|_| "invalid integer")?
                    .parse::<u64>()
                    .map_err(|_| "integer overflow")?;
                self.offset += 1;
                Ok(Value::Integer(integer))
            }
            Some(b'l') => {
                self.offset += 1;
                let mut values = Vec::new();
                while self.input.get(self.offset) != Some(&b'e') {
                    values.push(self.value(depth + 1)?);
                }
                self.offset += 1;
                Ok(Value::List(values))
            }
            Some(b'd') => {
                self.offset += 1;
                let mut values = Vec::new();
                while self.input.get(self.offset) != Some(&b'e') {
                    let key = self.bytes()?;
                    let value = self.value(depth + 1)?;
                    values.push((key, value));
                }
                self.offset += 1;
                Ok(Value::Dict(values))
            }
            _ => Err("invalid bencode value".into()),
        }
    }
}

fn field<'a>(dict: &'a [(&[u8], Value<'a>)], key: &[u8]) -> Result<Option<&'a Value<'a>>, String> {
    let mut found = dict.iter().filter(|(candidate, _)| *candidate == key);
    let value = found.next().map(|(_, value)| value);
    if found.next().is_some() {
        return Err("duplicate dictionary key".into());
    }
    Ok(value)
}

fn text(value: &Value<'_>) -> Result<String, String> {
    match value {
        Value::Bytes(bytes) if !bytes.is_empty() => Ok(String::from_utf8_lossy(bytes).into_owned()),
        _ => Err("expected non-empty byte string".into()),
    }
}

/// Parses the `info` dictionary of a .torrent into its file list.
///
/// Every malformed input is an `Err`; nothing panics on hostile bytes.
pub fn inspect_metainfo(input: &[u8]) -> Result<Metainfo, String> {
    if input.len() > MAX_INPUT_SIZE {
        return Err("metainfo exceeds size limit".into());
    }
    let mut parser = Parser {
        input,
        offset: 0,
        nodes: 0,
    };
    let root = parser.value(0)?;
    if parser.offset != input.len() {
        return Err("trailing bencode data".into());
    }
    let Value::Dict(root) = root else {
        return Err("metainfo root is not a dictionary".into());
    };
    let Some(Value::Dict(info)) = field(&root, b"info")? else {
        return Err("missing info dictionary".into());
    };
    let root_name = text(field(info, b"name")?.ok_or("missing name")?)?;
    validate_component(&root_name)?;

    let files = parse_files(info, &root_name)?;
    let total_size = files.iter().try_fold(0u64, |sum, file| {
        sum.checked_add(file.length).ok_or("total size overflow")
    })?;
    let media_file_count = files
        .iter()
        .filter(|file| is_media_path(&file.path))
        .count();
    Ok(Metainfo {
        root_name,
        file_count: files.len(),
        media_file_count,
        total_size,
        files,
    })
}

/// Reads the file list from the `info` dict: either `files` (multi-file) or
/// `length` (single-file).
fn parse_files<'a>(
    info: &'a [(&'a [u8], Value<'a>)],
    root_name: &str,
) -> Result<Vec<MetainfoFile>, String> {
    if let Some(value) = field(info, b"files")? {
        let Value::List(entries) = value else {
            return Err("files is not a list".into());
        };
        if entries.is_empty() || entries.len() > MAX_FILE_COUNT {
            return Err("invalid file count".into());
        }
        let mut paths = std::collections::HashSet::with_capacity(entries.len());
        let mut files = Vec::with_capacity(entries.len());
        for entry in entries {
            let Value::Dict(entry) = entry else {
                return Err("file is not a dictionary".into());
            };
            let length = match field(entry, b"length")?.ok_or("missing file length")? {
                Value::Integer(value) => *value,
                _ => return Err("invalid file length".into()),
            };
            let Value::List(parts) = field(entry, b"path")?.ok_or("missing file path")? else {
                return Err("invalid file path".into());
            };
            if parts.is_empty() {
                return Err("empty file path".into());
            }
            let path_components = parts.iter().map(text).collect::<Result<Vec<_>, _>>()?;
            for component in &path_components {
                validate_component(component)?;
            }
            let path = path_components.join("/");
            if !paths.insert(path_components.clone()) {
                return Err("duplicate file path".into());
            }
            files.push(MetainfoFile {
                path_components,
                path,
                length,
                index: files.len(),
            });
        }
        Ok(files)
    } else {
        let length = match field(info, b"length")?.ok_or("missing length")? {
            Value::Integer(value) => *value,
            _ => return Err("invalid length".into()),
        };
        Ok(vec![MetainfoFile {
            path_components: vec![root_name.to_string()],
            path: root_name.to_string(),
            length,
            index: 0,
        }])
    }
}

fn validate_component(component: &str) -> Result<(), String> {
    if component == "."
        || component == ".."
        || component.contains('\0')
        || component.contains('/')
        || component.contains('\\')
    {
        return Err("unsafe path component".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "metainfo_tests.rs"]
mod tests;
