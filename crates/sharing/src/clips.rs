// SPDX-License-Identifier: GPL-3.0-only
//! History is read only by explicit UI calls. The watchdog never queries it.
use crate::{Result, Sharing, api::Service, field, windows::fixed};
use serde_json::Value;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

#[derive(Clone)]
pub struct ClipSummary {
    pub id: i64,
    pub kind: String,
    pub message: String,
    pub created: i64,
    pub label: String,
}
#[derive(Clone)]
pub struct ClipPayload {
    pub text: Option<String>,
    pub files: Vec<PathBuf>,
}
const BAD: &str = "剪贴板条目不可用";
fn clip_kind(row: &Value) -> (&'static str, &'static str) {
    match field(row, "typeName") {
        "image" => ("image", "图片"),
        "link" => ("link", "链接"),
        "file" => ("file", "文件"),
        _ => ("text", "文本"),
    }
}
fn short(s: &str, len: usize) -> String {
    let mut out: String = s
        .chars()
        .take(len)
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    if s.chars().nth(len).is_some() {
        out.push('…')
    }
    out.trim().to_owned()
}
pub(crate) fn parse(row: &Value) -> Result<ClipSummary> {
    let (kind, name) = clip_kind(row);
    let source = if row["remote"] == true {
        "Mac"
    } else {
        field(row, "source")
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
    };
    let from = if source.trim().is_empty() {
        "Windows".into()
    } else {
        short(source, 40)
    };
    let preview = short(field(row, "preview"), 460);
    let message = if kind == "image" || preview.is_empty() {
        name.into()
    } else {
        preview
    };
    let n = row["size"].as_u64().ok_or(BAD)?;
    let size = if n >= 1048576 {
        format!("{:.1} MB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    };
    Ok(ClipSummary {
        id: row["id"].as_i64().filter(|v| *v > 0).ok_or(BAD)?,
        kind: kind.into(),
        message,
        created: row["createTime"].as_i64().ok_or(BAD)?,
        label: format!("{from}  ·  {name}  ·  {size}"),
    })
}
fn local(s: &str) -> Result<PathBuf> {
    let path = Path::new(s);
    let b = s.as_bytes();
    if !path.is_absolute()
        || b.len() < 3
        || !b[0].is_ascii_alphabetic()
        || &b[1..3] != b":\\"
        || s[2..].contains([':', '\0'])
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        || !fixed(&s[..3])
    {
        return Err(BAD.into());
    }
    for parent in path.ancestors() {
        if fs::symlink_metadata(parent)
            .map_err(|_| BAD)?
            .file_attributes()
            & 0x400
            != 0
        {
            return Err(BAD.into());
        }
    }
    Ok(path.to_owned())
}
pub(crate) fn decode(row: &Value, id: i64, kind: &str, store: &Path) -> Result<ClipPayload> {
    if row["id"] != id || clip_kind(row).0 != kind {
        return Err(BAD.into());
    }
    if matches!(kind, "text" | "link") {
        return Ok(ClipPayload {
            text: Some(row["content"].as_str().ok_or(BAD)?.into()),
            files: vec![],
        });
    }
    let mut files = row["filePaths"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .map(|p| local(p.as_str().ok_or(BAD)?))
        .collect::<Result<Vec<_>>>()?;
    if files.is_empty() {
        return Err(BAD.into());
    }
    if kind == "image" {
        let path = &files[0];
        let prefix = store.canonicalize().map_err(|_| BAD)?;
        let canonical = path.canonicalize().map_err(|_| BAD)?;
        let meta = fs::metadata(&canonical).map_err(|_| BAD)?;
        if !canonical.starts_with(prefix) || !meta.is_file() || meta.len() > 48 * 1024 * 1024 {
            return Err(BAD.into());
        }
        files.truncate(1);
    }
    Ok(ClipPayload { text: None, files })
}
impl Sharing {
    pub fn history(&self) -> Result<Vec<ClipSummary>> {
        if !self.linked() {
            return Err("请先完成配对".into());
        }
        let result = self.service()?.call("history?limit=30", None)?;
        result["items"]
            .as_array()
            .ok_or(BAD)?
            .iter()
            .take(30)
            .map(parse)
            .collect()
    }
    pub fn fetch(&self, id: i64, kind: &str) -> Result<ClipPayload> {
        if !self.linked() || id <= 0 || !matches!(kind, "text" | "link" | "image" | "file") {
            return Err(BAD.into());
        }
        let result = self.service()?.call(&format!("paste/{id}"), None)?;
        decode(&result, id, kind, &self.root.join("Data/images"))
    }
}
