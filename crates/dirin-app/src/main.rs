#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod icons;
mod theme;
mod views;

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use iced::widget::{image, text_editor};
use iced::{Subscription, Task};

use dirin_core::diagnose::{self, Check, PortInfo};
use dirin_core::engine;
use dirin_core::guest::{self, GuestProfile};
use dirin_core::hostops::{self, Probe};
use dirin_core::messenger::{self, ChatMessage, Contact, Messenger, MessengerEvent};
use dirin_core::netinfo;
use dirin_core::router;
use dirin_core::settings::{self, Settings};
use dirin_core::state::State;
use dirin_core::{
    paths, APP_NAME, LICENSE_NAME, ORG_GITHUB_URL, ORG_NAME, ORG_WEBSITE_URL, REPO_URL, VERSION,
};

use i18n::{t, tr_core, Lang};
use theme::ThemeMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Host,
    Join,
    People,
    Messenger,
    Diagnostics,
    Settings,
    About,
}

impl Page {
    pub const ALL: [Page; 8] = [
        Page::Dashboard,
        Page::Host,
        Page::Join,
        Page::People,
        Page::Messenger,
        Page::Diagnostics,
        Page::Settings,
        Page::About,
    ];

    pub fn title(self, lang: Lang) -> String {
        match self {
            Page::Dashboard => t(lang, "Dashboard", "داشبورد"),
            Page::Host => t(lang, "Hosting", "میزبانی"),
            Page::Join => t(lang, "Connect", "اتصال"),
            Page::People => t(lang, "People", "افراد"),
            Page::Messenger => t(lang, "Messenger", "پیام‌رسان"),
            Page::Diagnostics => t(lang, "Diagnostics", "عیب‌یابی"),
            Page::Settings => t(lang, "Settings", "تنظیمات"),
            Page::About => t(lang, "About", "درباره"),
        }
    }

