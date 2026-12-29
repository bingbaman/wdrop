// SPDX-License-Identifier: GPL-3.0-only
use crate::{DropItem, RecentDrops};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    os::windows::{ffi::OsStrExt, fs::MetadataExt, process::CommandExt},
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
    time::UNIX_EPOCH,
};
use windows::{
    Win32::{
        Storage::FileSystem::{
            FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM,
            GetDriveTypeW,
        },
        System::{
            Com::CoTaskMemFree,
            SystemInformation::{GetSystemDirectoryW, GetWindowsDirectoryW},
            Threading::CREATE_NO_WINDOW,
        },
        UI::Shell::{
            FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_ProgramFiles, KF_FLAG_DEFAULT,
            SHGetKnownFolderPath,
        },
    },
    core::{GUID, PCWSTR},
};

pub(crate) fn system_dir(windows: bool) -> Option<PathBuf> {
    let mut b = vec![0u16; 32768];
    let count = unsafe {
        if windows {
            GetWindowsDirectoryW(Some(&mut b))
        } else {
            GetSystemDirectoryW(Some(&mut b))
        }
    } as usize;
    if count == 0 || count >= b.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16(&b[..count]).ok()?))
}

fn folder(which: &GUID) -> Option<PathBuf> {
    unsafe {
        let value = SHGetKnownFolderPath(which, KF_FLAG_DEFAULT, None).ok()?;
        let path = value.to_string().ok();
        CoTaskMemFree(Some(value.0.cast()));
        path.map(PathBuf::from).filter(|p| p.is_absolute())
    }
}
pub(crate) fn drop_client() -> Option<PathBuf> {
    let client = folder(&FOLDERID_ProgramFiles)?
        .join("nekodrop")
        .join("nekodrop.exe");
    if present(&client) { Some(client) } else { None }
}
fn local(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    if !path.is_absolute()
        || !letter.is_ascii_alphabetic()
        || path
            .as_os_str()
            .encode_wide()
            .skip(2)
            .any(|c| c == 58 || c < 32)
    {
        return false;
    }
    if path.components().any(|v| match v {
        Component::ParentDir | Component::CurDir => true,
        Component::Normal(x) => x.to_string_lossy().ends_with(['.', ' ']),
        _ => false,
    }) {
        return false;
    }
    let disk = [letter as u16, 58, 92, 0];
    // DRIVE_REMOVABLE or DRIVE_FIXED. Never resolve UNC, device or mapped drives.
    matches!(unsafe { GetDriveTypeW(PCWSTR(disk.as_ptr())) }, 2 | 3)
}
fn checked(path: &Path) -> Option<fs::Metadata> {
    if !local(path) {
        return None;
    }
    let mut current = PathBuf::new();
    for part in path.components() {
        current.push(part);
        if matches!(part, Component::Normal(_))
            && fs::symlink_metadata(&current).ok()?.file_attributes()
                & FILE_ATTRIBUTE_REPARSE_POINT.0
                != 0
        {
            return None;
        }
    }
    fs::symlink_metadata(path).ok()
}
pub fn present(path: &Path) -> bool {
    checked(path).is_some_and(|m| {
        m.is_file()
            && m.file_attributes()
                & (FILE_ATTRIBUTE_REPARSE_POINT.0
                    | FILE_ATTRIBUTE_HIDDEN.0
                    | FILE_ATTRIBUTE_SYSTEM.0)
                == 0
    })
}

/// Select a received file in Explorer. Never execute it or resolve shortcuts.
pub fn reveal(path: &Path) -> Result<(), String> {
    let directory = checked(path).is_some_and(|m| m.is_dir());
    if !directory && !present(path) {
        return Err("文件或收件目录已不可用。".into());
    }
    let mut cmd = Command::new(
        system_dir(true)
            .ok_or("找不到系统目录。")?
            .join("explorer.exe"),
    );
    if !directory {
        cmd.raw_arg("/select,");
    }
    cmd.arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|_| "无法在资源管理器中显示。".into())
}

