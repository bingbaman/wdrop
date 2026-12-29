// SPDX-License-Identifier: GPL-3.0-only
use crate::Snapshot;
use base64::prelude::*;
use image::{ImageFormat, ImageReader, Limits};
use std::{
    io::Cursor,
    sync::Arc,
    time::{Duration, Instant},
};

fn field(data: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let len = u32::from_be_bytes(data.get(4..8)?.try_into().ok()?) as usize;
    let (value, tail) = data[8..].split_at_checked(len)?;
    Some((&data[..4], value, tail))
}
fn metadata(encoded: &str) -> Option<(String, String, String)> {
    if encoded.len() > 180000 {
        return None;
    }
    let raw = BASE64_STANDARD.decode(encoded).ok()?;
    let (tag, mut data, extra) = field(&raw)?;
    if tag != b"mlit" || !extra.is_empty() {
        return None;
    }
    let (mut title, mut artist, mut album) = (String::new(), String::new(), String::new());
    while !data.is_empty() {
        let (key, value, rest) = field(data)?;
        data = rest;
        if value.len() > 4096 {
            continue;
        }
        let dest = match key {
            b"minm" => &mut title,
            b"asar" => &mut artist,
            b"asal" => &mut album,
            _ => continue,
        };
        *dest = String::from_utf8_lossy(value)
            .chars()
            .filter(|c| !c.is_control())
            .take(180)
            .collect::<String>()
            .trim()
            .into();
    }
    (!title.is_empty() || !artist.is_empty() || !album.is_empty()).then_some((title, artist, album))
}
fn artwork(encoded: &str) -> Option<Vec<u8>> {
    if encoded.len() > 4194304 {
        return None;
    }
    let data = BASE64_STANDARD.decode(encoded).ok()?;
    let format = image::guess_format(&data).ok()?;
    if !matches!(format, ImageFormat::Jpeg | ImageFormat::Png) {
        return None;
    }
    let mut decoder = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    decoder.limits(limits);
    let image = decoder.decode().ok()?;
    if image.width() < 2 || image.height() < 2 {
        return None;
    }
    let mut out = Cursor::new(vec![]);
    let image = if image.width().max(image.height()) > 512 {
        image.thumbnail(512, 512)
    } else {
        image
    };
    image.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}
fn time(seconds: f64) -> String {
    let t = seconds as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}

