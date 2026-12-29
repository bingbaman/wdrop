// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    config,
    i18n::{self, Language, t as tr},
    model::{Action, Model, Page},
};
use gpui::{
    Context, Div, ExternalPaths, FontWeight, Hsla, MouseButton, SharedString, Window, div, img,
    prelude::*, px, relative, rgb, rgba,
};
use std::{cell::RefCell, rc::Rc, sync::mpsc::Sender};
pub struct View {
    pub state: Rc<RefCell<Model>>,
    pub tx: Sender<Action>,
    pub page: Page,
}

struct Skin<'a> {
    m: &'a Model,
    tx: Sender<Action>,
    id: std::cell::Cell<usize>,
    bg: Hsla,
    card: Hsla,
    fg: Hsla,
    sub: Hsla,
    soft: Hsla,
    stroke: Hsla,
    accent: Hsla,
    active_text: Hsla,
}
fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col().min_w_0()
}
fn center() -> Div {
    row().justify_center()
}
fn spacer() -> Div {
    div().flex_1()
}
fn label(s: impl Into<SharedString>, sz: f32) -> Div {
    div()
        .min_w_0()
        .text_size(px(sz))
        .line_height(px((sz * 1.5).round()))
        .truncate()
        .child(s.into())
}
fn bold(s: impl Into<SharedString>, sz: f32) -> Div {
    label(s, sz).font_weight(FontWeight::SEMIBOLD)
}
fn icon(c: char, sz: f32) -> Div {
    center()
        .flex_none()
        .size(px(sz + 3.))
        .font_family("Segoe Fluent Icons")
        .text_size(px(sz))
        .line_height(px(sz + 2.))
        .child(c.to_string())
}
fn switch(on: bool, fg: Hsla, ink: Hsla, off: Hsla) -> Div {
    row()
        .w(px(38.))
        .h(px(22.))
        .px(px(3.))
        .rounded_full()
        .bg(if on { fg } else { off })
        .when(on, |v| v.justify_end())
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .bg(if on { ink } else { rgb(0xffffff).into() })
                .shadow_sm(),
        )
}
impl<'a> Skin<'a> {
    fn new(m: &'a Model, tx: Sender<Action>) -> Self {
        let pick = |a, b| {
            if m.glass() {
                rgba(b).into()
            } else {
                rgba(a).into()
            }
        };
        Self {
            m,
            tx,
            id: 0.into(),
            bg: pick(0xfcfcfdff, 0x151522a6),
            card: pick(0xffffffff, 0xffffff16),
            fg: pick(0x19191dff, 0xfafaffff),
            sub: pick(0x70717cff, 0xe6e7f1ee),
            soft: pick(0xf0f0f3ff, 0xffffff1d),
            stroke: pick(0xe7e7ecff, 0xffffff2b),
            accent: pick(0x1b1b1eff, 0xf8f8fbff),
            active_text: pick(0xffffffff, 0x23212aff),
        }
    }
    fn click(&self, b: Div, a: Action) -> Div {
        let n = self.id.get();
        self.id.set(n + 1);
        let tx = self.tx.clone();
        // Window drag is the background. Interactive children must mask that
        // hitbox. History rows leave wheel events with the list viewport.
        let in_list = matches!(a, Action::Reveal(..) | Action::Copy(..));
        div().flex_none().child(
            b.id(("ctl", n))
                .when(!in_list, |b| b.occlude())
                .cursor_pointer()
                .hover(|s| s.opacity(0.77))
                .active(|s| s.opacity(0.56))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, _| {
                    let _ = tx.send(a.clone());
                }),
        )
    }
    fn ico(&self, c: char, a: Action) -> Div {
        self.click(center().rounded_full().size(px(28.)).child(icon(c, 15.)), a)
    }
    fn btn(&self, s: &str, a: Action, yes: bool) -> Div {
        self.click(
            center()
                .h(px(31.))
                .px(px(if i18n::english() { 10. } else { 13. }))
                .rounded(px(10.))
                .bg(if yes { self.accent } else { self.soft })
                .text_color(if yes { self.active_text } else { self.fg })
                .child(bold(s.to_owned(), 13.)),
            a,
        )
    }
    fn toggle(&self, on: bool, a: Action) -> Div {
        self.click(
            switch(
                on,
                self.accent,
                self.active_text,
                if self.m.glass() {
                    rgba(0xffffff44).into()
                } else {
                    rgb(0xc9c9d0).into()
                },
            ),
            a,
        )
    }
    fn cat(&self, on: bool, n: f32) -> impl IntoElement + use<> {
        img(self.m.cat(on)).size(px(n)).flex_none()
    }
    fn group(&self) -> Div {
        col()
            .w_full()
            .flex_none()
            .gap(px(11.))
            .p(px(15.))
            .rounded(px(18.))
            .border_1()
            .border_color(self.stroke)
            .bg(self.card)
    }
    fn minor(&self, s: impl Into<SharedString>) -> Div {
        label(s, 12.).text_color(self.sub)
    }
    fn line(&self, c: char, title: &str, sub: &str, control: Div) -> Div {
        row()
            .gap(px(11.))
            .w_full()
            .child(
                center()
                    .size(px(37.))
                    .rounded(px(12.))
                    .bg(self.soft)
                    .child(icon(c, 19.)),
            )
            .child(
                col()
                    .flex_1()
                    .child(bold(title.to_string(), 15.))
                    .child(self.minor(sub.to_string())),
            )
            .child(control)
    }
    fn setting(&self, title: &str, a: Div) -> Div {
        row()
            .w_full()
            .justify_between()
            .child(label(title.to_owned(), 13.))
            .child(a)
    }
    fn nav(&self) -> Div {
        let mut bar = row()
            .w_full()
            .h(px(42.))
            .flex_none()
            .p(px(3.))
            .gap(px(2.))
            .bg(self.soft)
            .rounded(px(14.));
        for (i, (c, s)) in [
            ('\u{e7f4}', tr("隔空播放")),
            ('\u{e72d}', tr("隔空投送")),
            ('\u{e77f}', tr("共享剪贴板")),
        ]
        .into_iter()
        .enumerate()
        {
            let active = i == self.m.tab as usize;
            let control = self.click(
                center()
                    .w(px(121.))
                    .h(px(36.))
                    .rounded(px(11.))
                    .gap(px(6.))
                    .text_color(if active { self.active_text } else { self.sub })
                    .when(active, |v| v.bg(self.accent))
                    .child(icon(c, 15.))
                    .child(bold(s, 13.)),
                Action::Tab(i as u8),
            );
            bar = bar.child(control)
        }
        bar
    }
    fn detail(&self, text: &str) -> Div {
        div()
            .text_color(self.sub)
            .text_size(px(12.))
            .line_height(px(19.))
            .child(text.to_string())
    }
    fn setup(&self) -> Div {
        use Action::*;
        let m = self.m;
        let mut items=col().gap(px(10.)).child(self.group()
 .child(self.line('\u{e7f4}',tr("隔空播放"),if m.prefs.paired_setup{tr("已配置 · 可重新核对权限")}else{tr("准备接收器与专用网防火墙")},self.btn(if m.prefs.paired_setup{tr("重新检查")}else{tr("配置并接收")},Prepare,true)))
 .child(self.detail(tr("使用 iPhone 控制中心选择 wdrop。首次将核验媒体库，按需安装 Bonjour，并为当前专用网络申请本地子网访问权限。"))))
 .child(self.group()
 .child(self.line('\u{e72d}',tr("隔空投送"),tr("NekoDrop · 驱动与网卡"),if m.snap.drop_installed{self.btn(tr("已安装"),OpenDrop,false)}else{self.btn(tr("安装组件"),InstallDrop,false)}))
 .child(self.detail(tr("需要受支持的网卡。首次安装会要求系统确认驱动和证书，接管网卡时 Wi-Fi 可能短暂中断。"))));
        let mut share=self.group().child(self.line('\u{e77f}',tr("共享剪贴板"),if m.linked{tr("沿用 Mac 配对")}else{tr("通过 Mac 中转到 iPhone")},self.btn(if m.linked{tr("核对并开启")}else{tr("搜索 Mac")},Pair,false)))
 .child(self.detail(tr("请在同一专用以太网的 Mac 上启动 CrossPaste。选中设备后输入六位码，确认同步后两端会保留历史。")));
        for c in &m.candidates {
            share = share
                .child(self.setting(&c.name, self.btn(tr("确认设备"), Select(c.clone()), true)))
        }
        if !m.candidates.is_empty() {
            share = share.child(self.btn(tr("取消配对"), CancelPair, false))
        }
        items = items.child(share).child(
            self.group()
                .child(self.setting(tr("登录时启动并接替旧版入口"), self.toggle(m.login, Login))),
        );
        items
    }
    fn tray_binding(&self) -> Div {
        let mut choices = row().w_full().justify_between();
        for (key, name, width) in [
            (
                "receive",
                tr("隔空播放"),
                if i18n::english() { 76. } else { 89. },
            ),
            ("player", tr("播放器"), 75.),
            ("mute", tr("静音"), 58.),
            ("drop", tr("隔空投送"), 89.),
            (
                "clip",
                tr("剪贴板"),
                if i18n::english() { 88. } else { 75. },
            ),
        ] {
            let selected = self.m.prefs.target == key;
            let item = center()
                .w(px(width))
                .h(px(32.))
                .rounded(px(10.))
                .bg(if selected { self.accent } else { self.soft })
                .text_color(if selected { self.active_text } else { self.fg })
                .child(bold(name, 13.));
            choices = choices.child(self.click(item, Action::Binding(key)));
        }
        self.group()
            .child(
                row()
                    .gap(px(8.))
                    .child(self.cat(self.m.on(), 22.))
                    .child(bold(tr("托盘左键"), 15.))
                    .child(spacer())
                    .child(self.minor(tr("悬停查看面板 · 右键打开设置"))),
            )
            .child(choices)
            .child(
                row()
                    .gap(px(7.))
                    .text_color(self.sub)
                    .child(icon('\u{e962}', 14.))
                    .child(self.detail(tr(self.m.binding_hint())).flex_1().min_w_0()),
            )
    }
    fn settings(&self) -> Div {
        use Action::*;
        let m = self.m;
        let s = &m.snap;
        let hd = row()
            .h(px(32.))
            .flex_none()
            .gap(px(8.))
            .child(
                row()
                    .gap(px(8.))
                    .h(px(32.))
                    .child(
                        center()
                            .size(px(29.))
                            .rounded(px(10.))
                            .bg(self.accent)
                            .child(self.cat(!m.glass(), 23.)),
                    )
                    .child(bold("wdrop", 17.)),
            )
            .child(spacer())
            .child(self.ico('\u{e711}', Close(Page::Settings)));
        let header = row()
            .w_full()
            .flex_none()
            .justify_between()
            .child(row().flex_1().child(bold(
                if m.setup {
                    tr("安装与配对")
                } else if m.prefs_view {
                    tr("偏好设置")
                } else {
                    tr("连接设置")
                },
                24.,
            )))
            .child(if m.prefs_view {
                self.btn(tr("返回设置"), Preferences, false)
            } else if m.setup {
                self.btn(tr("返回设置"), Setup, false)
            } else {
                row()
                    .gap(px(7.))
                    .child(self.btn(tr("偏好设置"), Preferences, false))
                    .child(self.btn(tr("安装与配对"), Setup, false))
            });
        let mut body = col().gap(px(10.)).pb(px(6.));
        if m.setup {
            body = self.setup()
        } else {
            let mut play = self
                .group()
                .child(self.line(
                    '\u{e7f4}',
                    tr("隔空播放"),
                    &if s.mirroring && s.decoded.0 > 0 {
                        if crate::i18n::english() {
                            format!("Mirroring  ·  {} × {} px", s.decoded.0, s.decoded.1)
                        } else {
                            format!("镜像中  ·  {} × {} 像素", s.decoded.0, s.decoded.1)
                        }
                    } else {
                        format!("{}  ·  {}", m.prefs.name, tr(&s.play))
                    },
                    self.toggle(s.enabled, Play),
                ))
                .child(
                    row()
                        .gap(px(7.))
                        .child(self.btn(tr("音频与镜像"), Mode(0), m.prefs.mode == 0))
                        .child(self.btn(tr("仅音频"), Mode(1), m.prefs.mode == 1))
                        .child(spacer())
                        .child(self.btn(tr("改名"), Rename, false))
                        .child(self.btn(tr("播放器"), Player, false)),
                );
            if !s.pin.is_empty() {
                play = play.child(
                    row()
                        .gap(px(14.))
                        .child(bold(tr("配对码"), 14.))
                        .child(bold(s.pin.clone(), 23.)),
                )
            }
            if m.prefs.mode == 0 && m.prefs.experimental_iphone_control {
                let active = m.control.is_some();
                let button = if active {
                    self.btn(tr("停止控制"), ControlHere, false)
                } else if s.mirroring {
                    self.btn(tr("开始测试"), ControlHere, false)
                } else {
                    self.minor(tr("等待镜像"))
                };
                play = play.child(div().h(px(1.)).bg(self.stroke)).child(
                    row()
                        .gap(px(9.))
                        .child(icon('\u{e962}', 16.))
                        .child(bold(tr("iPhone 反控 · 实验版"), 14.))
                        .child(spacer())
                        .child(button),
                );
                if !active && s.mirroring {
                    play = play.child(
                        self.setting(
                            tr("指针定位"),
                            row()
                                .gap(px(5.))
                                .child(self.btn(
                                    tr("相对移动"),
                                    PointerMode(false),
                                    !m.prefs.absolute_pointer,
                                ))
                                .child(self.btn(
                                    tr("直接点选"),
                                    PointerMode(true),
                                    m.prefs.absolute_pointer,
                                )),
                        ),
                    );
                }
                if let Some(p) = &m.pending {
                    play = play.child(
                        col()
                            .gap(px(7.))
                            .p(px(11.))
                            .bg(self.soft)
                            .rounded(px(14.))
                            .child(self.minor(tr("键盘和鼠标已连接，请核对设备")))
                            .child(
                                row()
                                    .gap(px(8.))
                                    .child(bold(p.clone(), 14.).flex_1())
                                    .child(self.btn(
                                        tr("允许并开始控制"),
                                        Approve(p.clone()),
                                        true,
                                    )),
                            ),
                    );
                } else if active {
                    let hint = if m.ctrl_msg.starts_with("已广播") {
                        let pc =
                            std::env::var("COMPUTERNAME").unwrap_or_else(|_| tr("此电脑").into());
                        if crate::i18n::english() {
                            format!(
                                "Choose {pc} in Settings → Bluetooth on iPhone. Already paired? Wait for it to reconnect."
                            )
                        } else {
                            format!("在 iPhone 的「设置 → 蓝牙」选择 {pc}。已配对可等候自动连接。")
                        }
                    } else if m.ctrl_msg.starts_with("已确认") {
                        tr("切回镜像画面继续。控制中按 F9 停止。").into()
                    } else {
                        i18n::message(&m.ctrl_msg)
                    };
                    let mode = if m.prefs.absolute_pointer {
                        tr("直接点选")
                    } else {
                        tr("相对移动")
                    };
                    play = play.child(self.detail(&format!("{mode}  ·  {hint}")));
                    if m.prefs.absolute_pointer
                        && let Some(c) = m.control.as_ref()
                        && c.approved()
                    {
                        let on = c.follows_pointer();
                        play = play
                            .child(
                                self.setting(tr("手机圆点跟随鼠标"), self.toggle(on, ToggleHover)),
                            )
                            .child(self.detail(if on {
                                tr("仅本次开启。若移动鼠标会拖动页面，请关闭。")
                            } else {
                                tr("移动时只显示电脑准星。点击、按住拖动或滚动时操作手机。")
                            }));
                    }
                } else if s.mirroring {
                    play=play.child(self.detail(if m.prefs.absolute_pointer {
                        tr("请开启辅助触控。默认用电脑准星点选，切换定位方式可能需要重新配对。")
                    }else{tr("首次使用请开启 iPhone 辅助触控。蓝牙可被发现 3 分钟，确认设备后自动进入控制。")}))
                } else {
                    play = play.child(self.detail(&if crate::i18n::english() {
                        format!(
                            "In Control Center, open Screen Mirroring and select {}.",
                            m.prefs.name
                        )
                    } else {
                        format!("从 iPhone 控制中心的「屏幕镜像」选择 {}。", m.prefs.name)
                    }))
                }
            } else if m.prefs.mode == 0 {
                if !s.mirroring {
                    play = play.child(self.detail(&if crate::i18n::english() {
                        format!(
                            "Open Screen Mirroring in Control Center and select {}.",
                            m.prefs.name
                        )
                    } else {
                        format!(
                            "在 iPhone 控制中心打开「屏幕镜像」，选择 {}。",
                            m.prefs.name
                        )
                    }));
                }
            } else {
                play = play.child(self.detail(tr("纯音频模式无配对码，仅在可信网络使用。")))
            }
            let mut drop = self.group().child(self.line(
                '\u{e72d}',
                tr("隔空投送"),
                tr(&s.drop_status),
                self.toggle(s.drop_enabled, ToggleDrop),
            ));
            let tx = self.tx.clone();
            drop = drop.child(
                row()
                    .gap(px(7.))
                    .child(self.btn(tr("选择文件"), Send(vec![]), false))
                    .child(self.btn(tr("打开 NekoDrop"), OpenDrop, false))
                    .child(spacer())
                    .child(self.minor(tr("或拖入文件")))
                    .id("send-files")
                    .on_drop(move |files: &ExternalPaths, _, _| {
                        let _ = tx.send(Send(files.paths().to_vec()));
                    }),
            );
            let share = self.group().child(self.line(
                '\u{e77f}',
                tr("共享剪贴板"),
                &i18n::message(&m.clip.message),
                self.toggle(m.clip.running, Share),
            ));
            let lang = m.prefs.language;
            let more = self
                .group()
                .child(
                    self.setting(
                        tr("语言"),
                        row()
                            .gap(px(5.))
                            .child(self.btn(
                                tr("跟随系统"),
                                SetLanguage(Language::System),
                                lang == Language::System,
                            ))
                            .child(self.btn(
                                "简体中文",
                                SetLanguage(Language::Zh),
                                lang == Language::Zh,
                            ))
                            .child(self.btn(
                                "English",
                                SetLanguage(Language::En),
                                lang == Language::En,
                            )),
                    ),
                )
                .child(
                    self.setting(
                        tr("外观"),
                        row()
                            .gap(px(5.))
                            .child(self.btn(tr("黑白"), Style(0), !m.glass()))
                            .child(self.btn(tr("液态玻璃"), Style(2), m.glass())),
                    ),
                )
                .child(self.setting(tr("在桌面显示猫猫开关"), self.toggle(m.prefs.strip, Strip)))
                .child(self.setting(
                    tr("播放时自动显示悬浮播放器"),
                    self.toggle(m.prefs.show_player, Auto),
                ))
                .child(self.setting(tr("登录时启动"), self.toggle(m.login, Login)));
            body = if m.prefs_view {
                let enabled = m.prefs.experimental_iphone_control;
                let experiment = self
                    .group()
                    .child(bold(tr("实验性功能"), 14.))
                    .child(self.line(
                        '\u{e962}',
                        tr("iPhone 键鼠反控"),
                        tr("实验版 · 暂不推荐"),
                        self.toggle(enabled, ControlExperiment(!enabled)),
                    ))
                    .child(self.detail(if enabled {
                        tr("镜像时可在连接设置中测试。关闭此项会立即停止反控。")
                    } else {
                        tr("指针可能偏移或误拖动页面。正常投屏无需开启。")
                    }));
                body.child(self.tray_binding())
                    .child(more)
                    .child(experiment)
            } else {
                body.child(play).child(drop).child(share)
            }
        }
        let status = if !m.busy.is_empty() {
            &m.busy
        } else if !m.note.is_empty() {
            &m.note
        } else {
            &s.warning
        };
        let info = if status.is_empty() {
            row()
                .h(px(32.))
                .child(
                    self.minor(
                        s.network
                            .as_ref()
                            .map(|n| format!("{}  ·  {}", n.name, n.ip))
                            .unwrap_or(tr("关闭窗口后继续在托盘运行").to_string()),
                    ),
                )
                .child(spacer())
                .child(self.btn(tr("退出"), Quit, false))
        } else {
            row()
                .gap(px(9.))
                .child(div().flex_1().child(self.detail(&i18n::message(status))))
                .child(self.ico('\u{e711}', Dismiss))
        };
        col()
            .size_full()
            .px(px(20.))
            .py(px(15.))
            .gap(px(12.))
            .child(hd)
            .child(header)
            .child(
                div()
                    .id(if m.setup {
                        "wizard"
                    } else if m.prefs_view {
                        "appearance"
                    } else {
                        "prefs"
                    })
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(info.flex_none())
    }
    fn progress(&self) -> Div {
        let m = self.m;
        let s = &m.snap;
        let t = if s.duration > 0. {
            (s.seconds / s.duration).clamp(0., 1.)
        } else {
            0.
        };
        col()
            .w_full()
            .gap(px(4.))
            .child(
                div()
                    .rounded_full()
                    .h(px(4.))
                    .w_full()
                    .bg(self.stroke)
                    .child(
                        div()
                            .rounded_full()
                            .h_full()
                            .bg(self.accent)
                            .w(relative(t as f32)),
                    ),
            )
            .child(
                row()
                    .justify_between()
                    .child(self.minor(if s.session && s.duration > 0. {
                        s.position.clone()
                    } else if s.mirroring {
                        tr("屏幕镜像").into()
                    } else {
                        tr(&s.play).to_owned()
                    }))
                    .child(self.minor(if s.can_control {
                        "iPhone"
                    } else if s.resolving {
                        tr("正在连接遥控")
                    } else {
                        ""
                    })),
            )
    }
    fn transport(&self) -> Div {
        use Action::*;
        let m = self.m;
        let s = &m.snap;
        let play = if s.session && s.streaming {
            '\u{e769}'
        } else {
            '\u{e768}'
        };
        let go = |a| if s.enabled { a } else { Play };
        row()
            .w_full()
            .justify_between()
            .child(self.ico('\u{e713}', Settings))
            .child(
                row()
                    .gap(px(15.))
                    .child(self.ico('\u{e892}', go(Prev)))
                    .child(
                        self.click(
                            center()
                                .size(px(44.))
                                .rounded_full()
                                .bg(self.accent)
                                .text_color(self.active_text)
                                .child(icon(play, 19.)),
                            go(Pause),
                        ),
                    )
                    .child(self.ico('\u{e893}', go(Next))),
            )
            .child(self.ico('\u{e71a}', Stop))
    }
    fn volume(&self) -> Div {
        let s = &self.m.snap;
        let mut dots = row().gap(px(2.));
        for i in 0..24 {
            let tx = self.tx.clone();
            dots = dots.child(
                self.click(
                    center()
                        .w(px(9.))
                        .h(px(23.))
                        .on_mouse_move(move |event, _, _| {
                            if event.dragging() {
                                let _ = tx.send(Action::Volume((i + 1) as f32 / 24.));
                            }
                        })
                        .child(div().h(px(5.)).w_full().rounded_full().bg(
                            if !s.muted && s.volume * 24. > i as f32 {
                                self.accent
                            } else {
                                self.stroke
                            },
                        )),
                    Action::Volume((i + 1) as f32 / 24.),
                ),
            )
        }
        row()
            .w_full()
            .justify_between()
            .child(self.ico(if s.muted { '\u{e74f}' } else { '\u{e767}' }, Action::Mute))
            .child(dots)
            .child(self.minor(if s.can_mute {
                format!("{}%", (s.volume * 100.).round() as u32)
            } else {
                "—".into()
            }))
    }
    fn player(&self, hover: bool) -> Div {
        use Action::*;
        let m = self.m;
        let s = &m.snap;
        let compact = !hover && m.compact;
        let head = if hover {
            row()
                .gap(px(8.))
                .child(bold(tr("隔空播放"), 15.))
                .child(self.minor(tr(&s.play).to_owned()))
                .child(spacer())
                .child(self.ico('\u{e8a7}', Player))
                .child(self.toggle(s.enabled, Play))
        } else {
            row()
                .gap(px(6.))
                .child(
                    row()
                        .h(px(28.))
                        .gap(px(6.))
                        .child(self.cat(s.enabled, 25.))
                        .child(bold("wdrop", 14.)),
                )
                .child(self.toggle(s.enabled, Play))
                .child(spacer())
                .child(self.pin_button(m.pin_top, Pin))
                .child(self.ico(if compact { '\u{e740}' } else { '\u{e73f}' }, Compact))
                .child(self.ico('\u{e711}', Close(Page::Player)))
        };
        let n = if hover { 70. } else { 56. };
        let art = if let Some(v) = m.cover.as_ref() {
            center()
                .size(px(n))
                .rounded(px(13.))
                .overflow_hidden()
                .child(
                    img(v.clone())
                        .size_full()
                        .object_fit(gpui::ObjectFit::Cover),
                )
        } else {
            center()
                .size(px(n))
                .rounded(px(14.))
                .bg(self.accent)
                .child(self.cat(!m.glass(), n * 0.62))
        };
        let title = if !s.title.is_empty() {
            s.title.clone()
        } else if s.mirroring {
            tr("iPhone 屏幕镜像").into()
        } else if s.session {
            tr("来自 iPhone 的音频").into()
        } else if s.enabled {
            tr("等待播放").into()
        } else {
            tr("隔空播放已关闭").into()
        };
        let sub = if !s.caption.is_empty() {
            s.caption.clone()
        } else if !s.artist.is_empty() {
            s.artist.clone()
        } else if s.enabled {
            if crate::i18n::english() {
                format!("Choose {} in Control Center", m.prefs.name)
            } else {
                format!("从控制中心选择 {}", m.prefs.name)
            }
        } else {
            tr("打开接收，连接你的 iPhone").into()
        };
        let album = row().gap(px(13.)).child(art.flex_none()).child(
            col()
                .flex_1()
                .gap(px(2.))
                .child(bold(title, if hover { 19. } else { 17. }))
                .child(label(sub, 13.).text_color(self.sub)),
        );
        let mut body = col().size_full().justify_between().child(head);
        if !compact {
            body = body.child(album)
        } else {
            body = body.child(bold(
                if s.title.is_empty() {
                    tr(&s.play).to_owned()
                } else {
                    s.title.clone()
                },
                14.,
            ))
        }
        if !compact {
            body = body.child(self.progress())
        }
        body = body.child(self.transport()).child(self.volume());
        body
    }

    fn blank(&self, title: &str, detail: &str) -> Div {
        col()
            .flex_1()
            .justify_center()
            .items_center()
            .gap(px(6.))
            .child(
                center()
                    .size(px(56.))
                    .rounded(px(18.))
                    .bg(self.accent)
                    .child(self.cat(!self.m.glass(), 37.)),
            )
            .child(bold(title.to_owned(), 16.))
            .child(self.minor(detail.to_owned()))
    }
    fn drop_page(&self) -> Div {
        use Action::*;
        let s = &self.m.snap;
        let mut pane = col().size_full().gap(px(12.)).child(
            row()
                .gap(px(8.))
                .child(bold(tr("最近收到"), 15.))
                .child(self.minor(tr(&s.drop_status).to_owned()))
                .child(spacer())
                .child(self.toggle(s.drop_enabled, ToggleDrop)),
        );
        if s.inbox.items.is_empty() {
            pane = pane.child(self.blank(
                tr("还没有收到文件"),
                if s.inbox.error.is_empty() {
                    tr("从 iPhone 隔空投送的文件会显示在这里")
                } else {
                    tr(&s.inbox.error)
                },
            ))
        } else {
            let mut list = col().gap(px(6.));
            for item in &s.inbox.items {
                list = list.child(
                    self.click(
                        row()
                            .w(px(367.))
                            .gap(px(10.))
                            .rounded(px(12.))
                            .bg(self.soft)
                            .p(px(10.))
                            .child(icon('\u{e8a5}', 19.))
                            .child(col().flex_1().child(bold(item.title.clone(), 14.)).child(
                                self.minor(if i18n::english() {
                                    item.detail.replacen("文件  ·  ", "File  ·  ", 1)
                                } else {
                                    item.detail.clone()
                                }),
                            ))
                            .child(icon('\u{e8da}', 14.)),
                        Reveal(item.path.clone()),
                    ),
                )
            }
            pane = pane.child(
                div()
                    .id("inbox")
                    .occlude()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
        }
        let tx = self.tx.clone();
        pane.child(
            row()
                .justify_between()
                .child(self.btn(tr("打开 NekoDrop"), OpenDrop, false))
                .child(self.btn(tr("选择文件"), Send(vec![]), false))
                .child(self.btn(tr("收件文件夹"), Reveal(s.inbox.folder.clone()), true)),
        )
        .child(
            div()
                .id("send-drop")
                .h(px(0.))
                .on_drop(move |f: &ExternalPaths, _, _| {
                    let _ = tx.send(Send(f.paths().to_vec()));
                }),
        )
    }
    fn shelf(&self) -> Div {
        use Action::*;
        let m = self.m;
        let mut pane = col().size_full().gap(px(9.)).child(
            row()
                .gap(px(8.))
                .child(bold(tr("共享剪贴板"), 15.))
                .child(self.minor(i18n::message(&m.clip.message)))
                .child(spacer())
                .child(self.toggle(m.clip.running, Share)),
        );
        if !m.clip.running {
            return pane
                .child(self.blank(
                    if m.linked {
                        tr("共享已关闭")
                    } else {
                        tr("连接你的 Mac")
                    },
                    tr("开启共享后，可查看并重新复制最近的内容"),
                ))
                .child(self.btn(
                    if m.linked {
                        tr("开启共享")
                    } else {
                        tr("安装与配对")
                    },
                    if m.linked { Share } else { OpenSetup },
                    true,
                ));
        }
        let mut tags = row().gap(px(4.));
        for (k, v) in [
            ("", tr("全部")),
            ("text", tr("文本")),
            ("image", tr("图片")),
            ("link", tr("链接")),
            ("file", tr("文件")),
        ] {
            tags = tags.child(self.btn(v, Filter(k.into()), m.filter == k))
        }
        tags = tags.child(spacer()).child(self.ico('\u{e721}', Search));
        pane = pane.child(tags);
        if !m.query.is_empty() {
            pane = pane.child(self.minor(if crate::i18n::english() {
                format!("Search  {}", m.query)
            } else {
                format!("搜索  {}", m.query)
            }))
        }
        let q = m.query.to_lowercase();
        let mut list = col().gap(px(7.));
        let mut count = 0;
        for clip in m.history.iter().filter(|c| {
            (m.filter.is_empty() || c.kind == m.filter)
                && (q.is_empty()
                    || c.message.to_lowercase().contains(&q)
                    || c.label.to_lowercase().contains(&q))
        }) {
            count += 1;
            let age = (config::stamp() / 1_000_000_000) as i64 - clip.created / 1000;
            let time = if age < 60 {
                tr("刚刚").into()
            } else if age < 3600 {
                if crate::i18n::english() {
                    format!("{}m ago", age / 60)
                } else {
                    format!("{} 分钟前", age / 60)
                }
            } else if age < 86400 {
                if crate::i18n::english() {
                    format!("{}h ago", age / 3600)
                } else {
                    format!("{} 小时前", age / 3600)
                }
            } else {
                if crate::i18n::english() {
                    format!("{}d ago", age / 86400)
                } else {
                    format!("{} 天前", age / 86400)
                }
            };
            let glyph = match clip.kind.as_str() {
                "image" => '\u{eb9f}',
                "file" => '\u{e8a5}',
                "link" => '\u{e71b}',
                _ => '\u{e8d2}',
            };
            let mut card = col()
                .p(px(10.))
                .rounded(px(12.))
                .bg(self.soft)
                .w(px(367.))
                .gap(px(5.))
                .child(
                    row()
                        .gap(px(6.))
                        .text_color(self.sub)
                        .child(icon(glyph, 12.))
                        .child(self.minor(i18n::clip_label(&clip.label)))
                        .child(spacer())
                        .child(self.minor(time))
                        .child(icon('\u{e8c8}', 13.)),
                );
            if let Some(img_src) = m.thumbs.get(&clip.id) {
                card = card.child(
                    img(img_src.clone())
                        .w_full()
                        .h(px(79.))
                        .object_fit(gpui::ObjectFit::Contain),
                )
            } else {
                card = card.child(label(clip.message.replace(['\r', '\n'], " "), 14.))
            }
            list = list.child(self.click(card, Copy(clip.id, clip.kind.clone())))
        }
        if count == 0 {
            return pane.child(self.blank(
                tr("暂无内容"),
                tr("复制后会在这里显示，点选条目即可再次复制"),
            ));
        }
        pane.child(
            div()
                .id("shelf")
                .occlude()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(list),
        )
    }
    fn pin_button(&self, on: bool, action: Action) -> Div {
        self.click(
            center()
                .size(px(28.))
                .rounded_full()
                .when(on, |b| b.bg(self.accent).text_color(self.active_text))
                .child(icon('\u{e718}', 15.)),
            action,
        )
    }
    fn hover(&self) -> Div {
        let m = self.m;
        let pane = match m.tab {
            1 => self.drop_page(),
            2 => self.shelf(),
            _ => self.player(true),
        };
        let tx = self.tx.clone();
        let mut pane = col()
            .size_full()
            .gap(px(14.))
            .p(px(14.))
            .child(
                col()
                    .flex_none()
                    .gap(px(8.))
                    .child(
                        row()
                            .h(px(28.))
                            .gap(px(7.))
                            .pl(px(4.))
                            .child(self.cat(m.on(), 23.))
                            .child(bold("wdrop", 15.))
                            .child(spacer())
                            .child(self.pin_button(m.hover_pinned, Action::PinHover))
                            .child(self.ico('\u{e711}', Action::Close(Page::Hover))),
                    )
                    .child(self.nav()),
            )
            .child(
                div()
                    .id("tray-page")
                    .flex_1()
                    .min_h_0()
                    .px(px(4.))
                    .py(px(2.))
                    .on_drop(move |v: &ExternalPaths, _, _| {
                        let _ = tx.send(Action::Send(v.paths().to_vec()));
                    })
                    .child(pane),
            );
        let msg = if !m.busy.is_empty() {
            &m.busy
        } else if !m.note.is_empty() {
            &m.note
        } else {
            &m.snap.warning
        };
        if !msg.is_empty() {
            pane = pane.child(
                div()
                    .absolute()
                    .bottom(px(8.))
                    .left(px(25.))
                    .max_w(px(357.))
                    .px(px(12.))
                    .py(px(6.))
                    .bg(self.accent)
                    .rounded(px(12.))
                    .child(label(i18n::message(msg), 12.).text_color(self.active_text)),
            )
        }
        pane
    }
    fn strip(&self) -> Div {
        let on = self.m.on();
        let cat = self.click(
            center()
                .size(px(57.))
                .rounded_full()
                .bg(if on { self.accent } else { self.soft })
                .child(self.cat(on, 42.)),
            Action::Bound,
        );
        let glyph = match self.m.prefs.target.as_str() {
            "drop" => '\u{e72d}',
            "clip" => '\u{e77f}',
            "mute" => '\u{e74f}',
            "player" => '\u{e768}',
            _ => '\u{e7f4}',
        };
        let t = self.click(
            center()
                .size(px(36.))
                .child(icon(if on { glyph } else { '\u{e7e8}' }, 18.)),
            Action::Bound,
        );
        let slot = col()
            .size_full()
            .items_center()
            .justify_between()
            .p(px(7.))
            .gap(px(2.));
        let handle = div().w_full().flex_1();
        let tx = self.tx.clone();
        let slot = slot.on_mouse_down(MouseButton::Right, move |_, _, _| {
            let _ = tx.send(Action::Settings);
        });
        if on {
            slot.child(cat).child(handle).child(t)
        } else {
            slot.child(t).child(handle).child(cat)
        }
    }
}
impl Render for View {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.state.borrow();
        let s = Skin::new(&model, self.tx.clone());
        let root = col()
            .size_full()
            .window_control_area(gpui::WindowControlArea::Drag)
            .bg(s.bg)
            .when(model.glass(), |d| {
                d.bg(gpui::linear_gradient(
                    147.,
                    gpui::linear_color_stop(
                        rgba(if self.page == Page::Strip {
                            0x262b42dc
                        } else {
                            0x1c203396
                        }),
                        0.,
                    ),
                    gpui::linear_color_stop(
                        rgba(if self.page == Page::Strip {
                            0x171426df
                        } else {
                            0x171426ae
                        }),
                        1.,
                    ),
                ))
            })
            .text_color(s.fg)
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .overflow_hidden()
            .rounded(px(if self.page == Page::Strip {
                38.
            } else if model.glass() {
                8.
            } else {
                21.
            }))
            .border_1()
            .border_color(if model.glass() {
                rgba(0xffffff50).into()
            } else {
                s.stroke
            });
        root.child(match self.page {
            Page::Settings => s.settings(),
            Page::Hover => s.hover(),
            Page::Strip => s.strip(),
            Page::Player => col()
                .size_full()
                .px(px(16.))
                .py(px(12.))
                .child(s.player(false)),
        })
    }
}
