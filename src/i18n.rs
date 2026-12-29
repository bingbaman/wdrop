// SPDX-License-Identifier: GPL-3.0-only
//! Translate wdrop messages at the presentation boundary. Protocol state,
//! paired device names, media metadata and clipboard payloads stay untouched.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Zh,
    #[default]
    #[serde(other)]
    System,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn select(lang: Language) {
    let enabled = match lang {
        Language::System => crate::language::system_english(),
        Language::Zh => false,
        Language::En => true,
    };
    ENGLISH.store(enabled, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn t(s: &str) -> &str {
    if english() { lookup(s) } else { s }
}

fn lookup(s: &str) -> &str {
    match s {
        "蓝牙无线电不可用" => "Bluetooth radio unavailable",
        "蓝牙资源被占用" => "Bluetooth is in use",
        "系统策略禁止" => "Blocked by system policy",
        "系统蓝牙未开启" => "Bluetooth is off",
        "需要系统蓝牙授权" => "Bluetooth permission required",
        "适配器或驱动不支持" => "Unsupported adapter or driver",
        "蓝牙服务不可用" => "Bluetooth service unavailable",
        "无法启动蓝牙广播" => "Can't start Bluetooth advertising",
        "Windows 未确认广播已启动，请检查蓝牙及外设模式" => {
            "Windows hasn't confirmed advertising. Check Bluetooth and peripheral mode."
        }
        "已连接键盘，等待鼠标订阅 · 请开启辅助触控" => {
            "Keyboard ready. Turn on AssistiveTouch for the mouse."
        }
        "已连接鼠标，等待键盘订阅" => "Mouse ready · Waiting for keyboard",
        "已广播 · 在 iPhone 的蓝牙设置中连接此电脑" => {
            "Discoverable · Pair this PC in iPhone Bluetooth settings."
        }
        "等待蓝牙设备恢复连接" => "Waiting for Bluetooth to reconnect",
        "蓝牙请求已取消或超时" => "Bluetooth request canceled or timed out",
        "蓝牙报告描述符不可用" => "Bluetooth report descriptor unavailable",
        "此蓝牙适配器不支持 BLE" => "This Bluetooth adapter doesn't support BLE.",
        "无法建立蓝牙 HID 服务" => "Can't start the Bluetooth HID service",
        "蓝牙启动已取消" => "Bluetooth startup canceled",
        "请先完成系统蓝牙配对" => "Finish pairing in Windows Bluetooth settings first.",
        "蓝牙设备" => "Bluetooth device",
        "多台设备已订阅，请断开其他设备后重试" => {
            "Multiple devices connected. Disconnect the others and try again."
        }
        "蓝牙广播已停止，请检查适配器" => {
            "Bluetooth advertising stopped. Check the adapter."
        }
        "键盘与鼠标属于不同设备，请断开其他设备" => {
            "Different devices are using the keyboard and mouse. Disconnect the others."
        }
        "已确认的蓝牙设备已断开" => "The approved Bluetooth device disconnected.",
        "蓝牙发送超时，已退出控制" => "Bluetooth timed out. Control stopped.",
        "蓝牙报告发送失败，已退出控制" => "Bluetooth input failed. Control stopped.",
        "需要正在运行的镜像接收器" => "Start screen mirroring first.",
        "目标进程不属于 UxPlay" => "The target process isn't UxPlay.",
        "无法创建镜像控制表面" => "Can't create the control overlay.",
        "无法绘制控制边框" => "Can't draw the control border.",
        "wdrop · F9 退出控制" => "wdrop · F9 to stop control",
        "请先核对已配对设备" => "Confirm the paired device first.",
        "正在确认蓝牙连接" => "Checking Bluetooth connection",
        "正在检查蓝牙外设支持" => "Checking Bluetooth peripheral support",
        "控制已关闭" => "Control off",
        "已退出控制" => "Control stopped",
        "控制尚未启动" => "Control hasn't started.",
        "正在检查蓝牙广播能力" => "Checking Bluetooth advertising support",
        "镜像接收器已退出" => "Mirroring receiver closed",
        "配对确认超时，广播已停止" => "Pairing timed out. Advertising stopped.",
        "配对设备发生变化，请重新开启控制" => {
            "Paired device changed. Restart control."
        }
        "设备已断开，请重新确认" => "Device disconnected. Confirm it again.",
        "请核对蓝牙设备" => "Confirm the Bluetooth device",
        "请完成 Windows 和 iPhone 蓝牙配对" => {
            "Finish Bluetooth pairing on Windows and iPhone."
        }
        "设备已断开或暂停，请重新确认" => {
            "Device disconnected or paused. Confirm it again."
        }
        "控制中 · F9 退出" => "In control · F9 to stop",
        "指针跟随 · 单击画面接管键鼠" => "Pointer tracking · Click to take control",
        "本地准星 · 点击画面操作" => "Local crosshair · Click to interact",
        "已确认 · 点击镜像画面接管" => "Approved · Click the mirror to take control",
        "已关闭" => "Off",
        "检测中" => "Checking",
        "接收线程创建失败。" => "Can't start the receiver thread.",
        "接收器已关闭。" => "The receiver is off.",
        "接收器忙，请稍后重试。" => "Receiver busy. Try again later.",
        "接收进程已退出。" => "The receiver process closed.",
        "状态未知" => "Unknown",
        "接收异常" => "Receiver error",
        "无线电已开启" => "Radio on",
        "正在启动" => "Starting",
        "网卡异常" => "Adapter error",
        "按需待机" => "Standby",
        "无线电已关闭" => "Radio off",
        "服务未连接" => "Service offline",
        "服务身份未验证" => "Service identity unverified",
        "未安装 NekoDrop" => "NekoDrop not installed",
        "已取消" => "Canceled",
        "无法启动投送客户端" => "Can't start NekoDrop",
        "投送网卡未处于可切换的按需模式。" => {
            "Set the NekoDrop adapter to on-demand mode first."
        }
        "切换中" => "Switching",
        "网卡未切换到目标状态，请检查投送客户端。" => {
            "Adapter didn't switch. Check NekoDrop."
        }
        "无法托管接收进程。" => "Can't manage the receiver process.",
        "无法启动组件，请检查安装是否完整。" => {
            "Can't start the component. Check the installation."
        }
        "请填写最多 46 字节的设备名，避开 @、点号、冒号和斜线。" => {
            "Use a device name of up to 46 bytes without @, periods, colons or slashes."
        }
        "设备标识无效。" => "Invalid device ID.",
        "无效的网络地址。" => "Invalid network address.",
        "仅允许专用网络。" => "A private network is required.",
        "找不到接收目录。" => "Receiver folder not found.",
        "请先安装纯音频接收器。" => "Install the audio-only receiver first.",
        "请先安装镜像接收器。" => "Install the mirroring receiver first.",
        "未找到 Bonjour，请检查服务。" => "Bonjour not found. Check the service.",
        "接收状态不可用。" => "Receiver status unavailable.",
        "文件或收件目录已不可用。" => {
            "The file or inbox folder is no longer available."
        }
        "找不到系统目录。" => "System folder not found.",
        "无法在资源管理器中显示。" => "Can't show this item in File Explorer.",
        "请先安装隔空投送组件。" => "Install the AirDrop component first.",
        "请选择本机上的有效文件。" => "Choose a valid local file.",
        "无法启动投送客户端。" => "Can't start NekoDrop.",
        "文件" => "Files",
        "收件目录不可用" => "Inbox unavailable",
        "暂时无法读取收件记录" => "Can't load recent files right now",
        "手机未响应，请在手机上操作。" => {
            "iPhone didn't respond. Use the controls on your phone."
        }
        "还没有可用的音频会话。" => "No audio session yet.",
        "未检测到专用局域网。" => "No private network found.",
        "请检查投送客户端和网卡的按需模式。" => {
            "Check NekoDrop and the adapter's on-demand mode."
        }
        "正在唤醒" => "Waking up",
        "正在归还" => "Releasing adapter",
        "网络已改变，接收已停止。确认当前网络后再开启。" => {
            "Network changed. Check the new network before restarting the receiver."
        }
        "接收端口被占用，请关闭其他接收器后重试。" => {
            "Port in use. Close other receivers and try again."
        }
        "接收器已退出，请检查 Bonjour、扬声器和端口。" => {
            "Receiver closed. Check Bonjour, speakers and ports."
        }
        "启动超时，接收器已停止。" => "Startup timed out. Receiver stopped.",
        "已退出" => "Closed",
        "仅音频" => "Audio only",
        "音频与镜像" => "Audio & screen",
        "正在镜像" => "Mirroring",
        "正在接收音频" => "Receiving audio",
        "等待配对" => "Waiting to pair",
        "音频已暂停" => "Paused",
        "等待连接" => "Waiting for connection",
        "已有下载未通过完整性检查" => "The existing download failed verification.",
        "组件下载或校验失败。请检查网络后重试。" => {
            "Could not download or verify the component. Check your connection and try again."
        }
        "文件校验失败" => "File verification failed.",
        "组件内容与清单不符" => "Component files differ from the manifest.",
        "无效运行库条目" => "Invalid runtime entry.",
        "未知组件" => "Unknown component.",
        "音视频组件校验失败" => "Media component verification failed.",
        "请完成 Apple Bonjour 安装" => "Finish installing Apple Bonjour.",
        "本机同步库校验失败" => "Could not verify the local sync library.",
        "需要三个归档和一个新目录" => "Provide three archives and a new folder.",
        "请从已安装的 wdrop 打开此操作" => {
            "Run this action from the installed copy of wdrop."
        }
        "防火墙请求无效" => "Invalid firewall request.",
        "请使用专用网络" => "Connect to a private network.",
        "无效 Mac 地址" => "Invalid IP address for the Mac.",
        "同步规则仅适用于专用以太网与已选 Mac" => {
            "Sync rules require private Ethernet and a selected Mac."
        }
        "防火墙规则未通过核验" => "Could not verify the firewall rules.",
        "已存在无法识别的登录项" => "Unrecognized startup entry.",
        "旧登录项无效" => "Invalid previous startup entry.",
        "已存在不相关的登录项，未修改" => {
            "An unrelated startup entry was left unchanged."
        }
        "登录项已变化，保留原备份" => {
            "The startup entry changed. Kept the original backup."
        }
        "缺少启动备份" => "Startup backup missing.",
        "登录项已变化" => "The startup entry changed.",
        "开始菜单快捷方式创建失败" => "Could not create a Start menu shortcut.",
        "请先从托盘退出正在运行的 wdrop" => "Quit wdrop from the system tray first.",
        "撤销本版本的防火墙规则、恢复登录设置并备份程序目录？\n不会删除配对、剪贴板历史和独立的系统组件。" => {
            "Remove this version’s firewall rules, restore startup settings and back up the app folder?\nPairings, clipboard history and separate system components will be kept."
        }
        "组件线程已退出，请重新启动 wdrop" => {
            "A background task stopped. Restart wdrop."
        }
        "已取消共享授权" => "Sharing permission canceled.",
        "图片不可用" => "Image unavailable.",
        "无法预览此图片" => "No preview available for this image.",
        "无法打开图片" => "Could not open the image.",
        "无法解码图片" => "Could not decode the image.",
        "尚未配对" => "Not paired",
        "请先连接专用以太网" => "Connect to a private Ethernet network first.",
        "专用网络不可用" => "Private network unavailable.",
        "旧配对缺少 Mac 地址。是否临时启动同步服务查找地址？期间可能读取、同步并保存新的剪贴板内容，查询后自动关闭。" => {
            "The previous pairing has no IP address for your Mac. Start the sync service briefly to look it up? It may read, sync and save new clipboard items before it stops automatically."
        }
        "已取消旧配对核验" => "Previous pairing check canceled.",
        "未发现设备。请在同一网络的 Mac 上打开 CrossPaste 并允许本地网络。" => {
            "No devices found. Open CrossPaste on a Mac on the same network and allow Local Network access."
        }
        "请重新搜索" => "Search again.",
        "输入 Mac 上显示的六位配对码" => "Enter the six-digit code on your Mac",
        "已取消配对" => "Pairing canceled.",
        "图片已移除" => "Image removed.",
        "文本已移除" => "Text removed.",
        "在 iPhone 上显示的设备名" => "Device name shown on iPhone",
        "名称应在 46 字节以内，不能含 @ . : / 等符号" => {
            "Use up to 46 bytes and avoid symbols such as @ . : /"
        }
        "在最近的剪贴板内容中搜索" => "Search recent clipboard items",
        "未完成管理员授权" => "Administrator approval required.",
        "无法识别登录用户" => "Could not identify the signed-in user.",
        "无法建立会话锁" => "Could not lock the session.",
        "旧版仍在运行。请退出托盘中的旧版，再从新安装目录打开 wdrop。" => {
            "An older version is still running. Quit it from the system tray, then open wdrop from the new installation folder."
        }
        "创建桌面通信事件失败" => "Could not create a desktop communication event.",
        "文件已经移动或删除" => "File moved or deleted.",
        "无法分配剪贴板" => "Could not allocate clipboard memory.",
        "剪贴板内存不可用" => "Clipboard memory unavailable.",
        "剪贴板被占用" => "Clipboard busy.",
        "无法写入文件列表" => "Could not copy the file list.",
        "无法创建托盘" => "Could not create the tray icon.",
        "取消" => "Cancel",
        "确定" => "OK",
        "同步进程不可用" => "Sync process unavailable.",
        "无法识别当前用户" => "Could not identify the current user.",
        "用户信息异常" => "Invalid user details.",
        "无法读取用户标识" => "Could not read the user ID.",
        "用户标识无效" => "Invalid user ID.",
        "已有同步服务在运行" => "Sync service already running.",
        "无法关闭同步服务" => "Could not stop the sync service.",
        "同步服务身份不符" => "Sync service identity mismatch.",
        "同步服务未按时关闭" => "Sync service shutdown timed out.",
        "无法替换同步配置" => "Could not replace sync settings.",
        "同步库缺失或版本校验失败" => "Sync library missing or version check failed.",
        "同步库调用失败" => "Sync library call failed.",
        "未能启动同步库" => "Could not start the sync library.",
        "同步库句柄无效" => "Invalid sync library handle.",
        "剪贴板条目不可用" => "Clipboard item unavailable.",
        "图片" => "Images",
        "链接" => "Links",
        "文本" => "Text",
        "请先完成配对" => "Finish pairing first.",
        "请先在 Mac 上允许双向同步" => "Allow two-way sync on your Mac first.",
        "已有配置，未覆盖" => "Kept existing settings.",
        "同步配置写入失败" => "Could not save sync settings.",
        "已有配对，保留原设备和历史" => {
            "Already paired. Kept the original device and history."
        }
        "存在旧的同步资料，已停止自动配对" => {
            "Existing sync data found. Automatic pairing stopped."
        }
        "已有配对，未覆盖" => "Kept the existing pairing.",
        "配对记录写入失败，已恢复原配置" => {
            "Could not save the pairing. Restored previous settings."
        }
        "配对窗口已过期，请重新搜索" => "Pairing window expired. Search again.",
        "请重新选择附近的 Mac" => "Select a nearby Mac again.",
        "配对已过期，请重新搜索" => "Pairing expired. Search again.",
        "请输入 Mac 显示的六位数字" => "Enter the six digits shown on your Mac",
        "配对码不正确，请核对 Mac 上的数字" => "Incorrect code. Check your Mac",
        "请确认 Mac 已开启本地网络权限，并连接专用局域网" => {
            "Allow Local Network access on your Mac and join a private network."
        }
        "配对服务身份不符" => "Pairing service identity mismatch.",
        "同步服务尚未就绪" => "Sync service not ready.",
        "本机认证信息无效" => "Invalid local credentials.",
        "本机同步组件未响应或配对已过期" => {
            "Local sync is unresponsive or pairing expired."
        }
        "本机同步端口身份不符" => "Local sync port identity mismatch.",
        "数据超出预览限制" => "Item exceeds the preview limit.",
        "本机接口响应无效" => "Invalid response from the local service.",
        "同步配置异常，已停止" => "Invalid settings. Sync stopped.",
        "请核对配对设备" => "Check the paired device.",
        "同步服务启动超时" => "Sync service startup timed out.",
        "监听已暂停" => "Monitoring paused",
        "等待 Mac" => "Waiting for Mac",
        "双向同步未开启" => "Two-way sync off",
        "Mac 已连接" => "Mac connected",
        "暂未取得 Mac 的局域网地址" => "Mac network address unavailable.",
        "缺少同步组件" => "Sync component missing.",
        "无法启动同步组件" => "Could not start the sync component.",
        "同步组件退出，请核对版本、配置和其他实例" => {
            "Sync stopped. Check the version, settings and other running instances."
        }
        "旧配对缺少地址，请先确认临时启动同步服务" => {
            "Previous pairing has no address. Allow a temporary sync service start."
        }
        "正在配对" => "Pairing…",
        "尚未配置中转" => "Relay not set up",
        "同步服务已退出" => "Sync service stopped.",
        "隔空播放" => "AirPlay",
        "隔空投送" => "AirDrop",
        "共享剪贴板" => "Clipboard",
        "已配置 · 可重新核对权限" => "Ready · review access",
        "准备接收器与专用网防火墙" => "Receiver & private network",
        "重新检查" => "Recheck",
        "配置并接收" => "Set up",
        "使用 iPhone 控制中心选择 wdrop。首次将核验媒体库，按需安装 Bonjour，并为当前专用网络申请本地子网访问权限。" => {
            "Pick wdrop in Control Center. Setup checks media files, installs Bonjour if needed and requests local subnet access on the private network."
        }
        "NekoDrop · 驱动与网卡" => "NekoDrop · Wi-Fi driver",
        "已安装" => "Installed",
        "安装组件" => "Install",
        "需要受支持的网卡。首次安装会要求系统确认驱动和证书，接管网卡时 Wi-Fi 可能短暂中断。" => {
            "Requires a supported Wi-Fi adapter. Windows will ask you to approve a driver and certificate. Wi-Fi may briefly disconnect."
        }
        "沿用 Mac 配对" => "Use paired Mac",
        "通过 Mac 中转到 iPhone" => "Relay via Mac to iPhone",
        "核对并开启" => "Review & start",
        "搜索 Mac" => "Find Mac",
        "请在同一专用以太网的 Mac 上启动 CrossPaste。选中设备后输入六位码，确认同步后两端会保留历史。" => {
            "Open CrossPaste on a Mac on the same private network. Choose it and enter its six-digit code. Both computers keep clipboard history after you approve sync."
        }
        "确认设备" => "Confirm",
        "取消配对" => "Cancel pairing",
        "登录时启动并接替旧版入口" => {
            "Start at sign-in and replace the old startup entry"
        }
        "播放器" => "Player",
        "静音" => "Mute",
        "剪贴板" => "Clipboard",
        "托盘左键" => "Tray click",
        "悬停查看面板 · 右键打开设置" => {
            "Hover for the panel · Right-click for settings"
        }
        "安装与配对" => "Setup",
        "偏好设置" => "Preferences",
        "连接设置" => "Settings",
        "返回设置" => "Back",
        "改名" => "Rename",
        "配对码" => "Pairing code",
        "停止控制" => "Stop",
        "开始测试" => "Try controls",
        "等待镜像" => "Waiting for screen",
        "iPhone 反控 · 实验版" => "iPhone control · Beta",
        "指针定位" => "Pointer",
        "相对移动" => "Relative",
        "直接点选" => "Direct",
        "键盘和鼠标已连接，请核对设备" => {
            "Keyboard and mouse connected. Check the device."
        }
        "允许并开始控制" => "Allow & start",
        "已广播" => "Advertising",
        "此电脑" => "this PC",
        "已确认" => "Approved",
        "切回镜像画面继续。控制中按 F9 停止。" => {
            "Return to the mirror window. Press F9 to stop."
        }
        "手机圆点跟随鼠标" => "Move the iPhone pointer on hover",
        "仅本次开启。若移动鼠标会拖动页面，请关闭。" => {
            "This session only. Turn off if moving the pointer drags the page."
        }
        "移动时只显示电脑准星。点击、按住拖动或滚动时操作手机。" => {
            "Hover shows a crosshair on the PC. Click, drag or scroll to interact with iPhone."
        }
        "请开启辅助触控。默认用电脑准星点选，切换定位方式可能需要重新配对。" => {
            "Enable AssistiveTouch. Click with the crosshair. Switching modes may require pairing again."
        }
        "首次使用请开启 iPhone 辅助触控。蓝牙可被发现 3 分钟，确认设备后自动进入控制。" => {
            "Enable AssistiveTouch. Bluetooth discovery lasts 3 minutes. Control starts after you approve the device."
        }
        "纯音频模式无配对码，仅在可信网络使用。" => {
            "Audio only has no pairing code. Use it on trusted networks only."
        }
        "选择文件" => "Send files",
        "打开 NekoDrop" => "NekoDrop",
        "或拖入文件" => "or drop files here",
        "外观" => "Theme",
        "黑白" => "Mono",
        "液态玻璃" => "Liquid Glass",
        "在桌面显示猫猫开关" => "Show the desktop cat switch",
        "播放时自动显示悬浮播放器" => "Show floating player on playback",
        "登录时启动" => "Start at sign-in",
        "实验性功能" => "Experimental",
        "iPhone 键鼠反控" => "iPhone mouse & keyboard",
        "实验版 · 暂不推荐" => "Beta · Not recommended",
        "镜像时可在连接设置中测试。关闭此项会立即停止反控。" => {
            "Try it in Settings while mirroring. Turning it off stops control immediately."
        }
        "指针可能偏移或误拖动页面。正常投屏无需开启。" => {
            "The pointer may drift or drag items by mistake. Leave off for screen mirroring."
        }
        "关闭窗口后继续在托盘运行" => "Closing this window keeps wdrop in the tray",
        "退出" => "Quit",
        "屏幕镜像" => "Screen Mirroring",
        "正在连接遥控" => "Connecting…",
        "iPhone 屏幕镜像" => "iPhone screen",
        "来自 iPhone 的音频" => "Audio from iPhone",
        "等待播放" => "Waiting for audio",
        "隔空播放已关闭" => "AirPlay is off",
        "打开接收，连接你的 iPhone" => "Turn on AirPlay to connect your iPhone",
        "最近收到" => "Recent files",
        "还没有收到文件" => "No files yet",
        "从 iPhone 隔空投送的文件会显示在这里" => {
            "Files sent from your iPhone appear here."
        }
        "收件文件夹" => "Open inbox",
        "共享已关闭" => "Sharing is off",
        "连接你的 Mac" => "Connect your Mac",
        "开启共享后，可查看并重新复制最近的内容" => {
            "Turn on sharing to see and copy recent items."
        }
        "开启共享" => "Start sharing",
        "全部" => "All",
        "刚刚" => "Now",
        "暂无内容" => "Nothing here yet",
        "复制后会在这里显示，点选条目即可再次复制" => {
            "Copy something, then click it here to copy it again."
        }
        "正在播放" => "Playing",
        "山谷来信" => "Letters from the Valley",
        "午后电台  ·  第 31 集" => "Afternoon Radio  ·  Ep. 31",
        "午后电台" => "Afternoon Radio",
        "Mac Studio 已连接" => "Mac Studio connected",
        "明天上午十点，在咖啡馆见。" => "Meet me at the café tomorrow at ten.",
        "录音片段.m4a" => "Recording.m4a",
        "wdrop · 托盘" => "wdrop · Tray",
        "wdrop · 开关" => "wdrop · Switch",
        "wdrop · 播放器" => "wdrop · Player",
        "待核对 Mac 授权" => "Review Mac access",
        "正在检查" => "Checking…",
        "已准备好。选择下方需要的功能。" => "Ready. Choose the features you need.",
        "单击托盘猫猫，显示或隐藏悬浮播放器。" => {
            "Click the cat to show or hide the floating player."
        }
        "单击托盘猫猫，静音或恢复隔空播放的声音。" => {
            "Click the cat to mute or unmute AirPlay."
        }
        "单击托盘猫猫，确认后唤醒投送网卡或让它回到待机。" => {
            "Click the cat to switch Wi-Fi modes after confirmation."
        }
        "单击托盘猫猫，开启或关闭与 Mac 的剪贴板同步。" => {
            "Click the cat to start or stop sync with your Mac."
        }
        "单击托盘猫猫，开启或关闭 iPhone 音频接收。" => {
            "Click the cat to start or stop receiving iPhone audio."
        }
        "单击托盘猫猫，开启或关闭 iPhone 音频和屏幕镜像接收。" => {
            "Click the cat to turn audio and mirroring on or off."
        }
        "上一项操作还在进行，请稍后重试" => {
            "Wait for the current task to finish and try again."
        }
        "偏好保存失败" => "Could not save preferences.",
        "纯音频模式没有配对码，专用局域网内的设备可直接推送声音。确认开启？" => {
            "Audio only uses no pairing code. Any device on this private network can stream audio to this PC. Continue?"
        }
        "准备纯音频组件，请留意系统提示" => {
            "Setting up audio. Check for system prompts."
        }
        "准备音视频组件，请留意系统提示" => {
            "Setting up audio and video. Check for system prompts."
        }
        "无法保存设置，反控仍关闭" => "Could not save settings. Control remains off.",
        "本次反控已停止，关闭状态未能保存" => {
            "Control stopped for this session. Could not save that preference."
        }
        "请先在安装与配对中确认共享设备" => "Confirm your Mac in Setup first.",
        "切换共享剪贴板" => "Switching clipboard sync…",
        "iPhone 反控已关闭，可在「实验性功能」中开启" => {
            "iPhone control is off. Enable it under Experimental."
        }
        "正在完成当前操作，请稍后再退出" => {
            "Wait for the current task to finish before quitting."
        }
        "切换模式前请等待操作完成并停止接收" => {
            "Finish the current task and stop AirPlay before switching modes."
        }
        "请先安装 NekoDrop" => "Install NekoDrop first.",
        "切换投送网卡可能中断传输或短暂断开 Wi-Fi。继续吗？" => {
            "Switching the adapter may interrupt transfers or briefly disconnect Wi-Fi. Continue?"
        }
        "下载并启动官方 NekoDrop 3.7.4 安装程序？\n需要管理员权限、测试证书和驱动，可能下载固件并短暂中断 Wi-Fi。" => {
            "Download and run the official NekoDrop 3.7.4 installer?\nIt requires administrator access, a test certificate and a driver. It may download firmware and briefly disconnect Wi-Fi."
        }
        "正在安装 NekoDrop" => "Installing NekoDrop…",
        "正在选择要发送的文件" => "Choosing files…",
        "正在打开文件位置" => "Opening folder…",
        "编辑设备名称" => "Edit device name",
        "请先停止接收再修改名称" => "Stop AirPlay before renaming this device.",
        "设为登录时启动？\n若发现旧版登录项，将先备份，再接替并沿用其 DeskBox 配置。" => {
            "Start at sign-in?\nwdrop will back up any old startup entry before replacing it and reuse its DeskBox settings."
        }
        "正在更新登录设置" => "Updating startup preferences…",
        "准备 CrossPaste 并选择一台 Mac 配对？\n受上游限制，同步库监听所有 IPv4 网卡。只会为专用以太网中的指定 Mac 请求防火墙授权，确认后两端保存历史。" => {
            "Set up CrossPaste and pair a Mac?\nThe sync library listens on all IPv4 interfaces. wdrop requests firewall access only for the selected Mac on private Ethernet. Both computers will keep clipboard history once you confirm."
        }
        "正在检查同步库并搜索 Mac" => "Checking sync and looking for Macs…",
        "核对 Mac 并完成配对" => "Confirm your Mac to finish pairing.",
        "搜索剪贴板" => "Search clipboard",
        "正在取回内容" => "Retrieving item…",
        "请先停止键鼠控制，再切换定位方式" => {
            "Stop iPhone control before changing pointer mode."
        }
        "切换定位方式会改变蓝牙鼠标描述，可能需要在手机上重新配对。继续吗？" => {
            "Changing the Bluetooth mouse profile may require pairing again on iPhone. Continue?"
        }
        "允许 wdrop 暂时作为蓝牙键鼠被发现？\n请在 iPhone 开启辅助触控，从蓝牙设置配对。还需在本机确认设备才会发送输入。F9 可停止控制。" => {
            "Let wdrop temporarily advertise as a Bluetooth mouse and keyboard?\nEnable AssistiveTouch on iPhone and pair in Bluetooth settings. Input starts only after you confirm the device on this PC. Press F9 to stop."
        }
        "请先开启音频与镜像接收，并在 iPhone 发起屏幕镜像" => {
            "Start Audio & screen, then select Screen Mirroring on iPhone."
        }
        "设备状态有变，请重新核对" => "Device status changed. Check it again.",
        "已确认 · 等待镜像窗口" => "Approved · Waiting for screen",
        "接收模式已更改，请重新开启接收。" => "Mode changed. Start AirPlay again.",
        "接收组件已就绪" => "Receiver is ready.",
        "请核对投送状态，必要时重启电脑" => {
            "Check AirDrop status. Restart Windows if needed."
        }
        "登录设置已保存" => "Startup preferences saved.",
        "已复制图片" => "Image copied.",
        "已复制文件" => "Files copied.",
        "已复制" => "Copied.",
        "正在恢复共享" => "Resuming clipboard sync…",
        "语言" => "Language",
        "跟随系统" => "System",
        "文件类型" => "File",
        other => other,
    }
}

pub fn message(s: &str) -> String {
    if english() {
        english_message(s)
    } else {
        s.to_owned()
    }
}

fn english_message(s: &str) -> String {
    let simple = lookup(s);
    if simple != s || s.is_ascii() {
        return simple.to_owned();
    }
    if let Some(v) = s.strip_prefix("控制已停止 · ") {
        return format!("Control stopped · {}", english_message_leaf(v));
    }
    if let Some(v) = s.strip_prefix("同步进程未退出，") {
        return format!("Sync is still running. {}", english_message_leaf(v));
    }
    english_message_leaf(s)
}

fn english_message_leaf(s: &str) -> String {
    if let Some(p) = s.strip_prefix("已有文件与清单不符，未覆盖 ") {
        return format!("File differs from the manifest. Kept the original at {p}.");
    }
    if let Some(id) = s
        .strip_prefix("组件操作未完成（")
        .and_then(|s| s.strip_suffix("），请检查专用网络和授权"))
    {
        return format!(
            "Component setup failed ({id}). Check the private network and permissions."
        );
    }
    if let Some(id) = s
        .strip_prefix("HID 特征 ")
        .and_then(|s| s.strip_suffix(" 创建失败"))
    {
        return format!("Could not create HID characteristic {id}");
    }
    if let Some((stage, detail)) = s.split_once(" · ") {
        return format!("{} · {}", lookup(stage), lookup(detail));
    }
    lookup(s).to_owned()
}

pub fn clip_label(s: &str) -> String {
    if english()
        && let Some((left, size)) = s.rsplit_once("  ·  ")
        && let Some((app, kind)) = left.rsplit_once("  ·  ")
    {
        let kind = match kind {
            "文件" => "File",
            "图片" => "Image",
            "链接" => "Link",
            _ => lookup(kind),
        };
        return format!("{app}  ·  {kind}  ·  {size}");
    }
    s.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_and_details() {
        assert_eq!(lookup("隔空播放"), "AirPlay");
        assert_eq!(lookup("按需待机"), "Standby");
        assert_eq!(
            english_message("同步进程未退出，尚未配对"),
            "Sync is still running. Not paired"
        );
        assert_eq!(
            english_message("已有文件与清单不符，未覆盖 私人.txt"),
            "File differs from the manifest. Kept the original at 私人.txt."
        );
        assert_eq!(english_message("unrecognized"), "unrecognized");
        assert_eq!(english_message("其他错误"), "其他错误");
    }
}