#[derive(Default)]
pub(crate) struct Track {
    music: Option<Instant>,
    screen: Option<Instant>,
    rate: Option<Instant>,
    pin: Option<Instant>,
    art: Option<Instant>,
    last: Option<Instant>,
}
fn pair(input: &str, limit: u32) -> Option<(u32, u32)> {
    let (a, b) = input.split_once(' ')?;
    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0 && b > 0 && a <= limit && b <= limit).then_some((a, b))
}
impl Track {
    pub fn reset(&mut self, state: &mut Snapshot) {
        *self = Self::default();
        state.title.clear();
        state.artist.clear();
        state.album.clear();
        state.caption.clear();
        state.pin.clear();
        state.cover = None;
        state.position.clear();
        state.seconds = 0.;
        state.duration = 0.;
        state.session = false;
        state.streaming = false;
        state.mirroring = false;
        state.mirror_generation = state.mirror_generation.wrapping_add(1);
        state.video = (0, 0);
        state.source = (0, 0);
        state.decoded = (0, 0);
        state.decoded_fps = 0;
        state.can_control = false;
        state.resolving = false;
        state.can_mute = false;
        state.muted = false;
        state.volume = 0.;
    }
    pub fn handle(&mut self, line: &str, state: &mut Snapshot, now: Instant) {
        match line {
            "HUA_READY" => state.ready = true,
            "HUA_AUDIO" => {
                self.music = Some(now);
                self.pin = None;
                state.session = true;
            }
            "HUA_VIDEO" => {
                if self.screen.is_none() {
                    state.transport_event = "";
                }
                self.screen = Some(now);
                self.pin = None;
                state.pin.clear();
                state.session = true;
            }
            "HUA_END" => self.reset(state),
            _ => {
                if let Some(v) = line
                    .strip_prefix("HUA_SOURCE ")
                    .and_then(|s| pair(s, 16384))
                {
                    state.source = v;
                } else if let Some(v) = line.strip_prefix("HUA_SIZE ").and_then(|s| pair(s, 16384))
                {
                    state.video = v;
                } else if let Some(v) = line
                    .strip_prefix("HUA_DECODED ")
                    .and_then(|s| pair(s, 16384))
                {
                    state.decoded = v;
                    state.decoded_fps = 0;
                    self.rate = None;
                } else if let Some((frames, ms)) =
                    line.strip_prefix("HUA_FRAMES ").and_then(|s| pair(s, 2500))
                    && ms >= 1000
                    && frames <= 600
                    && self.screen.is_some()
                {
                    state.decoded_fps = (frames * 1000 + ms / 2) / ms;
                    self.rate = Some(now);
                } else if let Some(e) = line.strip_prefix("HUA_EVENT ") {
                    state.transport_event = match e {
                        "window" => "window",
                        "video" => "video",
                        "audio" => "audio",
                        "socket" => "socket",
                        "heartbeat" => "heartbeat",
                        "teardown" => "teardown",
                        "reset" => "reset",
                        _ => state.transport_event,
                    };
                } else if let Some(pin) = line.strip_prefix("HUA_PIN ")
                    && pin.len() == 4
                    && pin.bytes().all(|v| v.is_ascii_digit())
                {
                    self.pin = Some(now);
                    state.pin = pin.into();
                } else if let Some(payload) = line.strip_prefix("HUA_META ") {
                    if let Some((title, artist, album)) = metadata(payload) {
                        if !state.title.is_empty()
                            && title != state.title
                            && self
                                .art
                                .is_none_or(|t| now.duration_since(t) > Duration::from_millis(2500))
                        {
                            state.cover = None;
                        }
                        state.caption = [&artist, &album]
                            .into_iter()
                            .filter(|v| !v.is_empty() && **v != title)
                            .map(|v| v.as_str())
                            .take(if artist == album { 1 } else { 2 })
                            .collect::<Vec<_>>()
                            .join("  ·  ");
                        state.title = title;
                        state.artist = artist;
                        state.album = album;
                    }
                } else if let Some(payload) = line.strip_prefix("HUA_ART ") {
                    if let Some(png) = artwork(payload) {
                        state.cover = Some(Arc::new(png));
                        self.art = Some(now);
                    }
                } else if let Some(payload) = line.strip_prefix("HUA_TIME ") {
                    let mut v = payload.split(' ').map(|s| s.parse::<u32>().ok());
                    if let (Some(Some(start)), Some(Some(cur)), Some(Some(end)), None) =
                        (v.next(), v.next(), v.next(), v.next())
                    {
                        let total = end.wrapping_sub(start);
                        let elapsed = cur.wrapping_sub(start);
                        if total == 0 || elapsed > total {
                            state.duration = 0.;
                            state.seconds = 0.;
                        } else {
                            state.duration = total as f64 / 44100.;
                            state.seconds = elapsed as f64 / 44100.;
                            self.last = Some(now);
                        }
                    }
                }
            }
        }
    }
    pub fn tick(&mut self, state: &mut Snapshot, now: Instant) {
        let recent = |t: Option<Instant>, ms| {
            t.is_some_and(|t| now.duration_since(t) < Duration::from_millis(ms))
        };
        if !recent(self.pin, 90000) {
            state.pin.clear();
        }
        if !recent(self.rate, 2200) {
            state.decoded_fps = 0;
        }
        state.streaming = recent(self.music, 3000);
        // iOS pauses video frames on static screens. HUA_END resets the session.
        state.mirroring = state.session && self.screen.is_some();
        if let Some(prev) = self.last
            && state.streaming
            && state.duration > 0.
        {
            state.seconds = (state.seconds + now.duration_since(prev).as_secs_f64().min(1.5))
                .min(state.duration);
        }
        self.last = Some(now);
        state.position = if state.duration > 0. {
            format!("{} / {}", time(state.seconds), time(state.duration))
        } else {
            String::new()
        };
        state.play = if !state.enabled {
            "已关闭"
        } else if !state.ready {
            "正在启动"
        } else if state.mirroring {
            "正在镜像"
        } else if state.streaming {
            "正在接收音频"
        } else if !state.pin.is_empty() {
            "等待配对"
        } else if state.session {
            "音频已暂停"
        } else {
            "等待连接"
        }
        .into();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn dmap(name: &[u8], data: &[u8]) -> Vec<u8> {
        [name, &(data.len() as u32).to_be_bytes(), data].concat()
    }
    #[test]
    fn decoded_frames_independent_of_negotiation_and_window() {
        let mut tr = Track::default();
        let mut s = Snapshot::default();
        let now = Instant::now();
        for line in [
            "HUA_SIZE 992 2160",
            "HUA_SOURCE 3840 2160",
            "HUA_VIDEO",
            "HUA_DECODED 994 2160",
            "HUA_FRAMES 60 1010",
            "HUA_DECODED 0 300",
            "HUA_SIZE 65535 900",
            "HUA_FRAMES 999 0",
            "HUA_EVENT unrelated",
        ] {
            tr.handle(line, &mut s, now);
        }
        tr.tick(&mut s, now);
        assert_eq!(
            (
                s.source,
                s.video,
                s.decoded,
                s.decoded_fps,
                s.transport_event
            ),
            ((3840, 2160), (992, 2160), (994, 2160), 59, "")
        );
        tr.tick(&mut s, now + Duration::from_secs(3));
        assert!(s.mirroring && s.decoded_fps == 0);
        tr.handle("HUA_EVENT teardown", &mut s, now);
        tr.handle("HUA_END", &mut s, now);
        assert_eq!(
            (s.decoded, s.video, s.source, s.transport_event),
            ((0, 0), (0, 0), (0, 0), "teardown")
        );
        tr.handle("HUA_VIDEO", &mut s, now);
        assert_eq!(s.mirror_generation, 1);
        assert!(s.transport_event.is_empty());
    }
    #[test]
    fn video_only_starts_session_clears_pin_and_ends_without_audio() {
        let mut track = Track::default();
        let mut s = Snapshot {
            enabled: true,
            ..Default::default()
        };
        let now = Instant::now();
        track.handle("HUA_READY", &mut s, now);
        track.handle("HUA_PIN 0219", &mut s, now);
        track.tick(&mut s, now);
        assert_eq!(s.pin, "0219");
        assert!(!s.session && !s.mirroring);

        track.handle("HUA_VIDEO", &mut s, now);
        assert!(s.session && s.pin.is_empty());
        track.tick(&mut s, now);
        assert!(s.session && s.mirroring && !s.streaming);
        assert!(s.pin.is_empty());
        assert_eq!(s.play, "正在镜像");

        track.tick(&mut s, now + Duration::from_secs(90));
        assert!(s.session && s.mirroring && !s.streaming);
        assert_eq!(s.play, "正在镜像");
        let end = now + Duration::from_secs(91);
        track.handle("HUA_END", &mut s, end);
        assert!(!s.session && !s.mirroring && !s.can_control);
        track.tick(&mut s, end);
        assert!(!s.session && !s.mirroring && !s.streaming && s.pin.is_empty());
        assert_eq!(s.play, "等待连接");
    }
    #[test]
    fn media_metadata_covers_and_reset() {
        let mut track = Track::default();
        let mut s = Snapshot {
            enabled: true,
            ..Default::default()
        };
        let now = Instant::now();
        let tags = [
            dmap(b"minm", " 雨夜\n".as_bytes()),
            dmap(b"asar", b"Artist"),
            dmap(b"asal", b"Artist"),
        ]
        .concat();
        let meta = format!("HUA_META {}", BASE64_STANDARD.encode(dmap(b"mlit", &tags)));
        for row in [
            "HUA_READY",
            "HUA_PIN 0219",
            "HUA_AUDIO",
            &meta,
            "HUA_TIME 100 5292100 26460100",
        ] {
            track.handle(row, &mut s, now);
        }
        let mut img = Cursor::new(vec![]);
        image::DynamicImage::new_rgb8(650, 30)
            .write_to(&mut img, ImageFormat::Png)
            .unwrap();
        track.handle(
            &format!("HUA_ART {}", BASE64_STANDARD.encode(img.into_inner())),
            &mut s,
            now,
        );
        track.tick(&mut s, now);
        assert!(s.pin.is_empty() && s.session && s.streaming);
        assert_eq!(s.title, "雨夜");
        assert_eq!(s.caption, "Artist");
        assert_eq!(s.position, "02:00 / 10:00");
        assert_eq!(
            image::load_from_memory(s.cover.as_ref().unwrap())
                .unwrap()
                .width(),
            512
        );
        track.tick(&mut s, now + Duration::from_secs(4));
        assert_eq!(s.play, "音频已暂停");
        track.handle("HUA_END", &mut s, now);
        assert!(s.title.is_empty() && s.cover.is_none() && !s.session);
    }
    #[test]
    fn reject_corrupt_dmap_and_invalid_frames() {
        assert!(
            metadata(&BASE64_STANDARD.encode(dmap(b"mlit", b"minm\xff\xff\xff\xff"))).is_none()
        );
        assert!(artwork("AQAB").is_none());
        let mut track = Track::default();
        let mut s = Snapshot::default();
        let now = Instant::now();
        track.handle("HUA_PIN 12a4", &mut s, now);
        assert!(s.pin.is_empty());
        track.handle("HUA_TIME 4294967295 44099 88199", &mut s, now);
        assert_eq!(s.seconds, 1.);
        assert_eq!(s.duration, 2.);
        track.handle("HUA_TIME 0 3 1", &mut s, now);
        assert_eq!(s.duration, 0.);
    }
}