    pub fn subtitle(self, lang: Lang) -> String {
        match self {
            Page::Dashboard => t(
                lang,
                "Your private network at a glance",
                "شبکهٔ خصوصی‌ات در یک نگاه",
            ),
            Page::Host => t(
                lang,
                "Turn this computer into the host and invite people",
                "این کامپیوتر را میزبان کن و دیگران را دعوت کن",
            ),
            Page::Join => t(
                lang,
                "Join a host with a code or a config file",
                "با یک کد یا فایل کانفیگ به میزبان وصل شو",
            ),
            Page::People => t(
                lang,
                "The devices and people that can connect to you",
                "دستگاه‌ها و افرادی که می‌توانند به تو وصل شوند",
            ),
            Page::Messenger => t(
                lang,
                "Chat, files, voice calls and screen sharing over the tunnel",
                "گفتگو، فایل، تماس صوتی و اشتراک صفحه روی تونل",
            ),
            Page::Diagnostics => t(
                lang,
                "Check the tunnel, firewall, router and internet path",
                "تونل، فایروال، روتر و مسیر اینترنت را بررسی کن",
            ),
            Page::Settings => t(
                lang,
                "Network, messenger, router and appearance",
                "شبکه، پیام‌رسان، روتر و ظاهر برنامه",
            ),
            Page::About => t(lang, "Dirin, maker and license", "دیرین، سازنده و لایسنس"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub maker: String,
    pub repository: String,
    pub organization_github: String,
    pub website: String,
    pub license: String,
    pub platform: String,
    pub windows_beta: bool,
}

pub fn platform_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub fn app_info() -> AppInfo {
    AppInfo {
        name: APP_NAME.into(),
        version: VERSION.into(),
        maker: ORG_NAME.into(),
        repository: REPO_URL.into(),
        organization_github: ORG_GITHUB_URL.into(),
        website: ORG_WEBSITE_URL.into(),
        license: LICENSE_NAME.into(),
        platform: platform_name().into(),
        windows_beta: cfg!(windows),
    }
}

#[derive(Debug, Clone)]
pub struct DashData {
    pub settings: Settings,
    pub host_state: State,
    pub snap: engine::Snapshot,
    pub guest_profile: GuestProfile,
    pub guest_tunnel: guest::TunnelState,
    pub firewall_manager: String,
    pub planned_rules: Vec<String>,
}

#[derive(serde::Serialize)]
struct PeerFingerprint<'a> {
    id: &'a str,
    name: &'a str,
    ip: &'a str,
    enabled: bool,
    online: bool,
    has_handshake: bool,
}

#[derive(serde::Serialize)]
struct DashFingerprint<'a> {
    settings: &'a Settings,
    host_state: &'a State,
    local: &'a netinfo::LocalNet,
    public_ip: &'a str,
    public_votes: &'a std::collections::BTreeMap<String, String>,
    public_error: &'a str,
    vpn: &'a netinfo::VpnStatus,
    lan_cidr: &'a str,
    cgnat: bool,
    tunnel_up: bool,
    peers: Vec<PeerFingerprint<'a>>,
    code: &'a str,
    endpoint_changed: bool,
    guest_profile: &'a GuestProfile,
    guest_up: bool,
    guest_online: bool,
    guest_iface: &'a str,
    firewall_manager: &'a str,
    planned_rules: &'a [String],
}

fn dash_fingerprint(data: &DashData) -> u64 {
    let view = DashFingerprint {
        settings: &data.settings,
        host_state: &data.host_state,
        local: &data.snap.local,
        public_ip: &data.snap.public.ip,
        public_votes: &data.snap.public.votes,
        public_error: &data.snap.public.error,
        vpn: &data.snap.vpn,
        lan_cidr: &data.snap.lan_cidr,
        cgnat: data.snap.cgnat,
        tunnel_up: data.snap.tunnel_up,
        peers: data
            .snap
            .peers
            .iter()
            .map(|peer| PeerFingerprint {
                id: &peer.id,
                name: &peer.name,
                ip: &peer.ip,
                enabled: peer.enabled,
                online: peer.online,
                has_handshake: peer.seconds_ago.is_some(),
            })
            .collect(),
        code: &data.snap.code,
        endpoint_changed: data.snap.endpoint_changed,
        guest_profile: &data.guest_profile,
        guest_up: data.guest_tunnel.up,
        guest_online: data.guest_tunnel.online,
        guest_iface: &data.guest_tunnel.iface,
        firewall_manager: &data.firewall_manager,
        planned_rules: &data.planned_rules,
    };
    let mut hasher = DefaultHasher::new();
    if let Ok(bytes) = serde_json::to_vec(&view) {
        bytes.hash(&mut hasher);
    }
    let hash = hasher.finish();
    if hash == 0 {
        1
    } else {
        hash
    }
}

fn load_dash_data() -> Result<DashData, String> {
    load_dash_data_with(false)
}

fn load_dash_data_with(want_root: bool) -> Result<DashData, String> {
    let mut settings = Settings::load();
    let mut host_state = State::load();
    let snap = engine::snapshot(&mut settings, &mut host_state, want_root);
    let guest_profile = guest::load_profile();
    let guest_tunnel = guest::tunnel_state(&guest_profile);
    let firewall_manager = hostops::firewall_manager();
    let planned_rules =
        hostops::planned_rules(&engine::plan_for(&settings, &host_state, &snap.lan_cidr));
    Ok(DashData {
        settings,
        host_state,
        snap,
        guest_profile,
        guest_tunnel,
        firewall_manager,
        planned_rules,
    })
}

#[derive(Debug, Clone)]
pub struct GuideData {
    pub address: String,
    pub port: u16,
    pub local_ip: String,
    pub mac: String,
    pub gateway: String,
    pub brand: String,
    pub model: String,
    pub login: String,
    pub page_url: String,
    pub public_ip: String,
}

fn build_guide(
    address: &str,
    port: u16,
    local: &netinfo::LocalNet,
    guess: &router::RouterGuess,
    public_ip: &str,
) -> GuideData {
    let address = if address.trim().is_empty() {
        "192.168.1.1".to_string()
    } else {
        address.trim().to_string()
    };
    let local_ip = if local.ip.is_empty() || local.ip == "0.0.0.0" {
        "192.168.1.100".to_string()
    } else {
        local.ip.clone()
    };
    GuideData {
        page_url: format!("http://{address}/"),
        address,
        port,
        local_ip,
        mac: local.mac.clone(),
        gateway: local.gateway.clone(),
        brand: guess.brand.clone(),
        model: guess.model.clone(),
        login: guess.login.clone(),
        public_ip: public_ip.to_string(),
    }
}

#[derive(Debug, Clone)]
pub struct CodeModal {
    pub peer_id: String,
    pub peer_name: String,
    pub endpoint: String,
    pub code: String,
    pub error: String,
}

#[derive(Debug, Clone)]
pub struct GuideModal {
    pub loading: bool,
    pub failed_reason: String,
    pub data: Option<GuideData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    HostStop,
    PeerRemove,
    GuestLeave,
}

#[derive(Debug, Clone)]
pub struct ConfirmModal {
    pub kind: ConfirmKind,
    pub peer_id: String,
    pub peer_name: String,
}

#[derive(Debug, Clone)]
pub enum Modal {
    Code(CodeModal),
    Guide(GuideModal),
    Confirm(ConfirmModal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Good,
    Warn,
    Bad,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub kind: ToastKind,
    pub until: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKey {
    Interface,
    Port,
    Subnet,
    HostIp,
    Mtu,
    Keepalive,
    Dns,
    PeerName,
    MessengerPort,
    RouterAddress,
    RouterUsername,
    RouterWanInterface,
    RouterPassword,
    Interval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolKey {
    ShareLan,
    RouteAll,
    MessengerEnabled,
    MessengerNotify,
    ManageRouter,
    ClearRouterPassword,
}

#[derive(Debug, Clone)]
pub struct SettingsDraft {
    pub interface: String,
    pub port: String,
    pub subnet: String,
    pub host_ip: String,
    pub mtu: String,
    pub keepalive: String,
    pub dns: String,
    pub share_lan: bool,
    pub route_all: bool,
    pub peer_name: String,
    pub messenger_enabled: bool,
    pub messenger_port: String,
    pub messenger_notify: bool,
    pub router_address: String,
    pub router_username: String,
    pub router_wan_interface: String,
    pub router_password: String,
    pub clear_router_password: bool,
    pub manage_router: bool,
    pub interval: String,
    pub theme: ThemeMode,
    pub language: Lang,
}

impl SettingsDraft {
    pub fn from_settings(s: &Settings) -> Self {
        SettingsDraft {
            interface: s.interface.clone(),
            port: s.port.to_string(),
            subnet: s.subnet.clone(),
            host_ip: s.host_ip.clone(),
            mtu: s.mtu.to_string(),
            keepalive: s.keepalive.to_string(),
            dns: s.dns.clone(),
            share_lan: s.share_lan,
            route_all: s.route_all,
            peer_name: s.peer_name.clone(),
            messenger_enabled: s.messenger_enabled,
            messenger_port: s.messenger_port.to_string(),
            messenger_notify: s.messenger_notify,
            router_address: s.router_address.clone(),
            router_username: s.router_username.clone(),
            router_wan_interface: s.router_wan_interface.clone(),
            router_password: String::new(),
            clear_router_password: false,
            manage_router: s.manage_router,
            interval: s.interval.to_string(),
            theme: ThemeMode::from_setting(&s.theme),
            language: Lang::from_setting(&s.language),
        }
    }

    pub fn to_settings(&self, existing: &Settings) -> Result<Settings, String> {
        let mut s = existing.clone();
        s.interface = settings::require_owned_interface(&self.interface)?;
        s.port = parse_port(&self.port, "Tunnel port", 1, 65535)?;
        let subnet = self.subnet.trim();
        dirin_core::sharecode::parse_cidr(subnet)
            .map_err(|_| "Subnet must look like 10.8.0.0/24".to_string())?;
        s.subnet = subnet.to_string();
        let host_ip = self.host_ip.trim();
        if host_ip.parse::<std::net::Ipv4Addr>().is_err() {
            return Err("Host tunnel address must be an IPv4 address".into());
        }
        s.host_ip = host_ip.to_string();
        s.mtu = parse_port(&self.mtu, "MTU", 576, 9000)?;
        s.keepalive = parse_port(&self.keepalive, "Keepalive", 0, 65535)?;
        s.dns = self.dns.trim().to_string();
        s.share_lan = self.share_lan;
        s.route_all = self.route_all;
        s.peer_name = self.peer_name.trim().to_string();
        s.messenger_enabled = self.messenger_enabled;
        s.messenger_port = parse_port(&self.messenger_port, "Messenger port", 1024, 65535)?;
        s.messenger_notify = self.messenger_notify;
        s.router_address = self.router_address.trim().to_string();
        s.router_username = self.router_username.trim().to_string();
        s.router_wan_interface = if self.router_wan_interface.trim().is_empty() {
            "auto".into()
        } else {
            self.router_wan_interface.trim().to_string()
        };
        if !self.router_password.is_empty() {
            s.router_password = self.router_password.clone();
        } else if self.clear_router_password {
            s.router_password.clear();
        }
        s.manage_router = self.manage_router;
        let interval: u32 = self
            .interval
            .trim()
            .parse()
            .map_err(|_| "Check interval must be a number".to_string())?;
        s.interval = interval.max(15);
        s.theme = self.theme.as_setting().into();
        s.language = self.language.as_setting().into();
        Ok(s)
    }
}

fn parse_port(value: &str, label: &str, min: u16, max: u16) -> Result<u16, String> {
    let parsed: u32 = value
        .trim()
        .parse()
        .map_err(|_| format!("{label} must be a number"))?;
    if parsed < min as u32 || parsed > max as u32 {
        return Err(format!("{label} must be between {min} and {max}"));
    }
    Ok(parsed as u16)
}

#[derive(Debug, Clone)]
pub struct CallView {
    pub id: String,
    pub peer: String,
    pub peer_name: String,
    pub outgoing: bool,
    pub state: String,
    pub started_at: Option<Instant>,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct ScreenView {
    pub id: String,
    pub peer: String,
    pub peer_name: String,
    pub outgoing: bool,
    pub state: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct FileProg {
    pub id: String,
    pub from: String,
    pub name: String,
    pub sent: u64,
    pub total: u64,
}

#[derive(Debug, Clone)]
pub struct RouterOpenOutcome {
    pub result: router::PortResult,
    pub guide: GuideData,
}

#[derive(Debug, Clone)]
pub struct IpRefreshPayload {
    pub result: engine::RefreshResult,
    pub dash: Result<DashData, String>,
}

#[derive(Debug, Clone)]
pub struct RefreshAllPayload {
    pub ip: engine::RefreshResult,
    pub dash: Result<DashData, String>,
    pub probe_requested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostAction {
    Start,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestAction {
    Join,
    Leave,
    Change,
    Reconnect,
}

#[derive(Debug, Clone)]
pub struct MessengerSync {
    pub role: String,
    pub self_public: String,
    pub contacts: Vec<Contact>,
    pub history: Vec<ChatMessage>,
}

#[derive(Debug, Clone)]
pub enum Message {
    ToastExpired(u64),
    Navigate(Page),
    ToggleLang,
    ToggleTheme,
    RefreshAll,
    RefreshIp,
    DashLoaded(Result<Box<DashData>, String>),
    IpRefreshed(Box<IpRefreshPayload>),
    AllRefreshed(Box<RefreshAllPayload>),
    HostStart,
    HostStop,
    HostDone {
        action: HostAction,
        result: Result<engine::ApplyResult, String>,
    },
    PeerNameChanged(String),
    PeerIpChanged(String),
    PeerAdd,
    PeerToggle {
        id: String,
        enabled: bool,
    },
    PeerRemove {
        id: String,
        name: String,
    },
    PeerCode {
        id: String,
    },
    CodeEndpointChanged(String),
    Copy(String),
    OpenUrl(String),
    OpenBundle,
    JoinAction(text_editor::Action),
    JoinPickFile,
    JoinFileLoaded(Result<Option<String>, String>),
    JoinSubmit,
    GuestDone {
        action: GuestAction,
        result: Result<String, String>,
    },
    GuestChangeInput(String),
    GuestChange,
    GuestReconnect,
    EndpointInputChanged(String),
    EndpointApply,
    GuestLeave,
    FirewallProbe,
    FirewallProbeDone {
        probe: Option<Probe>,
        error: String,
        manager: String,
    },
    FirewallApply,
    FirewallApplyDone(Box<engine::ApplyResult>),
    RouterOpen,
    RouterOpenDone(Box<RouterOpenOutcome>),
    RouterGuide,
    RouterGuideDone(Box<GuideData>),
    RouterCheck,
    RouterCheckDone(Box<router::RouterCheck>),
    CloseModal,
    ConfirmAccept,
    SettingsField {
        key: SettingKey,
        value: String,
    },
    SettingsToggle {
        key: BoolKey,
        value: bool,
    },
    SettingsTheme(ThemeMode),
    SettingsLanguage(Lang),
    SettingsSave,
    SettingsReset,
    MessengerStart,
    MessengerStop,
    MessengerStarted(Result<(), String>),
    MessengerStopped,
    MessengerEvent(MessengerEvent),
    MessengerSynced(Box<MessengerSync>),
    MessengerAutoStart,
    ChatInputChanged(String),
    ChatSend,
    SelectTarget(String),
    StartCall,
    AcceptCall(String),
    DeclineCall(String),
    EndCall(String),
    StartScreen,
    AcceptScreen(String),
    DeclineScreen(String),
    StopScreen(String),
    PickFile,
    FileSendDone(Result<String, String>),
    OpenReceived,
}

static GLOBAL_QUEUE: OnceLock<Arc<Mutex<Vec<Message>>>> = OnceLock::new();
static GLOBAL_NOTIFY: OnceLock<Arc<tokio::sync::Notify>> = OnceLock::new();
static DASH_STAMP: AtomicU64 = AtomicU64::new(0);

fn global_queue() -> Arc<Mutex<Vec<Message>>> {
    GLOBAL_QUEUE
        .get_or_init(|| Arc::new(Mutex::new(Vec::new())))
        .clone()
}

fn global_notify() -> Arc<tokio::sync::Notify> {
    GLOBAL_NOTIFY
        .get_or_init(|| Arc::new(tokio::sync::Notify::new()))
        .clone()
}

fn push_message(queue: &Arc<Mutex<Vec<Message>>>, message: Message) {
    if let Ok(mut guard) = queue.lock() {
        guard.push(message);
    }
    global_notify().notify_one();
}

pub struct App {
    pub lang: Lang,
    pub theme_mode: ThemeMode,
    pub page: Page,
    pub info: AppInfo,
    pub settings: Settings,
    pub host_state: State,
    pub snap: engine::Snapshot,
    pub guest_profile: GuestProfile,
    pub guest_tunnel: guest::TunnelState,
    pub firewall_manager: String,
    pub planned_rules: Vec<String>,
    pub port_info: PortInfo,
    pub root_probe: Option<Probe>,
    pub root_error: String,
    pub firewall_apply: Option<engine::ApplyResult>,
    pub loading: bool,
    pub dash_loaded: bool,
    pub busy: Option<String>,
    pub toast: Option<Toast>,
    pub modal: Option<Modal>,
    pub peer_name_input: String,
    pub peer_ip_input: String,
    pub join_content: text_editor::Content,
    pub guest_change_input: String,
    pub endpoint_input: String,
    pub endpoint_dirty: bool,
    pub settings_draft: SettingsDraft,
    pub settings_dirty: bool,
    pub router_check: Option<router::RouterCheck>,
    pub router_check_busy: bool,
    pub messenger_slot: Arc<Mutex<Option<Arc<Messenger>>>>,
    pub messenger_running: bool,
    pub messenger_starting: bool,
    pub messenger_role: String,
    pub self_public: String,
    pub contacts: Vec<Contact>,
    pub history: Vec<ChatMessage>,
    pub selected_target: String,
    pub chat_input: String,
    pub file_progress: HashMap<String, FileProg>,
    pub call: Option<CallView>,
    pub screen: Option<ScreenView>,
    pub screen_frame: Option<image::Handle>,
    pub outgoing_call_id: Option<String>,
    pub outgoing_screen_id: Option<String>,
    pub queue: Arc<Mutex<Vec<Message>>>,
    last_dash_refresh: Arc<Mutex<Instant>>,
    last_messenger_attempt: Option<Instant>,
    next_toast_id: u64,
    pub unread: usize,
}

impl App {
    pub fn new() -> Self {
        let settings = Settings::load();
        let host_state = State::load();
        let lang = Lang::from_setting(&settings.language);
        let theme_mode = ThemeMode::from_setting(&settings.theme);
        let draft = SettingsDraft::from_settings(&settings);
        let queue = global_queue();
        let app = App {
            lang,
            theme_mode,
            page: Page::Dashboard,
            info: app_info(),
            settings: settings.clone(),
            host_state,
            snap: engine::Snapshot::default(),
            guest_profile: GuestProfile::default(),
            guest_tunnel: guest::TunnelState::default(),
            firewall_manager: String::new(),
            planned_rules: Vec::new(),
            port_info: PortInfo::default(),
            root_probe: None,
            root_error: String::new(),
            firewall_apply: None,
            loading: true,
            dash_loaded: false,
            busy: None,
            toast: None,
            modal: None,
            peer_name_input: String::new(),
            peer_ip_input: String::new(),
            join_content: text_editor::Content::new(),
            guest_change_input: String::new(),
            endpoint_input: String::new(),
            endpoint_dirty: false,
            settings_draft: draft,
            settings_dirty: false,
            router_check: None,
            router_check_busy: false,
            messenger_slot: Arc::new(Mutex::new(None)),
            messenger_running: false,
            messenger_starting: false,
            messenger_role: String::new(),
            self_public: String::new(),
            contacts: Vec::new(),
            history: Vec::new(),
            selected_target: "all".into(),
            chat_input: String::new(),
            file_progress: HashMap::new(),
            call: None,
            screen: None,
            screen_frame: None,
            outgoing_call_id: None,
            outgoing_screen_id: None,
            queue,
            last_dash_refresh: Arc::new(Mutex::new(Instant::now())),
            last_messenger_attempt: None,
            next_toast_id: 1,
            unread: 0,
        };
        app.spawn_dash_refresh();
        app
    }

    pub fn spawn<F>(&self, f: F)
    where
        F: FnOnce() -> Message + Send + 'static,
    {
        let queue = self.queue.clone();
        std::thread::spawn(move || {
            let message = f();
            push_message(&queue, message);
        });
    }

    pub fn spawn_dash_refresh(&self) {
        self.spawn(|| match load_dash_data() {
            Ok(data) => Message::DashLoaded(Ok(Box::new(data))),
            Err(error) => Message::DashLoaded(Err(error)),
        });
    }

    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        let until = Instant::now()
            + Duration::from_millis(if kind == ToastKind::Bad { 6000 } else { 3800 });
        self.toast = Some(Toast {
            id,
            text: text.into(),
            kind,
            until,
        });
        let queue = self.queue.clone();
        std::thread::spawn(move || {
            let now = Instant::now();
            if until > now {
                std::thread::sleep(until - now);
            }
            push_message(&queue, Message::ToastExpired(id));
        });
    }

    pub fn current_checks(&self) -> Vec<Check> {
        let mut snap = self.snap.clone();
        snap.root = self.root_probe.clone();
        snap.root_error = self.root_error.clone();
        diagnose::checks(&self.settings, &self.host_state, &snap, &self.port_info)
    }

    pub fn headline(&self) -> (String, String) {
        diagnose::headline(&self.current_checks())
    }

    pub fn platform_label(&self) -> String {
        if cfg!(windows) {
            t(self.lang, "Windows (Beta)", "ویندوز (بتا)")
        } else if cfg!(target_os = "macos") {
            t(self.lang, "macOS", "مک‌اواس")
        } else {
            t(self.lang, "Linux", "لینوکس")
        }
    }

    pub fn messenger(&self) -> Option<Arc<Messenger>> {
        self.messenger_slot.lock().ok().and_then(|g| g.clone())
    }

    fn apply_dash(&mut self, data: DashData) {
        DASH_STAMP.store(dash_fingerprint(&data), Ordering::Relaxed);
        self.settings = data.settings.clone();
        self.host_state = data.host_state.clone();
        self.snap = data.snap;
        self.snap.root = self.root_probe.clone();
        self.snap.root_error = self.root_error.clone();
        self.guest_profile = data.guest_profile;
        self.guest_tunnel = data.guest_tunnel;
        self.firewall_manager = data.firewall_manager;
        self.planned_rules = data.planned_rules;
        self.loading = false;
        self.dash_loaded = true;
        if !self.endpoint_dirty {
            let endpoint = if !self.host_state.endpoint.is_empty() {
                self.host_state.endpoint.clone()
            } else {
                self.snap.public.ip.clone()
            };
            self.endpoint_input = endpoint;
        }
        if !self.settings_dirty {
            self.settings_draft = SettingsDraft::from_settings(&self.settings);
            self.lang = Lang::from_setting(&self.settings.language);
            self.theme_mode = ThemeMode::from_setting(&self.settings.theme);
        }
    }

    fn stop_messenger(&mut self) {
        let messenger = self.messenger_slot.lock().ok().and_then(|mut g| g.take());
        if let Some(m) = messenger {
            m.stop();
        }
        self.messenger_running = false;
        self.messenger_starting = false;
        self.call = None;
        self.screen = None;
        self.screen_frame = None;
        self.file_progress.clear();
    }

    fn spawn_messenger_start(&mut self) {
        if self.messenger_running || self.messenger_starting {
            return;
        }
        if !self.settings.messenger_enabled {
            return;
        }
        self.messenger_starting = true;
        self.last_messenger_attempt = Some(Instant::now());
        let slot = self.messenger_slot.clone();
        let queue = self.queue.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let settings = Settings::load();
                let host_state = State::load();
                let identity = messenger::active_identity(&settings, &host_state)?;
                let (tx, rx) = mpsc::channel::<MessengerEvent>();
                let messenger = Messenger::start(identity, tx)?;
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(Arc::new(messenger));
                }
                let event_queue = queue.clone();
                std::thread::spawn(move || {
                    while let Ok(event) = rx.recv() {
                        push_message(&event_queue, Message::MessengerEvent(event));
                    }
                });
                Ok(())
            })();
            push_message(&queue, Message::MessengerStarted(result));
        });
    }

    fn apply_messenger_data(&mut self, sync: MessengerSync) {
        self.messenger_running = true;
        self.messenger_starting = false;
        self.messenger_role = sync.role;
        self.self_public = sync.self_public;
        self.contacts = sync.contacts;
        let mut history = sync.history;
        if history.len() > 400 {
            let start = history.len() - 400;
            history = history.split_off(start);
        }
        self.history = history;
    }

    fn refresh_messenger_data(&mut self) {
        if let Some(m) = self.messenger() {
            let (_, sync) = messenger_snapshot(&m);
            self.apply_messenger_data(sync);
        } else if self.messenger_running {
            self.messenger_running = false;
        }
    }

    fn handle_messenger_event(&mut self, event: MessengerEvent) {
        match event {
            MessengerEvent::State {
                running,
                role,
                self_public,
                contacts,
                ..
            } => {
                self.messenger_running = running;
                self.messenger_starting = false;
                self.messenger_role = role;
                if !self_public.is_empty() {
                    self.self_public = self_public;
                }
                self.contacts = contacts;
            }
            MessengerEvent::Message { message } => {
                if !self.history.iter().any(|m| m.id == message.id) {
                    let mine = message.mine;
                    let from_name = if message.from_name.is_empty() {
                        self.contact_name(&message.from)
                    } else {
                        message.from_name.clone()
                    };
                    let kind = message.kind.clone();
                    let text = message.text.clone();
                    self.history.push(message);
                    if !mine && self.page != Page::Messenger {
                        self.unread += 1;
                        if self.settings.messenger_notify {
                            let preview = if kind == "file" {
                                format!("{}: {}", from_name, text)
                            } else {
                                format!("{from_name}: {text}")
                            };
                            self.toast(preview, ToastKind::Info);
                        }
                    }
                }
            }
            MessengerEvent::FileProgress {
                id,
                from,
                name,
                sent,
                total,
            } => {
                self.file_progress.insert(
                    id.clone(),
                    FileProg {
                        id,
                        from,
                        name,
                        sent,
                        total,
                    },
                );
            }
            MessengerEvent::FileReceived {
                id,
                from_name,
                name,
                path,
                ..
            } => {
                self.file_progress.remove(&id);
                self.toast(
                    t(
                        self.lang,
                        &format!("File {name} from {from_name} saved to {path}"),
                        &format!("فایل {name} از {from_name} دریافت شد و در {path} ذخیره شد"),
                    ),
                    ToastKind::Good,
                );
                self.refresh_messenger_data();
            }
            MessengerEvent::FileSent { id } => {
                self.file_progress.remove(&id);
                if let Some(msg) = self.history.iter_mut().find(|m| m.id == id) {
                    msg.file_sent = true;
                }
                self.refresh_messenger_data();
            }
            MessengerEvent::FileError { id, error } => {
                self.file_progress.remove(&id);
                self.toast(
                    t(
                        self.lang,
                        &format!("File error: {error}"),
                        &format!("خطای فایل: {error}"),
                    ),
                    ToastKind::Bad,
                );
            }
            MessengerEvent::CallState {
                id,
                state,
                peer,
                peer_name,
                detail,
            } => self.handle_call_state(id, state, peer, peer_name, detail),
            MessengerEvent::ScreenState {
                id,
                state,
                peer,
                peer_name,
                detail,
            } => self.handle_screen_state(id, state, peer, peer_name, detail),
            MessengerEvent::ScreenFrame { id, jpeg, .. } => {
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(jpeg.as_bytes())
                {
                    self.screen_frame = Some(image::Handle::from_bytes(bytes));
                }
                let _ = id;
            }
            MessengerEvent::Log { .. } => {}
        }
    }

    fn contact_name(&self, public_key: &str) -> String {
        if let Some(c) = self.contacts.iter().find(|c| c.public == public_key) {
            if !c.name.is_empty() {
                return c.name.clone();
            }
        }
        if let Some(p) = self.snap.peers.iter().find(|p| p.id == public_key) {
            return p.name.clone();
        }
        if public_key == self.self_public {
            return t(self.lang, "You", "تو");
        }
        format!(
            "{} {}",
            t(self.lang, "Device", "دستگاه"),
            public_key.chars().take(8).collect::<String>()
        )
    }

    fn handle_call_state(
        &mut self,
        id: String,
        state: String,
        peer: String,
        peer_name: String,
        detail: String,
    ) {
        let is_outgoing = self.outgoing_call_id.as_deref() == Some(id.as_str());
        let name = if peer_name.is_empty() {
            self.contact_name(&peer)
        } else {
            peer_name.clone()
        };
        if state == "ringing" {
            self.call = Some(CallView {
                id,
                peer,
                peer_name: name,
                outgoing: is_outgoing,
                state: state.clone(),
                started_at: None,
                detail,
            });
        } else if state == "active" {
            self.outgoing_call_id = None;
            let started = self
                .call
                .as_ref()
                .filter(|c| c.id == id)
                .and_then(|c| c.started_at)
                .or_else(|| Some(Instant::now()));
            self.call = Some(CallView {
                id,
                peer,
                peer_name: name,
                outgoing: is_outgoing,
                state,
                started_at: started,
                detail,
            });
            self.toast(
                t(self.lang, "Voice call connected", "تماس صوتی برقرار شد"),
                ToastKind::Good,
            );
        } else {
            if self.call.as_ref().map(|c| c.id == id).unwrap_or(false) {
                self.call = None;
            }
            if self.outgoing_call_id.as_deref() == Some(id.as_str()) {
                self.outgoing_call_id = None;
            }
            if state == "declined" {
                let msg = t(self.lang, "Call declined", "تماس رد شد");
                self.toast(
                    if detail.is_empty() {
                        msg
                    } else {
                        format!("{msg}: {detail}")
                    },
                    ToastKind::Warn,
                );
            } else if state == "error" {
                self.toast(
                    t(
                        self.lang,
                        &format!("Call error: {detail}"),
                        &format!("خطای تماس: {detail}"),
                    ),
                    ToastKind::Bad,
                );
            } else if !detail.is_empty() && detail != "ended" {
                self.toast(
                    t(
                        self.lang,
                        &format!("Call ended: {detail}"),
                        &format!("تماس پایان یافت: {detail}"),
                    ),
                    ToastKind::Info,
                );
            }
        }
    }

    fn handle_screen_state(
        &mut self,
        id: String,
        state: String,
        peer: String,
        peer_name: String,
        detail: String,
    ) {
        let is_outgoing = self.outgoing_screen_id.as_deref() == Some(id.as_str());
        let name = if peer_name.is_empty() {
            self.contact_name(&peer)
        } else {
            peer_name.clone()
        };
        if state == "ringing" {
            self.screen = Some(ScreenView {
                id,
                peer,
                peer_name: name,
                outgoing: is_outgoing,
                state: state.clone(),
                detail,
            });
        } else if state == "active" {
            self.outgoing_screen_id = None;
            self.screen = Some(ScreenView {
                id,
                peer,
                peer_name: name,
                outgoing: is_outgoing,
                state,
                detail,
            });
        } else {
            if self.screen.as_ref().map(|s| s.id == id).unwrap_or(false) {
                self.screen = None;
                self.screen_frame = None;
            }
            if self.outgoing_screen_id.as_deref() == Some(id.as_str()) {
                self.outgoing_screen_id = None;
            }
            if state == "declined" {
                self.toast(
                    t(self.lang, "Screen share declined", "اشتراک صفحه رد شد"),
                    ToastKind::Warn,
                );
            } else if state == "error" {
                self.toast(
                    t(
                        self.lang,
                        &format!("Screen share error: {detail}"),
                        &format!("خطای اشتراک صفحه: {detail}"),
                    ),
                    ToastKind::Bad,
                );
            } else if !detail.is_empty() && detail != "stopped" && detail != "ended" {
                self.toast(
                    t(
                        self.lang,
                        &format!("Screen share ended: {detail}"),
                        &format!("اشتراک صفحه پایان یافت: {detail}"),
                    ),
                    ToastKind::Info,
                );
            }
        }
    }

    fn open_peer_code(&mut self, peer_id: &str) {
        let settings = Settings::load();
        let state = State::load();
        let Some(peer) = state.peer(peer_id).cloned() else {
            self.toast(
                t(self.lang, "Person not found", "فرد پیدا نشد"),
                ToastKind::Bad,
            );
            return;
        };
        let endpoint = if !state.endpoint.is_empty() {
            state.endpoint.clone()
        } else if !self.snap.public.ip.is_empty() {
            self.snap.public.ip.clone()
        } else {
            String::new()
        };
        let code = match engine::profile_code(&settings, &state, &peer, &endpoint) {
            Ok(code) => code,
            Err(error) => {
                self.toast(tr_core(self.lang, &error), ToastKind::Bad);
                return;
            }
        };
        self.modal = Some(Modal::Code(CodeModal {
            peer_id: peer.id.clone(),
            peer_name: peer.name.clone(),
            endpoint,
            code,
            error: String::new(),
        }));
    }

    fn update_code_endpoint(&mut self, endpoint: String) {
        let Some(Modal::Code(modal)) = &self.modal else {
            return;
        };
        let peer_id = modal.peer_id.clone();
        let settings = Settings::load();
        let state = State::load();
        let Some(peer) = state.peer(&peer_id).cloned() else {
            return;
        };
        let endpoint = endpoint.trim().to_string();
        let (code, error) = if endpoint.is_empty() {
            (
                String::new(),
                t(
                    self.lang,
                    "Enter the host address",
                    "آدرس میزبان را وارد کن",
                ),
            )
        } else {
            match engine::profile_code(&settings, &state, &peer, &endpoint) {
                Ok(code) => (code, String::new()),
                Err(error) => (String::new(), tr_core(self.lang, &error)),
            }
        };
        if let Some(Modal::Code(modal)) = &mut self.modal {
            modal.endpoint = endpoint;
            modal.code = code;
            modal.error = error;
        }
    }

    fn apply_endpoint(&mut self) {
        let endpoint = self.endpoint_input.trim().to_string();
        let mut settings = Settings::load();
        let mut state = State::load();
        match engine::set_endpoint(&mut settings, &mut state, &endpoint) {
            Ok(result) => {
                self.endpoint_dirty = false;
                self.endpoint_input = result.new_ip.clone();
                self.toast(
                    t(
                        self.lang,
                        &format!(
                            "Host address updated to {}. Configs and codes now use it.",
                            result.new_ip
                        ),
                        &format!(
                            "آدرس میزبان روی {} تنظیم شد؛ کانفیگ‌ها و کدها به‌روز شدند.",
                            result.new_ip
                        ),
                    ),
                    ToastKind::Good,
                );
                self.spawn_dash_refresh();
            }
            Err(error) => self.toast(tr_core(self.lang, &error), ToastKind::Bad),
        }
    }

    fn save_settings(&mut self) {
        let existing = Settings::load();
        let was_running = self.messenger_running;
        match self.settings_draft.to_settings(&existing) {
            Ok(new) => {
                let affects_messenger = new.interface != existing.interface
                    || new.port != existing.port
                    || new.subnet != existing.subnet
                    || new.host_ip != existing.host_ip
                    || new.peer_name != existing.peer_name
                    || new.messenger_enabled != existing.messenger_enabled
                    || new.messenger_port != existing.messenger_port;
                new.save();
                self.settings = new.clone();
                self.settings_draft = SettingsDraft::from_settings(&new);
                self.settings_dirty = false;
                self.lang = Lang::from_setting(&new.language);
                self.theme_mode = ThemeMode::from_setting(&new.theme);
                if affects_messenger && was_running {
                    self.stop_messenger();
                    self.last_messenger_attempt = None;
                }
                self.toast(
                    t(self.lang, "Settings saved", "تنظیمات ذخیره شد"),
                    ToastKind::Good,
                );
                self.spawn_dash_refresh();
            }
            Err(error) => self.toast(tr_core(self.lang, &error), ToastKind::Bad),
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ToastExpired(id) => {
                if self.toast.as_ref().is_some_and(|toast| toast.id == id) {
                    self.toast = None;
                }
                Task::none()
            }
            Message::Navigate(page) => {
                self.modal = None;
                self.page = page;
                if page == Page::Settings && !self.settings_dirty {
                    self.settings_draft = SettingsDraft::from_settings(&self.settings);
                }
                if page == Page::Messenger {
                    self.unread = 0;
                }
                Task::none()
            }
            Message::ToggleLang => {
                self.lang = self.lang.toggle();
                self.settings.language = self.lang.as_setting().into();
                self.settings.save();
                self.settings_draft.language = self.lang;
                let msg = t(
                    self.lang,
                    "Language changed to English",
                    "زبان به فارسی تغییر کرد",
                );
                self.toast(msg, ToastKind::Good);
                Task::none()
            }
            Message::ToggleTheme => {
                self.theme_mode = self.theme_mode.toggled();
                self.settings.theme = self.theme_mode.as_setting().into();
                self.settings.save();
                self.settings_draft.theme = self.theme_mode;
                Task::none()
            }
            Message::RefreshAll => {
                if self.busy.is_some() {
                    return Task::none();
                }
                let want_root = self.root_probe.is_some() || self.page == Page::Diagnostics;
                self.busy = Some(if want_root {
                    t(
                        self.lang,
                        "Refreshing (administrator prompt may appear)…",
                        "در حال به‌روزرسانی (ممکن است پنجرهٔ رمز مدیر بیاید)…",
                    )
                } else {
                    t(self.lang, "Refreshing…", "در حال به‌روزرسانی…")
                });
                let queue = self.queue.clone();
                std::thread::spawn(move || {
                    let mut settings = Settings::load();
                    let mut state = State::load();
                    let ip = engine::refresh_public_ip(&mut settings, &mut state);
                    let _ = hostops::firewall_manager_refresh();
                    let dash = load_dash_data_with(want_root);
                    push_message(
                        &queue,
                        Message::AllRefreshed(Box::new(RefreshAllPayload {
                            ip,
                            dash,
                            probe_requested: want_root,
                        })),
                    );
                });
                Task::none()
            }
            Message::RefreshIp => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.busy = Some(t(
                    self.lang,
                    "Checking public IP…",
                    "در حال بررسی IP عمومی…",
                ));
                let queue = self.queue.clone();
                std::thread::spawn(move || {
                    let mut settings = Settings::load();
                    let mut state = State::load();
                    let result = engine::refresh_public_ip(&mut settings, &mut state);
                    let _ = hostops::firewall_manager_refresh();
                    let dash = load_dash_data();
                    push_message(
                        &queue,
                        Message::IpRefreshed(Box::new(IpRefreshPayload { result, dash })),
                    );
                });
                Task::none()
            }
            Message::DashLoaded(result) => {
                match result {
                    Ok(data) => {
                        self.apply_dash(*data);
                        if self.loading {
                            self.loading = false;
                        }
                    }
                    Err(error) => {
                        self.loading = false;
                        self.toast(
                            t(
                                self.lang,
                                &format!("Could not load status: {error}"),
                                &format!("دریافت وضعیت ممکن نشد: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                    }
                }
                Task::none()
            }
            Message::IpRefreshed(payload) => {
                self.busy = None;
                let result = payload.result;
                match payload.dash {
                    Ok(dash) => self.apply_dash(dash),
                    Err(error) => {
                        self.toast(
                            t(
                                self.lang,
                                &format!("Could not load status: {error}"),
                                &format!("دریافت وضعیت ممکن نشد: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                        return Task::none();
                    }
                }
                if !result.ok {
                    let reason = tr_core(self.lang, &result.error);
                    self.toast(
                        t(
                            self.lang,
                            &format!("Public IP check failed: {reason}"),
                            &format!("بررسی IP عمومی ناموفق بود: {reason}"),
                        ),
                        ToastKind::Bad,
                    );
                } else if result.endpoint_skipped {
                    let names = if result.vpn_detected.is_empty() {
                        "VPN".to_string()
                    } else {
                        result.vpn_detected.join(", ")
                    };
                    self.toast(
                        t(
                            self.lang,
                            &format!(
                                "VPN detected ({names}); the host address was not changed. Turn it off yourself if you want to use your real home IP."
                            ),
                            &format!(
                                "VPN شناسایی شد ({names})؛ آدرس میزبان تغییر نکرد. اگر می‌خواهی IP واقعی خانه استفاده شود، خودت خاموشش کن."
                            ),
                        ),
                        ToastKind::Info,
                    );
                } else if result.changed {
                    self.toast(
                        t(
                            self.lang,
                            &format!(
                                "Public IP updated to {}. Configs and codes now use the new IP.",
                                result.new_ip
                            ),
                            &format!(
                                "IP عمومی روی {} به‌روز شد؛ کانفیگ‌ها و کدها با IP جدید ساخته شدند.",
                                result.new_ip
                            ),
                        ),
                        ToastKind::Good,
                    );
                } else if !result.error.is_empty() {
                    let reason = tr_core(self.lang, &result.error);
                    self.toast(
                        t(
                            self.lang,
                            &format!("Public IP is {} but {reason}", result.new_ip),
                            &format!("IP عمومی {} است اما {reason}", result.new_ip),
                        ),
                        ToastKind::Warn,
                    );
                } else {
                    self.toast(
                        t(
                            self.lang,
                            &format!("Public IP is unchanged: {}", result.new_ip),
                            &format!("IP عمومی تغییری نکرد: {}", result.new_ip),
                        ),
                        ToastKind::Good,
                    );
                }
                Task::none()
            }
            Message::AllRefreshed(payload) => {
                self.busy = None;
                let ip = payload.ip;
                match payload.dash {
                    Ok(dash) => {
                        if payload.probe_requested {
                            self.root_probe = dash.snap.root.clone();
                            self.root_error = dash.snap.root_error.clone();
                        }
                        self.apply_dash(dash);
                    }
                    Err(error) => {
                        self.toast(
                            t(
                                self.lang,
                                &format!("Could not load status: {error}"),
                                &format!("دریافت وضعیت ممکن نشد: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                        return Task::none();
                    }
                }
                let probe_failed = payload.probe_requested
                    && self.root_probe.is_none()
                    && !self.root_error.is_empty();
                let probe_note = if probe_failed {
                    Some(tr_core(self.lang, &self.root_error))
                } else {
                    None
                };
                if ip.endpoint_skipped {
                    let names = if ip.vpn_detected.is_empty() {
                        "VPN".to_string()
                    } else {
                        ip.vpn_detected.join(", ")
                    };
                    let firewall_note = probe_note
                        .as_ref()
                        .map(|note| {
                            t(
                                self.lang,
                                &format!(" Firewall check did not complete: {note}"),
                                &format!(" بررسی فایروال کامل نشد: {note}"),
                            )
                        })
                        .unwrap_or_default();
                    self.toast(
                        t(
                            self.lang,
                            &format!(
                                "Refreshed. VPN detected ({names}); the host address was not changed. Turn it off yourself if you want to use your real home IP.{firewall_note}"
                            ),
                            &format!(
                                "به‌روزرسانی انجام شد. VPN شناسایی شد ({names})؛ آدرس میزبان تغییر نکرد. اگر می‌خواهی IP واقعی خانه استفاده شود، خودت خاموشش کن.{firewall_note}"
                            ),
                        ),
                        ToastKind::Info,
                    );
                } else if !ip.ok {
                    let reason = tr_core(self.lang, &ip.error);
                    let firewall_note = probe_note
                        .as_ref()
                        .map(|note| {
                            t(
                                self.lang,
                                &format!(" Also firewall check did not complete: {note}"),
                                &format!(" همچنین بررسی فایروال کامل نشد: {note}"),
                            )
                        })
                        .unwrap_or_default();
                    self.toast(
                        t(
                            self.lang,
                            &format!("Refreshed, but public IP check failed: {reason}{firewall_note}"),
                            &format!(
                                "به‌روزرسانی انجام شد، اما بررسی IP عمومی ناموفق بود: {reason}{firewall_note}"
                            ),
                        ),
                        ToastKind::Bad,
                    );
                } else if ip.changed {
                    let firewall_note = probe_note
                        .as_ref()
                        .map(|note| {
                            t(
                                self.lang,
                                &format!(" Firewall check did not complete: {note}"),
                                &format!(" بررسی فایروال کامل نشد: {note}"),
                            )
                        })
                        .unwrap_or_default();
                    self.toast(
                        t(
                            self.lang,
                            &format!(
                                "Everything refreshed. Public IP updated to {}; configs and codes rebuilt.{firewall_note}",
                                ip.new_ip
                            ),
                            &format!(
                                "همه‌چیز به‌روز شد. IP عمومی روی {} تغییر کرد؛ کانفیگ‌ها و کدها دوباره ساخته شدند.{firewall_note}",
                                ip.new_ip
                            ),
                        ),
                        if probe_note.is_some() {
                            ToastKind::Warn
                        } else {
                            ToastKind::Good
                        },
                    );
                } else if let Some(note) = probe_note {
                    self.toast(
                        t(
                            self.lang,
                            &format!(
                                "Everything refreshed, but firewall check did not complete: {note}"
                            ),
                            &format!("همه‌چیز به‌روز شد، اما بررسی فایروال کامل نشد: {note}"),
                        ),
                        ToastKind::Warn,
                    );
                } else {
                    self.toast(
                        t(self.lang, "Everything refreshed", "همه‌چیز به‌روز شد"),
                        ToastKind::Good,
                    );
                }
                Task::none()
            }
            Message::HostStart => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.busy = Some(t(
                    self.lang,
                    "Applying hosting settings…",
                    "در حال اعمال تنظیمات میزبانی…",
                ));
                let queue = self.queue.clone();
                std::thread::spawn(move || {
                    let result = (|| -> Result<engine::ApplyResult, String> {
                        let mut settings = Settings::load();
                        let mut host_state = State::load();
                        if !host_state.complete() {
                            host_state = State::generate();
                            host_state.save();
                        }
                        if host_state.enabled_peers().is_empty() {
                            return Err("Add at least one person first".into());
                        }
                        let _ = engine::snapshot(&mut settings, &mut host_state, false);
                        let was_enabled = settings.host_enabled;
                        settings.host_enabled = true;
                        settings.save();
                        let result = engine::apply(&mut settings, &mut host_state, true);
                        if !result.ok {
                            settings.host_enabled = was_enabled;
                            settings.save();
                        }
                        Ok(result)
                    })();
                    push_message(
                        &queue,
                        Message::HostDone {
                            action: HostAction::Start,
                            result,
                        },
                    );
                });
                Task::none()
            }
            Message::HostStop => {
                self.modal = Some(Modal::Confirm(ConfirmModal {
                    kind: ConfirmKind::HostStop,
                    peer_id: String::new(),
                    peer_name: String::new(),
                }));
                Task::none()
            }
            Message::HostDone { action, result } => {
                self.busy = None;
                match result {
                    Ok(apply) => {
                        if let Some(probe) = apply.probe.clone() {
                            self.root_probe = Some(probe.clone());
                            self.root_error.clear();
                            self.snap.root = Some(probe.clone());
                            self.snap.root_error.clear();
                            if !probe.firewall.is_empty() {
                                self.firewall_manager = probe.firewall.clone();
                            }
                        }
                        if apply.ok {
                            if action == HostAction::Start {
                                self.toast(
                                    t(self.lang, "Hosting is on", "میزبانی روشن شد"),
                                    ToastKind::Good,
                                );
                            } else {
                                self.toast(
                                    t(self.lang, "Hosting stopped", "میزبانی متوقف شد"),
                                    ToastKind::Good,
                                );
                            }
                        } else {
                            let message = if apply.error.is_empty() {
                                t(self.lang, "Hosting failed", "میزبانی ناموفق بود").to_string()
                            } else {
                                let error = tr_core(self.lang, &apply.error);
                                t(
                                    self.lang,
                                    &format!("Hosting failed: {error}"),
                                    &format!("میزبانی ناموفق بود: {error}"),
                                )
                            };
                            self.toast(message, ToastKind::Bad);
                        }
                    }
                    Err(error) => {
                        let error = tr_core(self.lang, &error);
                        self.toast(
                            t(
                                self.lang,
                                &format!("Hosting failed: {error}"),
                                &format!("میزبانی ناموفق بود: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                    }
                }
                self.spawn_dash_refresh();
                Task::none()
            }
            Message::PeerNameChanged(value) => {
                self.peer_name_input = value;
                Task::none()
            }
            Message::PeerIpChanged(value) => {
                self.peer_ip_input = value;
                Task::none()
            }
            Message::PeerAdd => {
                let name = self.peer_name_input.trim().to_string();
                if name.is_empty() {
                    self.toast(
                        t(self.lang, "Enter a name first", "اول یک نام وارد کن"),
                        ToastKind::Warn,
                    );
                    return Task::none();
                }
                let settings = Settings::load();
                let mut host_state = State::load();
                if !host_state.complete() {
                    host_state = State::generate();
                }
                let ip = self.peer_ip_input.trim().to_string();
                match host_state.add_peer(&name, &settings.subnet, &settings.host_ip, &ip) {
                    Some(peer) => {
                        let peer_ip = peer.ip.clone();
                        host_state.save();
                        self.peer_name_input.clear();
                        self.peer_ip_input.clear();
                        self.toast(
                            t(
                                self.lang,
                                &format!("Added {name} at {peer_ip}"),
                                &format!("{name} با آدرس {peer_ip} اضافه شد"),
                            ),
                            ToastKind::Good,
                        );
                        self.spawn_dash_refresh();
                    }
                    None => self.toast(
                        t(
                            self.lang,
                            "No free tunnel address left in this subnet",
                            "آدرس آزادی در این زیرشبکه نمانده",
                        ),
                        ToastKind::Bad,
                    ),
                }
                Task::none()
            }
            Message::PeerToggle { id, enabled } => {
                let mut state = State::load();
                if let Some(peer) = state.peer_mut(&id) {
                    peer.enabled = enabled;
                    state.save();
                }
                self.spawn_dash_refresh();
                Task::none()
            }
            Message::PeerRemove { id, name } => {
                self.modal = Some(Modal::Confirm(ConfirmModal {
                    kind: ConfirmKind::PeerRemove,
                    peer_id: id,
                    peer_name: name,
                }));
                Task::none()
            }
            Message::PeerCode { id } => {
                self.open_peer_code(&id);
                Task::none()
            }
            Message::CodeEndpointChanged(value) => {
                self.update_code_endpoint(value);
                Task::none()
            }
            Message::Copy(text) => {
                if text.is_empty() {
                    return Task::none();
                }
                self.toast(t(self.lang, "Copied", "کپی شد"), ToastKind::Good);
                iced::clipboard::write(text)
            }
            Message::OpenUrl(url) => {
                if let Err(error) = open_with_system(&url) {
                    self.toast(error, ToastKind::Bad);
                }
                Task::none()
            }
            Message::OpenBundle => {
                let settings = Settings::load();
                let state = State::load();
                match engine::build_client_bundle(&settings, &state) {
                    Ok(path) => {
                        let parent = path.parent().unwrap_or(&path).to_path_buf();
                        let _ = engine::open_folder(&parent);
                        self.toast(
                            t(
                                self.lang,
                                &format!("Client bundle ready: {}", parent.display()),
                                &format!("بستهٔ کلاینت ساخته شد: {}", parent.display()),
                            ),
                            ToastKind::Good,
                        );
                    }
                    Err(error) => self.toast(tr_core(self.lang, &error), ToastKind::Bad),
                }
                Task::none()
            }
            Message::JoinAction(action) => {
                self.join_content.perform(action);
                Task::none()
            }
            Message::JoinPickFile => {
                let queue = self.queue.clone();
                std::thread::spawn(move || {
                    let result = pick_file("Choose dirin.conf", "Dirin config", &["conf", "txt"])
                        .map(|path| {
                            std::fs::read_to_string(&path)
                                .map_err(|e| format!("Could not read the file: {e}"))
                        })
                        .transpose();
                    push_message(&queue, Message::JoinFileLoaded(result));
                });
                Task::none()
            }
            Message::JoinFileLoaded(result) => {
                match result {
                    Ok(Some(text)) => {
                        self.join_content = text_editor::Content::with_text(text.trim());
                        self.toast(
                            t(
                                self.lang,
                                "File loaded — press Connect",
                                "فایل خوانده شد؛ دکمهٔ «اتصال» را بزن",
                            ),
                            ToastKind::Good,
                        );
                    }
                    Ok(None) => {}
                    Err(error) => self.toast(tr_core(self.lang, &error), ToastKind::Bad),
                }
                Task::none()
            }
            Message::JoinSubmit => {
                let code = self.join_content.text();
                self.start_guest_action(GuestAction::Join, code);
                Task::none()
            }
            Message::GuestReconnect => {
                self.start_guest_action(GuestAction::Reconnect, String::new());
                Task::none()
            }
            Message::GuestChangeInput(value) => {
                self.guest_change_input = value;
                Task::none()
            }
            Message::EndpointInputChanged(value) => {
                self.endpoint_input = value;
                self.endpoint_dirty = true;
                Task::none()
            }
            Message::EndpointApply => {
                self.apply_endpoint();
                Task::none()
            }
            Message::GuestLeave => {
                self.modal = Some(Modal::Confirm(ConfirmModal {
                    kind: ConfirmKind::GuestLeave,
                    peer_id: String::new(),
                    peer_name: String::new(),
                }));
                Task::none()
            }
            Message::GuestChange => {
                let code = self.guest_change_input.trim().to_string();
                if code.is_empty() {
                    self.toast(
                        t(
                            self.lang,
                            "Enter the new code or address",
                            "کد یا آدرس تازه را وارد کن",
                        ),
                        ToastKind::Warn,
                    );
                    return Task::none();
                }
                self.guest_change_input.clear();
                self.start_guest_action(GuestAction::Change, code);
                Task::none()
            }
            Message::GuestDone { action, result } => {
                self.busy = None;
                match result {
                    Ok(detail) => {
                        let text = match action {
                            GuestAction::Join | GuestAction::Reconnect => t(
                                self.lang,
                                &format!("Connected to {detail}"),
                                &format!("به {detail} وصل شدی"),
                            ),
                            GuestAction::Leave => t(self.lang, "Disconnected", "اتصال قطع شد"),
                            GuestAction::Change => t(
                                self.lang,
                                &format!("Host address changed to {detail} and reconnected"),
                                &format!("آدرس میزبان روی {detail} تغییر کرد و دوباره وصل شد"),
                            ),
                        };
                        self.toast(text, ToastKind::Good);
                        if matches!(
                            action,
                            GuestAction::Join | GuestAction::Reconnect | GuestAction::Change
                        ) {
                            self.join_content = text_editor::Content::new();
                        }
                    }
                    Err(error) => {
                        let error = tr_core(self.lang, &error);
                        self.toast(
                            t(
                                self.lang,
                                &format!("Connection failed: {error}"),
                                &format!("اتصال ناموفق بود: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                    }
                }
                self.spawn_dash_refresh();
                Task::none()
            }
            Message::FirewallProbe => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.firewall_apply = None;
                self.busy = Some(t(
                    self.lang,
                    "Checking firewall (administrator prompt may appear)…",
                    "در حال بررسی فایروال (ممکن است پنجرهٔ رمز مدیر بیاید)…",
                ));
                let queue = self.queue.clone();
                std::thread::spawn(move || {
                    let mut settings = Settings::load();
                    let mut host_state = State::load();
                    let snap = engine::snapshot(&mut settings, &mut host_state, true);
                    let manager = hostops::firewall_manager();
                    let message = Message::FirewallProbeDone {
                        probe: snap.root,
                        error: snap.root_error,
                        manager,
                    };
                    push_message(&queue, message);
                });
                Task::none()
            }
            Message::FirewallProbeDone {
                probe,
                error,
                manager,
            } => {
                self.busy = None;
                let ok = probe.is_some();
                self.root_probe = probe.clone();
                self.root_error = error.clone();
                self.snap.root = probe;
                self.snap.root_error = error.clone();
                self.firewall_manager = manager;
                if ok {
                    self.toast(
                        t(
                            self.lang,
                            "Firewall check completed",
                            "بررسی فایروال انجام شد",
                        ),
                        ToastKind::Good,
                    );
                } else {
                    let reason = tr_core(self.lang, &error);
                    self.toast(
                        t(
                            self.lang,
                            &format!("Firewall check failed: {reason}"),
                            &format!("بررسی فایروال انجام نشد: {reason}"),
                        ),
                        ToastKind::Warn,
                    );
                }
                Task::none()
            }
            Message::FirewallApply => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.busy = Some(t(
                    self.lang,
                    "Applying firewall rules (administrator prompt may appear)…",
                    "در حال اعمال قوانین فایروال (ممکن است پنجرهٔ رمز مدیر بیاید)…",
                ));
                self.firewall_apply = None;
                let queue = self.queue.clone();
                std::thread::spawn(move || {
                    let result = (|| -> engine::ApplyResult {
                        let mut settings = Settings::load();
                        let mut host_state = State::load();
                        if !host_state.complete() {
                            host_state = State::generate();
                            host_state.save();
                        }
                        if host_state.enabled_peers().is_empty() {
                            let mut result = engine::ApplyResult::default();
                            result.ok = false;
                            result.error = "Add at least one person first".into();
                            return result;
                        }
                        let _ = engine::snapshot(&mut settings, &mut host_state, false);
                        let was_enabled = settings.host_enabled;
                        settings.host_enabled = true;
                        settings.save();
                        let result = engine::apply(&mut settings, &mut host_state, false);
                        if !result.ok && result.probe.is_none() {
                            settings.host_enabled = was_enabled;
                            settings.save();
                        }
                        result
                    })();
                    push_message(&queue, Message::FirewallApplyDone(Box::new(result)));
                });
                Task::none()
            }
            Message::FirewallApplyDone(result) => {
                self.busy = None;
                let result = *result;
                if let Some(probe) = result.probe.clone() {
                    self.root_probe = Some(probe.clone());
                    self.root_error.clear();
                    self.snap.root = Some(probe.clone());
                    self.snap.root_error.clear();
                    if !probe.firewall.is_empty() {
                        self.firewall_manager = probe.firewall.clone();
                    }
                }
                if result.ok {
                    self.toast(
                        t(
                            self.lang,
                            "Firewall rules applied",
                            "قوانین فایروال اعمال شد",
                        ),
                        ToastKind::Good,
                    );
                } else {
                    let reason = tr_core(self.lang, &result.error);
                    self.toast(
                        t(
                            self.lang,
                            &format!("Could not apply firewall rules: {reason}"),
                            &format!("اعمال قوانین فایروال ممکن نشد: {reason}"),
                        ),
                        ToastKind::Bad,
                    );
                }
                self.firewall_apply = Some(result);
                self.spawn_dash_refresh();
                Task::none()
            }
            Message::RouterOpen => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.busy = Some(t(self.lang, "Checking the router…", "در حال بررسی روتر…"));
                let queue = self.queue.clone();
                let public_ip = self.snap.public.ip.clone();
                std::thread::spawn(move || {
                    let settings = Settings::load();
                    let port = settings.port;
                    let result = router::open_port(port);
                    let local = netinfo::local_net();
                    let addr = if local.gateway.is_empty() {
                        settings.router_address.clone()
                    } else {
                        local.gateway.clone()
                    };
                    let guess = router::RouterGuess {
                        address: addr.clone(),
                        brand: result.brand.clone(),
                        model: result.model.clone(),
                        login: result.login.clone(),
                    };
                    let guide = build_guide(&addr, port, &local, &guess, &public_ip);
                    push_message(
                        &queue,
                        Message::RouterOpenDone(Box::new(RouterOpenOutcome { result, guide })),
                    );
                });
                Task::none()
            }
            Message::RouterOpenDone(outcome) => {
                self.busy = None;
                let RouterOpenOutcome { result, guide } = *outcome;
                self.port_info = PortInfo {
                    tried: true,
                    opened: result.ok,
                    method: result.method.clone(),
                    router: result.router.clone(),
                    reason: result.reason.clone(),
                    detail: result.detail.clone(),
                    steps: result.steps.clone(),
                };
                if result.ok {
                    self.modal = None;
                    self.toast(
                        t(
                            self.lang,
                            &format!(
                                "Port {} was opened on the router ({})",
                                guide.port,
                                if result.method.is_empty() {
                                    "automatic".into()
                                } else {
                                    result.method.clone()
                                }
                            ),
                            &format!(
                                "پورت {} روی روتر باز شد ({})",
                                guide.port,
                                if result.method.is_empty() {
                                    "خودکار".into()
                                } else {
                                    result.method.clone()
                                }
                            ),
                        ),
                        ToastKind::Good,
                    );
                } else {
                    let reason = i18n::router_reason(self.lang, &result.reason);
                    self.toast(
                        t(
                            self.lang,
                            &format!("Automatic port opening failed: {reason}"),
                            &format!("بازکردن خودکار پورت جواب نداد: {reason}"),
                        ),
                        ToastKind::Warn,
                    );
                    self.modal = Some(Modal::Guide(GuideModal {
                        loading: false,
                        failed_reason: result.reason.clone(),
                        data: Some(guide),
                    }));
                }
                self.spawn_dash_refresh();
                Task::none()
            }
            Message::RouterGuide => {
                self.modal = Some(Modal::Guide(GuideModal {
                    loading: true,
                    failed_reason: String::new(),
                    data: None,
                }));
                let queue = self.queue.clone();
                let public_ip = self.snap.public.ip.clone();
                std::thread::spawn(move || {
                    let settings = Settings::load();
                    let local = netinfo::local_net();
                    let addr = if local.gateway.is_empty() {
                        settings.router_address.clone()
                    } else {
                        local.gateway.clone()
                    };
                    let guess = if addr.trim().is_empty() {
                        router::RouterGuess::default()
                    } else {
                        router::probe_router(&addr, 3)
                    };
                    let guide = build_guide(&addr, settings.port, &local, &guess, &public_ip);
                    push_message(&queue, Message::RouterGuideDone(Box::new(guide)));
                });
                Task::none()
            }
            Message::RouterGuideDone(guide) => {
                if let Some(Modal::Guide(modal)) = &mut self.modal {
                    modal.loading = false;
                    modal.data = Some(*guide);
                }
                Task::none()
            }
            Message::RouterCheck => {
                if self.router_check_busy {
                    return Task::none();
                }
                self.router_check_busy = true;
                self.router_check = None;
                let queue = self.queue.clone();
                let public_ip = self.snap.public.ip.clone();
                std::thread::spawn(move || {
                    let settings = Settings::load();
                    let check = router::check_router_config(settings.port, &public_ip);
                    push_message(&queue, Message::RouterCheckDone(Box::new(check)));
                });
                Task::none()
            }
            Message::RouterCheckDone(check) => {
                self.router_check_busy = false;
                let message = check.message.clone();
                self.router_check = Some(*check);
                self.toast(message, ToastKind::Info);
                Task::none()
            }
            Message::CloseModal => {
                self.modal = None;
                Task::none()
            }
            Message::ConfirmAccept => {
                let Some(Modal::Confirm(confirm)) = self.modal.take() else {
                    return Task::none();
                };
                match confirm.kind {
                    ConfirmKind::HostStop => {
                        if self.busy.is_some() {
                            return Task::none();
                        }
                        self.busy = Some(t(self.lang, "Stopping hosting…", "در حال توقف میزبانی…"));
                        self.stop_messenger();
                        let queue = self.queue.clone();
                        std::thread::spawn(move || {
                            let result = (|| -> Result<engine::ApplyResult, String> {
                                let mut settings = Settings::load();
                                let host_state = State::load();
                                Ok(engine::stop_hosting(&mut settings, &host_state))
                            })();
                            push_message(
                                &queue,
                                Message::HostDone {
                                    action: HostAction::Stop,
                                    result,
                                },
                            );
                        });
                    }
                    ConfirmKind::PeerRemove => {
                        let mut state = State::load();
                        if state.remove_peer(&confirm.peer_id) {
                            state.save();
                        }
                        self.toast(
                            t(
                                self.lang,
                                &format!("Removed {}", confirm.peer_name),
                                &format!("{} حذف شد", confirm.peer_name),
                            ),
                            ToastKind::Good,
                        );
                        self.spawn_dash_refresh();
                    }
                    ConfirmKind::GuestLeave => {
                        if self.busy.is_some() {
                            return Task::none();
                        }
                        self.busy = Some(t(self.lang, "Disconnecting…", "در حال قطع اتصال…"));
                        self.stop_messenger();
                        let queue = self.queue.clone();
                        std::thread::spawn(move || {
                            let result = guest::stop_tunnel().map(|_| String::new());
                            push_message(
                                &queue,
                                Message::GuestDone {
                                    action: GuestAction::Leave,
                                    result,
                                },
                            );
                        });
                    }
                }
                Task::none()
            }
            Message::SettingsField { key, value } => {
                self.settings_dirty = true;
                let draft = &mut self.settings_draft;
                match key {
                    SettingKey::Interface => draft.interface = value,
                    SettingKey::Port => draft.port = value,
                    SettingKey::Subnet => draft.subnet = value,
                    SettingKey::HostIp => draft.host_ip = value,
                    SettingKey::Mtu => draft.mtu = value,
                    SettingKey::Keepalive => draft.keepalive = value,
                    SettingKey::Dns => draft.dns = value,
                    SettingKey::PeerName => draft.peer_name = value,
                    SettingKey::MessengerPort => draft.messenger_port = value,
                    SettingKey::RouterAddress => draft.router_address = value,
                    SettingKey::RouterUsername => draft.router_username = value,
                    SettingKey::RouterWanInterface => draft.router_wan_interface = value,
                    SettingKey::RouterPassword => draft.router_password = value,
                    SettingKey::Interval => draft.interval = value,
                }
                Task::none()
            }
            Message::SettingsToggle { key, value } => {
                self.settings_dirty = true;
                let draft = &mut self.settings_draft;
                match key {
                    BoolKey::ShareLan => draft.share_lan = value,
                    BoolKey::RouteAll => draft.route_all = value,
                    BoolKey::MessengerEnabled => draft.messenger_enabled = value,
                    BoolKey::MessengerNotify => draft.messenger_notify = value,
                    BoolKey::ManageRouter => draft.manage_router = value,
                    BoolKey::ClearRouterPassword => draft.clear_router_password = value,
                }
                Task::none()
            }
            Message::SettingsTheme(mode) => {
                self.settings_draft.theme = mode;
                self.theme_mode = mode;
                self.settings.theme = mode.as_setting().into();
                self.settings.save();
                Task::none()
            }
            Message::SettingsLanguage(lang) => {
                self.settings_draft.language = lang;
                self.lang = lang;
                self.settings.language = lang.as_setting().into();
                self.settings.save();
                Task::none()
            }
            Message::SettingsSave => {
                self.save_settings();
                Task::none()
            }
            Message::SettingsReset => {
                self.settings_dirty = false;
                self.settings_draft = SettingsDraft::from_settings(&self.settings);
                self.toast(
                    t(self.lang, "Changes discarded", "تغییرات لغو شد"),
                    ToastKind::Info,
                );
                Task::none()
            }
            Message::MessengerStart => {
                self.spawn_messenger_start();
                Task::none()
            }
            Message::MessengerStop => {
                self.stop_messenger();
                self.toast(
                    t(self.lang, "Messenger stopped", "پیام‌رسان متوقف شد"),
                    ToastKind::Info,
                );
                Task::none()
            }
            Message::MessengerStarted(result) => {
                self.messenger_starting = false;
                match result {
                    Ok(()) => {
                        self.refresh_messenger_data();
                        self.toast(
                            t(self.lang, "Messenger is running", "پیام‌رسان فعال شد"),
                            ToastKind::Good,
                        );
                    }
                    Err(error) => {
                        self.toast(
                            t(
                                self.lang,
                                &format!("Messenger could not start: {error}"),
                                &format!("پیام‌رسان شروع نشد: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                    }
                }
                Task::none()
            }
            Message::MessengerStopped => {
                self.messenger_running = false;
                Task::none()
            }
            Message::MessengerEvent(event) => {
                self.handle_messenger_event(event);
                Task::none()
            }
            Message::MessengerSynced(sync) => {
                self.apply_messenger_data(*sync);
                Task::none()
            }
            Message::MessengerAutoStart => {
                let tunnel_active = self.snap.tunnel_up || self.guest_tunnel.up;
                if tunnel_active
                    && self.dash_loaded
                    && self.settings.messenger_enabled
                    && !self.messenger_running
                    && !self.messenger_starting
                {
                    self.spawn_messenger_start();
                }
                Task::none()
            }
            Message::ChatInputChanged(value) => {
                self.chat_input = value;
                Task::none()
            }
            Message::ChatSend => {
                let text = self.chat_input.trim().to_string();
                if text.is_empty() {
                    return Task::none();
                }
                let Some(m) = self.messenger() else {
                    self.toast(
                        t(self.lang, "Messenger is not running", "پیام‌رسان فعال نیست"),
                        ToastKind::Warn,
                    );
                    return Task::none();
                };
                match m.send_text(&text) {
                    Ok(message) => {
                        self.chat_input.clear();
                        if !self.history.iter().any(|m| m.id == message.id) {
                            self.history.push(message);
                        }
                    }
                    Err(error) => {
                        self.toast(
                            t(
                                self.lang,
                                &format!("Could not send: {error}"),
                                &format!("ارسال نشد: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                    }
                }
                Task::none()
            }
            Message::SelectTarget(target) => {
                self.selected_target = target;
                Task::none()
            }
            Message::StartCall => {
                let Some(target) = self.target_contact() else {
                    self.toast(
                        t(
                            self.lang,
                            "Pick a device from the contacts list first",
                            "اول یک دستگاه را از فهرست مخاطبان انتخاب کن",
                        ),
                        ToastKind::Warn,
                    );
                    return Task::none();
                };
                let Some(m) = self.messenger() else {
                    self.toast(
                        t(self.lang, "Messenger is not running", "پیام‌رسان فعال نیست"),
                        ToastKind::Warn,
                    );
                    return Task::none();
                };
                let target_key = target.public.clone();
                let target_name = target.name.clone();
                match m.start_call(target_key.clone()) {
                    Ok(id) => {
                        self.outgoing_call_id = Some(id.clone());
                        self.call = Some(CallView {
                            id,
                            peer: target_key,
                            peer_name: target_name,
                            outgoing: true,
                            state: "ringing".into(),
                            started_at: None,
                            detail: String::new(),
                        });
                    }
                    Err(error) => self.toast(
                        t(
                            self.lang,
                            &format!("Could not start call: {error}"),
                            &format!("تماس شروع نشد: {error}"),
                        ),
                        ToastKind::Bad,
                    ),
                }
                Task::none()
            }
            Message::AcceptCall(id) => {
                if let Some(m) = self.messenger() {
                    if let Err(error) = m.accept_call(&id) {
                        self.toast(
                            t(
                                self.lang,
                                &format!("Could not answer call: {error}"),
                                &format!("پاسخ به تماس ناموفق بود: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                    }
                }
                Task::none()
            }
            Message::DeclineCall(id) => {
                if let Some(m) = self.messenger() {
                    let _ = m.decline_call(&id, "declined");
                }
                if self.call.as_ref().map(|c| c.id == id).unwrap_or(false) {
                    self.call = None;
                }
                Task::none()
            }
            Message::EndCall(id) => {
                if let Some(m) = self.messenger() {
                    let _ = m.end_call(&id, "ended");
                }
                if self.call.as_ref().map(|c| c.id == id).unwrap_or(false) {
                    self.call = None;
                }
                Task::none()
            }
            Message::StartScreen => {
                let Some(target) = self.target_contact() else {
                    self.toast(
                        t(
                            self.lang,
                            "Pick a device from the contacts list first",
                            "اول یک دستگاه را از فهرست مخاطبان انتخاب کن",
                        ),
                        ToastKind::Warn,
                    );
                    return Task::none();
                };
                let Some(m) = self.messenger() else {
                    self.toast(
                        t(self.lang, "Messenger is not running", "پیام‌رسان فعال نیست"),
                        ToastKind::Warn,
                    );
                    return Task::none();
                };
                let target_key = target.public.clone();
                let target_name = target.name.clone();
                match m.start_screen(target_key.clone()) {
                    Ok(id) => {
                        self.outgoing_screen_id = Some(id.clone());
                        self.screen = Some(ScreenView {
                            id,
                            peer: target_key,
                            peer_name: target_name,
                            outgoing: true,
                            state: "ringing".into(),
                            detail: String::new(),
                        });
                    }
                    Err(error) => self.toast(
                        t(
                            self.lang,
                            &format!("Could not share screen: {error}"),
                            &format!("اشتراک صفحه شروع نشد: {error}"),
                        ),
                        ToastKind::Bad,
                    ),
                }
                Task::none()
            }
            Message::AcceptScreen(id) => {
                if let Some(m) = self.messenger() {
                    if let Err(error) = m.accept_screen(&id) {
                        self.toast(
                            t(
                                self.lang,
                                &format!("Could not view screen: {error}"),
                                &format!("پذیرش اشتراک صفحه ناموفق بود: {error}"),
                            ),
                            ToastKind::Bad,
                        );
                    }
                }
                Task::none()
            }
            Message::DeclineScreen(id) => {
                if let Some(m) = self.messenger() {
                    let _ = m.decline_screen(&id, "declined");
                }
                if self.screen.as_ref().map(|s| s.id == id).unwrap_or(false) {
                    self.screen = None;
                    self.screen_frame = None;
                }
                Task::none()
            }
            Message::StopScreen(id) => {
                if let Some(m) = self.messenger() {
                    if m.stop_screen(&id, "stopped").is_err() {
                        let _ = m.decline_screen(&id, "stopped");
                    }
                }
                if self.screen.as_ref().map(|s| s.id == id).unwrap_or(false) {
                    self.screen = None;
                    self.screen_frame = None;
                }
                Task::none()
            }
            Message::PickFile => {
                let Some(m) = self.messenger() else {
                    self.toast(
                        t(self.lang, "Messenger is not running", "پیام‌رسان فعال نیست"),
                        ToastKind::Warn,
                    );
                    return Task::none();
                };
                let target = if self.selected_target == "all" {
                    None
                } else {
                    Some(self.selected_target.clone())
                };
                let queue = self.queue.clone();
                std::thread::spawn(move || {
                    let picked = pick_file("Choose a file to send", "All files", &[]);
                    let Some(path) = picked else {
                        return;
                    };
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "file".into());
                    let result = (|| -> Result<String, String> {
                        let data = std::fs::read(&path)
                            .map_err(|e| format!("Could not read file: {e}"))?;
                        if data.len() > 150 * 1024 * 1024 {
                            return Err("Files are limited to 150 MB".into());
                        }
                        m.send_file(target, name, data)
                    })();
                    push_message(&queue, Message::FileSendDone(result));
                });
                Task::none()
            }
            Message::FileSendDone(result) => {
                match result {
                    Ok(id) => {
                        self.file_progress.insert(
                            id.clone(),
                            FileProg {
                                id,
                                from: self.self_public.clone(),
                                name: String::new(),
                                sent: 0,
                                total: 0,
                            },
                        );
                    }
                    Err(error) => self.toast(
                        t(
                            self.lang,
                            &format!("Could not send file: {error}"),
                            &format!("ارسال فایل ناموفق بود: {error}"),
                        ),
                        ToastKind::Bad,
                    ),
                }
                Task::none()
            }
            Message::OpenReceived => {
                let dir = paths::received_files_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = engine::open_folder(&dir);
                self.toast(
                    t(
                        self.lang,
                        &format!("Received folder: {}", dir.display()),
                        &format!("پوشهٔ دریافتی‌ها: {}", dir.display()),
                    ),
                    ToastKind::Info,
                );
                Task::none()
            }
        }
    }

    fn target_contact(&self) -> Option<&Contact> {
        if self.selected_target == "all" {
            return None;
        }
        self.contacts
            .iter()
            .find(|c| c.public == self.selected_target)
    }

    fn start_guest_action(&mut self, action: GuestAction, code: String) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(match action {
            GuestAction::Join | GuestAction::Reconnect => {
                t(self.lang, "Connecting…", "در حال اتصال…")
            }
            GuestAction::Leave => t(self.lang, "Disconnecting…", "در حال قطع اتصال…"),
            GuestAction::Change => t(
                self.lang,
                "Updating host address…",
                "در حال تغییر آدرس میزبان…",
            ),
        });
        self.stop_messenger();
        let queue = self.queue.clone();
        std::thread::spawn(move || {
            let result = match action {
                GuestAction::Join | GuestAction::Reconnect => guest_join_worker(code),
                GuestAction::Leave => guest::stop_tunnel().map(|_| String::new()),
                GuestAction::Change => guest_change_worker(code),
            };
            push_message(&queue, Message::GuestDone { action, result });
        });
    }
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}

fn guest_join_worker(code: String) -> Result<String, String> {
    let prepared = guest::prepare_join(&code)?;
    guest::save_profile(&prepared.profile)?;
    guest::save_saved_config(&prepared.config)?;
    if prepared.apply_settings {
        guest::apply_profile_settings(&prepared.profile)?;
    }
    guest::install_config(&prepared.config)?;
    Ok(format!(
        "{}:{}",
        prepared.profile.endpoint, prepared.profile.port
    ))
}

fn guest_change_worker(code: String) -> Result<String, String> {
    let saved = guest::load_saved_config();
    if saved.trim().is_empty() {
        return Err("There is no saved guest config yet".into());
    }
    let input = code.trim();
    if input.is_empty() {
        return Err("Enter the new D1/D2 code or address".into());
    }
    if dirin_core::sharecode::looks_like_profile(input) {
        let prepared = guest::prepare_join(input)?;
        guest::save_profile(&prepared.profile)?;
        guest::save_saved_config(&prepared.config)?;
        if prepared.apply_settings {
            guest::apply_profile_settings(&prepared.profile)?;
        }
        guest::install_config(&prepared.config)?;
        return Ok(format!(
            "{}:{}",
            prepared.profile.endpoint, prepared.profile.port
        ));
    }
    let mut profile = guest::load_profile();
    let parsed = guest::parse_input(input, &profile.host_public, 0);
    if !parsed.ok {
        return Err(if parsed.error.is_empty() {
            "Could not read that code".into()
        } else {
            parsed.error
        });
    }
    if parsed.endpoint.trim().is_empty() {
        return Err("The new address is empty".into());
    }
    let updated = guest::update_endpoint(&saved, &parsed.endpoint, parsed.port);
    let info = guest::inspect_config(&updated);
    if !info.ok {
        return Err(info.error);
    }
    profile.endpoint = info.endpoint.clone();
    profile.port = info.port;
    profile.code = input.to_string();
    profile.saved_at = netinfo::now();
    guest::save_profile(&profile)?;
    guest::save_saved_config(&updated)?;
    guest::install_config(&updated)?;
    Ok(format!("{}:{}", profile.endpoint, profile.port))
}

fn open_with_system(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Only web links can be opened".into());
    }
    let mut command = if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", trimmed]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd
    } else if cfg!(target_os = "macos") {
        let mut cmd = Command::new("open");
        cmd.arg(trimmed);
        cmd
    } else {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(trimmed);
        cmd
    };
    let status = command.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("The system could not open the link".into())
    }
}

fn pick_file(title: &str, filter_name: &str, extensions: &[&str]) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("zenity");
        cmd.arg("--file-selection").arg(format!("--title={title}"));
        if !extensions.is_empty() {
            let patterns: Vec<String> = extensions.iter().map(|e| format!("*.{e}")).collect();
            cmd.arg(format!(
                "--file-filter={filter_name} | {}",
                patterns.join(" ")
            ));
        }
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(PathBuf::from(path));
                }
                return None;
            }
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let mut kdialog = Command::new("kdialog");
        kdialog.arg("--getopenfilename").arg(home);
        if let Ok(output) = kdialog.output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(PathBuf::from(path));
                }
                return None;
            }
        }
    }
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if !extensions.is_empty() {
        dialog = dialog.add_filter(filter_name, extensions);
    }
    dialog.pick_file()
}

fn queue_stream() -> impl futures::Stream<Item = Message> {
    futures::stream::unfold(
        (global_queue(), global_notify(), VecDeque::<Message>::new()),
        |(queue, notify, mut pending)| async move {
            loop {
                if let Some(message) = pending.pop_front() {
                    return Some((message, (queue, notify, pending)));
                }
                if let Ok(mut guard) = queue.lock() {
                    pending.extend(guard.drain(..));
                }
                if !pending.is_empty() {
                    continue;
                }
                notify.notified().await;
            }
        },
    )
}

#[derive(Clone)]
struct DashWatch {
    last: Arc<Mutex<Instant>>,
}

impl Hash for DashWatch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.last) as usize).hash(state);
    }
}

#[derive(Clone)]
struct MessengerWatch {
    slot: Arc<Mutex<Option<Arc<Messenger>>>>,
}

impl Hash for MessengerWatch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.slot) as usize).hash(state);
    }
}

async fn load_dash_blocking() -> Result<DashData, String> {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(load_dash_data());
    });
    rx.await
        .unwrap_or_else(|_| Err("Could not load status".into()))
}

fn dash_stream(last: Arc<Mutex<Instant>>) -> impl futures::Stream<Item = Message> {
    futures::stream::unfold((), move |_| {
        let last = last.clone();
        async move {
            loop {
                let wait = {
                    let at = last
                        .lock()
                        .map(|guard| *guard)
                        .unwrap_or_else(|_| Instant::now());
                    Duration::from_secs(5).saturating_sub(at.elapsed())
                };
                if !wait.is_zero() {
                    tokio::time::sleep(wait).await;
                }
                if let Ok(mut guard) = last.lock() {
                    *guard = Instant::now();
                }
                match load_dash_blocking().await {
                    Ok(data) => {
                        if DASH_STAMP.load(Ordering::Relaxed) == dash_fingerprint(&data) {
                            continue;
                        }
                        return Some((Message::DashLoaded(Ok(Box::new(data))), ()));
                    }
                    Err(error) => return Some((Message::DashLoaded(Err(error)), ())),
                }
            }
        }
    })
}

fn dash_watch_stream(watch: &DashWatch) -> impl futures::Stream<Item = Message> {
    dash_stream(watch.last.clone())
}

fn messenger_snapshot(m: &Messenger) -> (u64, MessengerSync) {
    let role = m.role().to_string();
    let self_public = m.self_public().to_string();
    let contacts = m.contacts();
    let history = m.history();
    let mut hasher = DefaultHasher::new();
    role.hash(&mut hasher);
    self_public.hash(&mut hasher);
    for contact in &contacts {
        contact.public.hash(&mut hasher);
        contact.name.hash(&mut hasher);
        contact.ip.hash(&mut hasher);
        contact.online.hash(&mut hasher);
        contact.is_host.hash(&mut hasher);
        contact.port.hash(&mut hasher);
    }
    for message in &history {
        message.id.hash(&mut hasher);
        message.at.to_bits().hash(&mut hasher);
        message.from.hash(&mut hasher);
        message.from_name.hash(&mut hasher);
        message.text.hash(&mut hasher);
        message.mine.hash(&mut hasher);
        message.kind.hash(&mut hasher);
        message.file_name.hash(&mut hasher);
        message.file_path.hash(&mut hasher);
        message.file_sent.hash(&mut hasher);
    }
    (
        hasher.finish(),
        MessengerSync {
            role,
            self_public,
            contacts,
            history,
        },
    )
}

fn messenger_stream(
    slot: Arc<Mutex<Option<Arc<Messenger>>>>,
) -> impl futures::Stream<Item = Message> {
    futures::stream::unfold(None::<u64>, move |mut last| {
        let slot = slot.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(900)).await;
                let messenger = slot.lock().ok().and_then(|guard| guard.clone());
                match messenger {
                    Some(m) => {
                        let (fingerprint, sync) = messenger_snapshot(&m);
                        if last == Some(fingerprint) {
                            continue;
                        }
                        last = Some(fingerprint);
                        return Some((Message::MessengerSynced(Box::new(sync)), last));
                    }
                    None => return Some((Message::MessengerStopped, last)),
                }
            }
        }
    })
}

fn messenger_watch_stream(watch: &MessengerWatch) -> impl futures::Stream<Item = Message> {
    messenger_stream(watch.slot.clone())
}

fn messenger_auto_stream(delay_ms: u64) -> impl futures::Stream<Item = Message> {
    futures::stream::once(async move {
        if delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
        Message::MessengerAutoStart
    })
}

fn messenger_auto_sub(delay: &u64) -> impl futures::Stream<Item = Message> {
    messenger_auto_stream(*delay)
}

pub fn subscription(app: &App) -> Subscription<Message> {
    let mut subscriptions = vec![Subscription::run(queue_stream)];
    if app.dash_loaded && app.busy.is_none() {
        subscriptions.push(Subscription::run_with(
            DashWatch {
                last: app.last_dash_refresh.clone(),
            },
            dash_watch_stream,
        ));
    }
    if app.messenger_running {
        subscriptions.push(Subscription::run_with(
            MessengerWatch {
                slot: app.messenger_slot.clone(),
            },
            messenger_watch_stream,
        ));
    }
    let tunnel_active = app.snap.tunnel_up || app.guest_tunnel.up;
    if tunnel_active
        && app.dash_loaded
        && app.settings.messenger_enabled
        && !app.messenger_running
        && !app.messenger_starting
    {
        let delay_ms = app
            .last_messenger_attempt
            .map(|at| {
                Duration::from_secs(8)
                    .saturating_sub(at.elapsed())
                    .as_millis() as u64
            })
            .unwrap_or(0);
        subscriptions.push(Subscription::run_with(delay_ms, messenger_auto_sub));
    }
    Subscription::batch(subscriptions)
}

fn window_icon() -> Option<iced::window::Icon> {
    let bytes = include_bytes!("../../../packaging/icons/dirin-128.png");
    let decoded = ::image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = decoded.dimensions();
    iced::window::icon::from_rgba(decoded.into_raw(), width, height).ok()
}

fn window_settings() -> iced::window::Settings {
    let mut settings = iced::window::Settings {
        size: iced::Size::new(1220.0, 800.0),
        min_size: Some(iced::Size::new(980.0, 660.0)),
        icon: window_icon(),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        settings.platform_specific.application_id = "studio.persianbear.dirin".into();
    }
    settings
}

fn main() -> iced::Result {
    iced::application(App::new, App::handle, views::view)
        .title("Dirin")
        .font(include_bytes!("../assets/fonts/Vazirmatn-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Vazirmatn-SemiBold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Vazirmatn-Bold.ttf").as_slice())
        .default_font(iced::Font::with_name(theme::UI_FONT_FAMILY))
        .theme(|app: &App| app.theme_mode.iced_theme())
        .window(window_settings())
        .subscription(subscription)
        .run()
}