pub fn open_drop(files: &[PathBuf]) -> Result<(), String> {
    let exe = drop_client().ok_or("请先安装隔空投送组件。")?;
    if files.iter().any(|p| !present(p)) {
        return Err("请选择本机上的有效文件。".into());
    }
    let mut command = Command::new(&exe);
    command
        .current_dir(exe.parent().unwrap())
        .creation_flags(CREATE_NO_WINDOW.0);
    if !files.is_empty() {
        command.arg("--send").args(files);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|_| "无法启动投送客户端。".into())
}

fn prop<'a>(doc: &'a Value, name: &str) -> &'a Value {
    doc.as_object()
        .and_then(|o| o.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)))
        .map(|(_, v)| v)
        .unwrap_or(&Value::Null)
}
fn text<'a>(doc: &'a Value, key: &str) -> &'a str {
    prop(doc, key).as_str().unwrap_or("").trim()
}
fn read_doc(path: &Path) -> Option<Value> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    if !present(path) {
        return None;
    }
    let mut raw = vec![];
    File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() as u64 > LIMIT {
        return None;
    }
    serde_json::from_slice(raw.strip_prefix(&[239, 187, 191]).unwrap_or(&raw)).ok()
}
fn describe(path: &Path) -> Option<DropItem> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_uppercase();
    let kind = match ext.as_str() {
        "JPG" | "JPEG" | "PNG" | "HEIF" | "HEIC" | "WEBP" | "GIF" | "AVIF" => "image",
        "MP4" | "M4V" | "MOV" | "MKV" | "AVI" => "video",
        "MP3" | "FLAC" | "AAC" | "WAV" | "M4A" => "audio",
        _ => "file",
    };
    let n = fs::metadata(path).ok()?.len();
    let ext = if (1..10).contains(&ext.len()) {
        &ext
    } else {
        "文件"
    };
    let size = if n >= 1 << 30 {
        format!("{:.1} GB", n as f64 / (1u64 << 30) as f64)
    } else if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / (1u64 << 20) as f64)
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    };
    Some(DropItem {
        path: path.into(),
        title: path.file_name()?.to_string_lossy().into(),
        kind: kind.into(),
        detail: format!("{ext}  ·  {size}"),
    })
}
fn beneath(path: &Path, folder: &Path) -> bool {
    let mut it = path.components();
    for part in folder.components() {
        if !it
            .next()
            .is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(part.as_os_str()))
        {
            return false;
        }
    }
    it.next().is_some()
}
fn scan(
    dir: &Path,
    depth: u8,
    remaining: &mut usize,
    items: &mut Vec<(std::time::SystemTime, PathBuf)>,
) {
    if *remaining == 0 || !checked(dir).is_some_and(|s| s.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for row in entries.flatten() {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        let path = row.path();
        let Ok(meta) = row.metadata() else {
            continue;
        };
        if meta.file_attributes()
            & (FILE_ATTRIBUTE_REPARSE_POINT.0 | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0)
            != 0
            || row.file_name().to_string_lossy().starts_with('.')
        {
            continue;
        }
        if meta.is_dir() && depth > 0 {
            scan(&path, depth - 1, remaining, items);
        }
        if !meta.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "tmp" | "part" | "partial" | "url" | "crdownload"
        ) {
            items.push((meta.created().unwrap_or(UNIX_EPOCH), path));
        }
    }
}
fn collect(root: &Path, default: &Path) -> Option<RecentDrops> {
    let mut out = RecentDrops {
        folder: default.into(),
        ..Default::default()
    };
    let config = root.join("settings.json");
    if config.try_exists().ok()? {
        let settings = read_doc(&config)?;
        if let Some(value) = ["CustomSaveFolder", "SaveFolder"]
            .into_iter()
            .map(|key| text(&settings, key))
            .find(|v| !v.is_empty())
        {
            out.folder = PathBuf::from(value);
        }
    }
    if !local(&out.folder)
        || out.folder.try_exists().ok()? && !checked(&out.folder).is_some_and(|m| m.is_dir())
    {
        return Some(RecentDrops {
            error: "收件目录不可用".into(),
            ..Default::default()
        });
    }
    let history = root.join("history.json");
    let mut seen = HashSet::new();
    if history.try_exists().ok()? {
        let document = read_doc(&history)?;
        let rows = if document.is_object() {
            prop(&document, "items")
        } else {
            &document
        }
        .as_array()?;
        for row in rows.iter().take(8192) {
            if !text(row, "Direction").eq_ignore_ascii_case("received")
                || !text(row, "URL").is_empty()
                || !matches!(
                    text(row, "Status").to_ascii_lowercase().as_str(),
                    "" | "done" | "success" | "received" | "completed"
                )
            {
                continue;
            }
            let Some(paths) = prop(row, "Paths").as_array() else {
                continue;
            };
            for path in paths.iter().filter_map(Value::as_str).map(Path::new) {
                if beneath(path, &out.folder)
                    && seen.insert(path.to_string_lossy().to_lowercase())
                    && present(path)
                    && let Some(item) = describe(path)
                {
                    out.items.push(item);
                }
                if out.items.len() >= 60 || seen.len() >= 4096 {
                    return Some(out);
                }
            }
        }
    } else if out
        .folder
        .as_os_str()
        .eq_ignore_ascii_case(default.as_os_str())
    {
        // No history: enumerate only the dedicated default inbox, never a custom folder.
        let mut files = vec![];
        let mut remaining = 4096;
        scan(default, 3, &mut remaining, &mut files);
        files.sort_unstable_by_key(|x| std::cmp::Reverse(x.0));
        out.items = files
            .into_iter()
            .filter(|(_, p)| present(p))
            .filter_map(|(_, p)| describe(&p))
            .take(60)
            .collect();
    }
    Some(out)
}
pub fn recent_drops() -> RecentDrops {
    folder(&FOLDERID_LocalAppData)
        .and_then(|root| {
            collect(
                &root.join("nekodrop"),
                &folder(&FOLDERID_Downloads)?.join("nekodrop"),
            )
        })
        .unwrap_or_else(|| RecentDrops {
            error: "暂时无法读取收件记录".into(),
            ..Default::default()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unsafe_paths_without_opening_them() {
        for bad in [
            r"\\remote\share\file",
            r"C:\safe\..\file",
            r"C:\safe\file:stream",
            r"\\?\C:\safe\file",
            "local",
        ] {
            assert!(!local(Path::new(bad)));
        }
        assert!(!beneath(
            Path::new(r"C:\safe_alt\file"),
            Path::new(r"C:\safe")
        ));
        assert!(beneath(Path::new(r"C:\Safe\file"), Path::new(r"C:\safe")));
    }
    #[test]
    fn history_is_scoped_and_deduplicated() {
        use serde_json::json;
        use std::time::SystemTime;
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!(
                "test-inbox-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir(&dir).unwrap();
        let inbox = dir.join("received");
        fs::create_dir(&inbox).unwrap();
        let sample = inbox.join("雨夜.png");
        fs::write(&sample, b"test").unwrap();
        fs::write(inbox.join("partial.part"), b"test").unwrap();
        let default = collect(&dir, &inbox).unwrap();
        assert_eq!(default.items.len(), 1);
        assert_eq!(default.items[0].kind, "image");
        let outside = dir.join("other.txt");
        fs::write(&outside, b"test").unwrap();
        fs::write(
            dir.join("settings.json"),
            json!({"CustomSaveFolder":dir}).to_string(),
        )
        .unwrap();
        assert!(collect(&dir, &inbox).unwrap().items.is_empty());
        fs::write(
            dir.join("settings.json"),
            json!({"SaveFolder":inbox}).to_string(),
        )
        .unwrap();
        let history = dir.join("history.json");
        fs::write(&history, "[").unwrap();
        assert!(collect(&dir, &inbox).is_none());
        let reject = inbox.join("reject.txt");
        fs::write(&reject, b"test").unwrap();
        fs::write(
            &history,
            json!({"items":[
                {"Direction":"received","Paths":[outside]},
                {"Direction":"received","Paths":[reject],"Status":"failed"},
                {"Direction":"received","Paths":[reject],"Url":"link"},
                {"Direction":"sent","Paths":[reject]},
                {"direction":"received","status":"done","paths":[sample,sample]}
            ]})
            .to_string(),
        )
        .unwrap();
        assert_eq!(collect(&dir, &inbox).unwrap(), default);
        fs::rename(sample, inbox.join("moved.png")).unwrap();
        assert!(collect(&dir, &inbox).unwrap().items.is_empty());
        // Remove only the synthetic fixture we just created in Cargo's output tree.
        fs::remove_dir_all(dir).unwrap();
    }
}
