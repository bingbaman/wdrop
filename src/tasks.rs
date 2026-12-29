// SPDX-License-Identifier: GPL-3.0-only
use crate::{config, install, shell};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
};
use wdrop_sharing::{Candidate, ClipStatus, ClipSummary, PairSession, Sharing};
pub enum Job {
    Purge,
    Play(bool, bool),
    InstallDrop,
    Login(bool),
    Share(Option<bool>),
    Search,
    Candidate(Candidate),
    Cancel,
    History,
    Copy(i64, String),
    Rename(String),
    Filter(String),
    Send(Vec<PathBuf>),
    Reveal(PathBuf),
}
pub enum Reply {
    Play(bool, bool),
    Drop,
    Login(bool),
    Share(ClipStatus, Option<bool>, bool),
    Candidates(Vec<Candidate>),
    Cancel,
    History(Vec<ClipSummary>, HashMap<i64, Vec<u8>>),
    Text(String),
    Photo(Vec<u8>),
    Files(Vec<PathBuf>),
    Name(String),
    Filter(String),
}
type R<T> = Result<T, String>;
pub struct Worker {
    tx: Sender<Job>,
    rx: Receiver<R<Reply>>,
    pub busy: Option<&'static str>,
    queued: Option<(Job, &'static str)>,
}
impl Worker {
    pub fn new() -> Self {
        let (tx, jobs) = mpsc::channel();
        let (answer, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let adapter = Sharing::new(&config::base());
            let mut pair = None;
            let mut resumed = false;
            let mut cache = HashMap::new();
            while let Ok(job) = jobs.recv() {
                if matches!(&job, Job::Purge) {
                    cache.clear();
                    continue;
                }
                let result = run(job, &adapter, &mut pair, &mut resumed, &mut cache);
                if answer.send(result).is_err() {
                    break;
                }
            }
        });
        Self {
            tx,
            rx,
            busy: None,
            queued: None,
        }
    }
    pub fn purge(&self) {
        let _ = self.tx.send(Job::Purge);
    }
    pub fn request(&mut self, job: Job, label: &'static str) -> bool {
        if self.busy.is_some() {
            if !label.is_empty() && self.busy == Some("") && self.queued.is_none() {
                self.queued = Some((job, label));
                return true;
            }
            return false;
        }
        if self.tx.send(job).is_err() {
            return false;
        }
        self.busy = Some(label);
        true
    }
    pub fn poll(&mut self) -> Option<R<Reply>> {
        match self.rx.try_recv() {
            Ok(result) => {
                self.busy = None;
                if let Some((j, l)) = self.queued.take() {
                    self.request(j, l);
                }
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => self
                .busy
                .take()
                .map(|_| Err("组件线程已退出，请重新启动 wdrop".into())),
        }
    }
}
fn allowed_peer(address: &str) -> R<()> {
    if !shell::ask(&if crate::i18n::english() {
        format!(
            "Allow this Mac ({address}) to sync with this PC?\nInbound firewall rules will apply only to this address on private Ethernet. Both computers may store passwords, verification codes and other clipboard history."
        )
    } else {
        format!(
            "允许这台 Mac（{address}）与本机同步？\n仅为专用以太网和此地址添加入站规则。两台电脑均可能保存密码、验证码及其他剪贴板历史。"
        )
    }) {
        return Err("已取消共享授权".into());
    }
    install::firewall("sync", Some(address))
}
fn photo(path: &std::path::Path, small: bool) -> R<Vec<u8>> {
    if !path.is_absolute()
        || !path.is_file()
        || path.metadata().map_err(|_| "图片不可用")?.len() > 32 * 1024 * 1024
    {
        return Err("无法预览此图片".into());
    }
    let reader = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|_| "无法打开图片")?;
    let mut limits = image::Limits::default();
    limits.max_image_height = Some(16384);
    limits.max_image_width = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut reader = reader;
    reader.limits(limits);
    let im = reader.decode().map_err(|_| "无法解码图片")?;
    let im = if small { im.thumbnail(600, 160) } else { im };
    let mut buf = std::io::Cursor::new(vec![]);
    im.write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|_| "图片不可用")?;
    Ok(buf.into_inner())
}
fn run(
    j: Job,
    a: &Sharing,
    pair: &mut Option<PairSession>,
    resumed: &mut bool,
    cache: &mut HashMap<i64, Vec<u8>>,
) -> R<Reply> {
    Ok(match j {
        Job::Purge => {
            cache.clear();
            Reply::Cancel
        }
        Job::Play(audio, rule) => {
            install::prepare_media(audio)?;
            if rule {
                install::firewall("play", None)?
            }
            Reply::Play(audio, rule)
        }
        Job::InstallDrop => {
            install::install_drop()?;
            Reply::Drop
        }

        Job::Login(on) => {
            install::login(on)?;
            Reply::Login(on)
        }
        Job::Share(change) => {
            if change == Some(false) {
                cache.clear()
            }
            if !a.linked() && change.is_none() {
                Reply::Share(
                    ClipStatus {
                        running: false,
                        connected: false,
                        message: "尚未配对".into(),
                    },
                    None,
                    false,
                )
            } else {
                Reply::Share(a.check(change)?, change, false)
            }
        }
        Job::Search => {
            *pair = None;
            *resumed = false;
            let lan = wdrop_receivers::find_network()
                .filter(|v| !v.wifi)
                .ok_or("请先连接专用以太网")?;
            if lan.ip.is_empty() {
                return Err("专用网络不可用".into());
            }
            install::prepare_share()?;
            if a.linked() {
                allowed_peer(&a.existing_peer_address_with_consent(||if shell::ask("旧配对缺少 Mac 地址。是否临时启动同步服务查找地址？期间可能读取、同步并保存新的剪贴板内容，查询后自动关闭。"){Ok(())}else{Err("已取消旧配对核验".into())})?)?;
                Reply::Share(a.check(Some(true))?, Some(true), true)
            } else {
                let mut s = a.begin_pair()?;
                let devices = if let Some(known) = s.resume()? {
                    *resumed = true;
                    vec![known]
                } else {
                    s.search()?
                };
                if devices.is_empty() {
                    return Err(
                        "未发现设备。请在同一网络的 Mac 上打开 CrossPaste 并允许本地网络。".into(),
                    );
                }
                *pair = Some(s);
                Reply::Candidates(devices)
            }
        }
        Job::Candidate(c) => {
            let mut session = pair.take().ok_or("请重新搜索")?;
            if !*resumed {
                session.initiate(&c)?;
                let mut prompt = "输入 Mac 上显示的六位配对码".to_string();
                loop {
                    let mut pin = shell::prompt(&prompt, "", true).ok_or("已取消配对")?;
                    let result = session.submit(&pin);
                    use zeroize::Zeroize;
                    pin.zeroize();
                    match result {
                        Ok(()) => break,
                        Err(e) if e.starts_with("配对码不正确") || e.starts_with("请输入 Mac") => {
                            prompt = e
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            session.finish(&c, allowed_peer)?;
            drop(session);
            Reply::Share(a.check(Some(true))?, Some(true), true)
        }
        Job::Cancel => {
            *pair = None;
            Reply::Cancel
        }
        Job::History => {
            let mut rows = a.history()?;
            rows.truncate(50);
            let mut thumbs = HashMap::new();
            for row in rows.iter().filter(|v| v.kind == "image").take(10) {
                if let Some(data) = cache.get(&row.id) {
                    thumbs.insert(row.id, data.clone());
                    continue;
                }
                if let Ok(p) = a.fetch(row.id, &row.kind)
                    && let Some(path) = p.files.first()
                    && let Ok(png) = photo(path, true)
                {
                    thumbs.insert(row.id, png);
                }
            }
            *cache = thumbs.clone();
            Reply::History(rows, thumbs)
        }
        Job::Copy(id, kind) => {
            let p = a.fetch(id, &kind)?;
            match kind.as_str() {
                "image" => Reply::Photo(photo(p.files.first().ok_or("图片已移除")?, false)?),
                "file" => Reply::Files(p.files),
                _ => Reply::Text(p.text.ok_or("文本已移除")?),
            }
        }
        Job::Rename(current) => {
            let Some(n) = shell::prompt("在 iPhone 上显示的设备名", &current, false) else {
                return Ok(Reply::Cancel);
            };
            let n = n.trim();
            if !config::valid_name(n) {
                return Err("名称应在 46 字节以内，不能含 @ . : / 等符号".into());
            }
            Reply::Name(n.into())
        }
        Job::Filter(q) => {
            Reply::Filter(shell::prompt("在最近的剪贴板内容中搜索", &q, false).unwrap_or(q))
        }
        Job::Send(paths) => {
            let paths = if paths.is_empty() {
                shell::pick()
            } else {
                paths
            };
            if !paths.is_empty() {
                wdrop_receivers::open_drop(&paths)?
            }
            Reply::Cancel
        }
        Job::Reveal(p) => {
            wdrop_receivers::reveal(&p)?;
            Reply::Cancel
        }
    })
}
