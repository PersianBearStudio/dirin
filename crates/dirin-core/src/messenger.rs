//! Messenger over the Dirin tunnel: group text, file transfer, voice calls
//! and screen sharing. The host relays frames between guests so every enabled
//! device on the virtual LAN can reach every other device.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{audio, capture, guest, keys, paths, settings::Settings, state::State, wgconf::WgConf};

type HmacSha256 = Hmac<Sha256>;

const MAX_FRAME: usize = 4 * 1024 * 1024;
const FILE_CHUNK: usize = 32 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn random_id() -> String {
    keys::random_hex(8)
}

fn hostname() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("COMPUTERNAME").ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "Dirin".into())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Contact {
    pub public: String,
    pub name: String,
    #[serde(default)]
    pub ip: String,
    #[serde(default)]
    pub online: bool,
    #[serde(default)]
    pub is_host: bool,
    #[serde(default)]
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub at: f64,
    pub from: String,
    pub from_name: String,
    pub text: String,
    #[serde(default)]
    pub mine: bool,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub file_sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Frame {
    Chat {
        id: String,
        at: f64,
        from_name: String,
        text: String,
    },
    FileStart {
        id: String,
        from_name: String,
        name: String,
        size: u64,
    },
    FileChunk {
        id: String,
        seq: u64,
        data: String,
    },
    FileDone {
        id: String,
        sha256: String,
    },
    FileError {
        id: String,
        error: String,
    },
    CallOffer {
        id: String,
        from_name: String,
    },
    CallAccept {
        id: String,
    },
    CallDecline {
        id: String,
        reason: String,
    },
    CallAudio {
        id: String,
        seq: u64,
        pcm: String,
    },
    CallEnd {
        id: String,
        reason: String,
    },
    ScreenOffer {
        id: String,
        from_name: String,
    },
    ScreenAccept {
        id: String,
    },
    ScreenDecline {
        id: String,
        reason: String,
    },
    ScreenFrame {
        id: String,
        seq: u64,
        jpeg: String,
    },
    ScreenEnd {
        id: String,
        reason: String,
    },
    Roster {
        entries: Vec<Contact>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub from: String,
    #[serde(default)]
    pub to: Option<String>,
    pub frame: Frame,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Hello {
    public: String,
    name: String,
    proof: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HelloReply {
    proof: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessengerEvent {
    State {
        running: bool,
        role: String,
        self_public: String,
        self_name: String,
        host_public: String,
        bind_ip: String,
        port: u16,
        contacts: Vec<Contact>,
    },
    Message {
        message: ChatMessage,
    },
    FileProgress {
        id: String,
        from: String,
        name: String,
        sent: u64,
        total: u64,
    },
    FileReceived {
        id: String,
        from: String,
        from_name: String,
        name: String,
        path: String,
        size: u64,
    },
    FileSent {
        id: String,
    },
    FileError {
        id: String,
        error: String,
    },
    CallState {
        id: String,
        state: String,
        peer: String,
        peer_name: String,
        detail: String,
    },
    ScreenState {
        id: String,
        state: String,
        peer: String,
        peer_name: String,
        detail: String,
    },
    ScreenFrame {
        id: String,
        from: String,
        from_name: String,
        jpeg: String,
    },
    Log {
        line: String,
    },
}

#[derive(Debug, Clone)]
pub struct MessengerIdentity {
    pub role: String,
    pub self_public: String,
    pub self_name: String,
    pub host_public: String,
    pub bind_ip: String,
    pub port: u16,
    pub subnet: String,
    pub contacts: Vec<Contact>,
}

fn display_name(settings: &Settings) -> String {
    let name = settings.peer_name.trim();
    if name.is_empty() {
        hostname()
    } else {
        name.to_string()
    }
}

/// Build the host identity from saved settings and state.
pub fn host_identity(settings: &Settings, state: &State) -> Result<MessengerIdentity, String> {
    if !state.complete() {
        return Err("Host keys are not ready yet".into());
    }
    let bind_ip = settings.host_ip.trim().to_string();
    if bind_ip.is_empty() {
        return Err("Host tunnel address is missing".into());
    }
    let contacts = state
        .enabled_peers()
        .into_iter()
        .map(|peer| Contact {
            public: peer.public.clone(),
            name: if peer.name.trim().is_empty() {
                "Peer".into()
            } else {
                peer.name.clone()
            },
            ip: peer.ip.clone(),
            online: false,
            is_host: false,
            port: settings.messenger_port,
        })
        .collect();
    Ok(MessengerIdentity {
        role: "host".into(),
        self_public: state.host_public.clone(),
        self_name: display_name(settings),
        host_public: state.host_public.clone(),
        bind_ip,
        port: settings.messenger_port,
        subnet: settings.subnet.clone(),
        contacts,
    })
}

/// Build the guest identity from the joined profile and installed config.
pub fn guest_identity(settings: &Settings) -> Result<MessengerIdentity, String> {
    let profile = guest::load_profile();
    if !profile.ready() {
        return Err("Join a host before using the messenger".into());
    }
    let conf_text = guest::load_saved_config();
    if conf_text.trim().is_empty() {
        return Err("Guest tunnel config is missing".into());
    }
    let conf = guest::read_config(&conf_text);
    let private = conf.get("private_key").cloned().unwrap_or_default();
    let address = conf.get("address").cloned().unwrap_or_default();
    let self_public = keys::public_from_private(&private)?;
    let bind_ip = address
        .split('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if bind_ip.is_empty() {
        return Err("Guest tunnel address is missing".into());
    }
    let subnet = if profile.subnet.trim().is_empty() {
        guest::subnet_of(&address)
    } else {
        profile.subnet.clone()
    };
    let host_ip = guest::host_ip_of(&address);
    let host_name = if profile.host_name.trim().is_empty() {
        "Host".into()
    } else {
        profile.host_name.clone()
    };
    let contacts = vec![Contact {
        public: profile.host_public.clone(),
        name: host_name,
        ip: host_ip,
        online: false,
        is_host: true,
        port: settings.messenger_port,
    }];
    Ok(MessengerIdentity {
        role: "guest".into(),
        self_public,
        self_name: display_name(settings),
        host_public: profile.host_public.clone(),
        bind_ip,
        port: settings.messenger_port,
        subnet,
        contacts,
    })
}

/// Pick the active identity: the host when its tunnel is up, otherwise the
/// guest profile when one is saved, falling back to the host identity.
pub fn active_identity(settings: &Settings, state: &State) -> Result<MessengerIdentity, String> {
    let host_ready = settings.host_enabled && state.complete();
    if host_ready && crate::netinfo::tunnel_running(&settings.interface) {
        return host_identity(settings, state);
    }
    let profile = guest::load_profile();
    if profile.ready() {
        if let Ok(identity) = guest_identity(settings) {
            return Ok(identity);
        }
    }
    if host_ready {
        return host_identity(settings, state);
    }
    guest_identity(settings)
}

fn hmac_bytes(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn hex_hmac(key: &[u8], data: &[u8]) -> String {
    hex::encode(hmac_bytes(key, data))
}

fn shared_key(a_public: &str, b_public: &str, subnet: &str) -> Result<Vec<u8>, String> {
    let a = B64
        .decode(a_public.trim())
        .map_err(|_| "invalid public key".to_string())?;
    let b = B64
        .decode(b_public.trim())
        .map_err(|_| "invalid public key".to_string())?;
    if a.len() != 32 || b.len() != 32 {
        return Err("invalid public key".into());
    }
    let (first, second) = if a <= b { (a, b) } else { (b, a) };
    let salt = Sha256::digest(format!("dirin-chat-v1|{subnet}").as_bytes());
    let mut ikm = first;
    ikm.extend_from_slice(&second);
    let prk = hmac_bytes(&salt, &ikm);
    let mut info = b"messenger".to_vec();
    info.push(1);
    Ok(hmac_bytes(&prk, &info))
}

fn read_u16_frame(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut len = [0u8; 2];
    stream.read_exact(&mut len).map_err(|e| e.to_string())?;
    let size = u16::from_be_bytes(len) as usize;
    let mut buf = vec![0u8; size];
    stream.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn write_u16_frame(stream: &mut TcpStream, data: &[u8]) -> Result<(), String> {
    if data.len() > u16::MAX as usize {
        return Err("handshake frame too large".into());
    }
    stream
        .write_all(&(data.len() as u16).to_be_bytes())
        .map_err(|e| e.to_string())?;
    stream.write_all(data).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())
}

fn read_frame(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).map_err(|e| e.to_string())?;
    let size = u32::from_be_bytes(len) as usize;
    if size > MAX_FRAME {
        return Err("frame too large".into());
    }
    let mut buf = vec![0u8; size];
    stream.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn write_frame(stream: &mut TcpStream, data: &[u8]) -> Result<(), String> {
    if data.len() > MAX_FRAME {
        return Err("frame too large".into());
    }
    stream
        .write_all(&(data.len() as u32).to_be_bytes())
        .map_err(|e| e.to_string())?;
    stream.write_all(data).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())
}

struct Link {
    id: u64,
    peer_public: String,
    peer_name: String,
    writer: Mutex<TcpStream>,
    closed: AtomicBool,
}

impl Link {
    fn is_alive(&self) -> bool {
        !self.closed.load(Ordering::SeqCst)
    }

    fn send(&self, envelope: &Envelope) -> Result<(), String> {
        if !self.is_alive() {
            return Err("link closed".into());
        }
        let data = serde_json::to_vec(envelope).map_err(|e| e.to_string())?;
        let mut stream = self.writer.lock().map_err(|_| "link lock poisoned".to_string())?;
        write_frame(&mut stream, &data)
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        if let Ok(stream) = self.writer.lock() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

struct IncomingFile {
    from: String,
    from_name: String,
    name: String,
    size: u64,
    received: u64,
    last_emit: u64,
    temp_path: PathBuf,
    file: File,
}

struct CallSession {
    id: String,
    peer: String,
    peer_name: String,
    direction: String,
    state: String,
    capture: Option<audio::CaptureHandle>,
    playback: Arc<Mutex<Option<audio::PlaybackHandle>>>,
}

impl CallSession {
    fn stop_media(&mut self) {
        if let Some(capture) = self.capture.take() {
            capture.stop();
        }
        if let Ok(mut guard) = self.playback.lock() {
            if let Some(playback) = guard.take() {
                playback.stop();
            }
        }
    }
}

struct ScreenSession {
    id: String,
    peer: String,
    peer_name: String,
    direction: String,
    state: String,
    stop: Option<Arc<AtomicBool>>,
}

struct Inner {
    role: String,
    self_public: String,
    self_name: String,
    host_public: String,
    host_ip: String,
    bind_ip: String,
    port: u16,
    subnet: String,
    contacts: RwLock<Vec<Contact>>,
    links: Mutex<HashMap<String, Arc<Link>>>,
    connect_lock: Mutex<()>,
    incoming_files: Mutex<HashMap<String, IncomingFile>>,
    calls: Mutex<HashMap<String, CallSession>>,
    screens: Mutex<HashMap<String, ScreenSession>>,
    history: Mutex<VecDeque<ChatMessage>>,
    tx: mpsc::Sender<MessengerEvent>,
    stop: AtomicBool,
    running: AtomicBool,
    seq: AtomicU64,
    link_seq: AtomicU64,
}

impl Inner {
    fn emit(&self, event: MessengerEvent) {
        let _ = self.tx.send(event);
    }

    fn log(&self, line: impl Into<String>) {
        self.emit(MessengerEvent::Log { line: line.into() });
    }

    fn is_host(&self) -> bool {
        self.role == "host"
    }

    fn contacts_snapshot(&self) -> Vec<Contact> {
        let links = self.links.lock().map(|g| g.clone()).unwrap_or_default();
        let mut contacts = self.contacts.read().map(|g| g.clone()).unwrap_or_default();
        for contact in contacts.iter_mut() {
            let linked = links
                .get(&contact.public)
                .map(|l| l.is_alive())
                .unwrap_or(false);
            if linked {
                contact.online = true;
            } else if self.is_host() {
                contact.online = false;
            } else if contact.is_host {
                contact.online = false;
            }
        }
        contacts
    }

    fn emit_state(&self) {
        let contacts = self.contacts_snapshot();
        self.emit(MessengerEvent::State {
            running: self.running.load(Ordering::SeqCst),
            role: self.role.clone(),
            self_public: self.self_public.clone(),
            self_name: self.self_name.clone(),
            host_public: self.host_public.clone(),
            bind_ip: self.bind_ip.clone(),
            port: self.port,
            contacts,
        });
    }

    fn contact(&self, public: &str) -> Option<Contact> {
        self.contacts
            .read()
            .ok()
            .and_then(|list| list.iter().find(|c| c.public == public).cloned())
    }

    fn contact_name(&self, public: &str) -> String {
        if public == self.self_public {
            return self.self_name.clone();
        }
        self.contact(public)
            .map(|c| c.name)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| {
                let short: String = public.chars().take(8).collect();
                format!("Device {short}")
            })
    }

    fn contact_port(&self, contact: &Contact) -> u16 {
        if contact.port != 0 {
            contact.port
        } else {
            self.port
        }
    }

    fn known_peer(&self, public: &str) -> Option<Contact> {
        if public == self.self_public {
            return None;
        }
        if !self.is_host() && public == self.host_public {
            return self.contact(public).or_else(|| {
                Some(Contact {
                    public: self.host_public.clone(),
                    name: "Host".into(),
                    ip: self.host_ip.clone(),
                    online: true,
                    is_host: true,
                    port: self.port,
                })
            });
        }
        self.contact(public).filter(|c| !c.is_host || !self.is_host())
    }

    fn add_history(&self, message: ChatMessage) {
        if let Ok(mut history) = self.history.lock() {
            if !history.iter().any(|m| m.id == message.id) {
                history.push_back(message.clone());
                while history.len() > 500 {
                    history.pop_front();
                }
            }
        }
        self.emit(MessengerEvent::Message { message });
    }

    fn mark_file_sent(&self, id: &str) {
        if let Ok(mut history) = self.history.lock() {
            for message in history.iter_mut() {
                if message.id == id {
                    message.file_sent = true;
                }
            }
        }
    }
}

pub struct Messenger {
    inner: Arc<Inner>,
}

impl Messenger {
    /// Start the messenger listener and return the handle plus the event stream.
    pub fn start(
        identity: MessengerIdentity,
        tx: mpsc::Sender<MessengerEvent>,
    ) -> Result<Messenger, String> {
        if !keys::is_valid_key(&identity.self_public) {
            return Err("Messenger identity key is invalid".into());
        }
        if identity.port == 0 {
            return Err("Messenger port is invalid".into());
        }
        if identity.bind_ip.trim().is_empty() {
            return Err("Messenger bind address is missing".into());
        }
        let bind_addr = format!("{}:{}", identity.bind_ip.trim(), identity.port);
        let listener = TcpListener::bind(&bind_addr)
            .map_err(|e| format!("Messenger cannot listen on {bind_addr}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Messenger listener: {e}"))?;

        let host_ip = if identity.role == "host" {
            identity.bind_ip.clone()
        } else {
            identity
                .contacts
                .iter()
                .find(|c| c.is_host)
                .map(|c| c.ip.clone())
                .unwrap_or_default()
        };
        let inner = Arc::new(Inner {
            role: identity.role,
            self_public: identity.self_public,
            self_name: identity.self_name,
            host_public: identity.host_public,
            host_ip,
            bind_ip: identity.bind_ip,
            port: identity.port,
            subnet: identity.subnet,
            contacts: RwLock::new(identity.contacts),
            links: Mutex::new(HashMap::new()),
            connect_lock: Mutex::new(()),
            incoming_files: Mutex::new(HashMap::new()),
            calls: Mutex::new(HashMap::new()),
            screens: Mutex::new(HashMap::new()),
            history: Mutex::new(VecDeque::new()),
            tx,
            stop: AtomicBool::new(false),
            running: AtomicBool::new(true),
            seq: AtomicU64::new(1),
            link_seq: AtomicU64::new(1),
        });
        inner.emit_state();

        let accept_inner = inner.clone();
        std::thread::spawn(move || {
            accept_loop(accept_inner, listener);
        });

        Ok(Messenger { inner })
    }

    pub fn contacts(&self) -> Vec<Contact> {
        self.inner.contacts_snapshot()
    }

    pub fn history(&self) -> Vec<ChatMessage> {
        self.inner
            .history
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn role(&self) -> &str {
        &self.inner.role
    }

    pub fn self_public(&self) -> &str {
        &self.inner.self_public
    }

    pub fn stop(&self) {
        if self.inner.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.running.store(false, Ordering::SeqCst);
        let links: Vec<Arc<Link>> = self
            .inner
            .links
            .lock()
            .map(|mut g| g.drain().map(|(_, l)| l).collect())
            .unwrap_or_default();
        for link in links {
            link.close();
        }
        let mut calls: Vec<CallSession> = self
            .inner
            .calls
            .lock()
            .map(|mut g| g.drain().map(|(_, s)| s).collect())
            .unwrap_or_default();
        for call in calls.iter_mut() {
            call.stop_media();
            self.inner.emit(MessengerEvent::CallState {
                id: call.id.clone(),
                state: "ended".into(),
                peer: call.peer.clone(),
                peer_name: call.peer_name.clone(),
                detail: "messenger stopped".into(),
            });
        }
        let screens: Vec<ScreenSession> = self
            .inner
            .screens
            .lock()
            .map(|mut g| g.drain().map(|(_, s)| s).collect())
            .unwrap_or_default();
        for screen in screens {
            if let Some(stop) = screen.stop {
                stop.store(true, Ordering::SeqCst);
            }
            self.inner.emit(MessengerEvent::ScreenState {
                id: screen.id,
                state: "ended".into(),
                peer: screen.peer,
                peer_name: screen.peer_name,
                detail: "messenger stopped".into(),
            });
        }
        self.inner.emit_state();
    }

    /// Update the host's peer list and broadcast a fresh roster to guests.
    pub fn update_host_contacts(&self, contacts: Vec<Contact>) {
        if !self.inner.is_host() {
            return;
        }
        if let Ok(mut guard) = self.inner.contacts.write() {
            *guard = contacts;
        }
        broadcast_roster(&self.inner);
        self.inner.emit_state();
    }

    pub fn send_text(&self, text: &str) -> Result<ChatMessage, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Message is empty".into());
        }
        let inner = &self.inner;
        if inner.contacts_snapshot().is_empty() {
            return Err("No devices are connected yet".into());
        }
        let id = random_id();
        let at = now_secs();
        let frame = Frame::Chat {
            id: id.clone(),
            at,
            from_name: inner.self_name.clone(),
            text: text.to_string(),
        };
        send_frame_to(inner, None, frame)?;
        let message = ChatMessage {
            id,
            at,
            from: inner.self_public.clone(),
            from_name: inner.self_name.clone(),
            text: text.to_string(),
            mine: true,
            kind: "text".into(),
            file_name: None,
            file_path: None,
            file_sent: false,
        };
        inner.add_history(message.clone());
        Ok(message)
    }

    pub fn send_file(
        &self,
        target: Option<String>,
        name: String,
        data: Vec<u8>,
    ) -> Result<String, String> {
        let inner = self.inner.clone();
        if inner.contacts_snapshot().is_empty() {
            return Err("No devices are connected yet".into());
        }
        let target = target.filter(|t| !t.trim().is_empty());
        if let Some(ref to) = target {
            if inner.contact(to).is_none() {
                return Err("That device is not in your contacts".into());
            }
        }
        let clean_name = sanitize_file_name(&name);
        let id = random_id();
        let size = data.len() as u64;
        let frame = Frame::FileStart {
            id: id.clone(),
            from_name: inner.self_name.clone(),
            name: clean_name.clone(),
            size,
        };
        send_frame_to(&inner, target.clone(), frame)?;
        let message = ChatMessage {
            id: id.clone(),
            at: now_secs(),
            from: inner.self_public.clone(),
            from_name: inner.self_name.clone(),
            text: clean_name.clone(),
            mine: true,
            kind: "file".into(),
            file_name: Some(clean_name.clone()),
            file_path: None,
            file_sent: false,
        };
        inner.add_history(message);

        let weak = Arc::downgrade(&inner);
        let thread_id = id.clone();
        let thread_name = clean_name;
        std::thread::spawn(move || {
            let digest = hex::encode(Sha256::digest(&data));
            let total = data.len() as u64;
            let mut sent = 0u64;
            for (seq, chunk) in data.chunks(FILE_CHUNK).enumerate() {
                let Some(inner) = weak.upgrade() else { return };
                let frame = Frame::FileChunk {
                    id: thread_id.clone(),
                    seq: seq as u64,
                    data: B64.encode(chunk),
                };
                if let Err(error) = send_frame_to(&inner, target.clone(), frame) {
                    inner.emit(MessengerEvent::FileError {
                        id: thread_id.clone(),
                        error,
                    });
                    return;
                }
                sent += chunk.len() as u64;
                if seq % 8 == 0 || sent >= total {
                    inner.emit(MessengerEvent::FileProgress {
                        id: thread_id.clone(),
                        from: inner.self_public.clone(),
                        name: thread_name.clone(),
                        sent,
                        total,
                    });
                }
            }
            if let Some(inner) = weak.upgrade() {
                let frame = Frame::FileDone {
                    id: thread_id.clone(),
                    sha256: digest,
                };
                if let Err(error) = send_frame_to(&inner, target.clone(), frame) {
                    inner.emit(MessengerEvent::FileError {
                        id: thread_id,
                        error,
                    });
                } else {
                    inner.mark_file_sent(&thread_id);
                    inner.emit(MessengerEvent::FileSent {
                        id: thread_id.clone(),
                    });
                    inner.emit(MessengerEvent::FileProgress {
                        id: thread_id,
                        from: inner.self_public.clone(),
                        name: thread_name,
                        sent: total,
                        total,
                    });
                }
            }
        });
        Ok(id)
    }

    pub fn start_call(&self, target: String) -> Result<String, String> {
        let inner = &self.inner;
        if target.trim().is_empty() || target == inner.self_public {
            return Err("Pick a device to call".into());
        }
        if inner.contact(&target).is_none() {
            return Err("That device is not in your contacts".into());
        }
        let id = random_id();
        let peer_name = inner.contact_name(&target);
        let session = CallSession {
            id: id.clone(),
            peer: target.clone(),
            peer_name: peer_name.clone(),
            direction: "out".into(),
            state: "ringing".into(),
            capture: None,
            playback: Arc::new(Mutex::new(None)),
        };
        inner
            .calls
            .lock()
            .map_err(|_| "call lock poisoned".to_string())?
            .insert(id.clone(), session);
        inner.emit(MessengerEvent::CallState {
            id: id.clone(),
            state: "ringing".into(),
            peer: target.clone(),
            peer_name,
            detail: String::new(),
        });
        let frame = Frame::CallOffer {
            id: id.clone(),
            from_name: inner.self_name.clone(),
        };
        if let Err(error) = send_frame_to(inner, Some(target), frame) {
            if let Ok(mut calls) = inner.calls.lock() {
                calls.remove(&id);
            }
            inner.emit(MessengerEvent::CallState {
                id,
                state: "ended".into(),
                peer: String::new(),
                peer_name: String::new(),
                detail: error.clone(),
            });
            return Err(error);
        }
        Ok(id)
    }

    pub fn accept_call(&self, id: &str) -> Result<(), String> {
        let inner = &self.inner;
        let peer = {
            let mut calls = inner
                .calls
                .lock()
                .map_err(|_| "call lock poisoned".to_string())?;
            let session = calls
                .get_mut(id)
                .ok_or_else(|| "That call is no longer available".to_string())?;
            if session.direction != "in" || session.state != "ringing" {
                return Err("That call cannot be accepted".into());
            }
            let peer = session.peer.clone();
            session.state = "active".into();
            peer
        };
        if let Err(error) = start_call_media(inner, id) {
            end_call_session(inner, id, "error", &format!("audio unavailable: {error}"), true, true);
            return Err(error);
        }
        let frame = Frame::CallAccept { id: id.to_string() };
        if let Err(error) = send_frame_to(inner, Some(peer), frame) {
            end_call_session(inner, id, "error", &error, false, true);
            return Err(error);
        }
        emit_call_state(inner, id, "active", "");
        Ok(())
    }

    pub fn decline_call(&self, id: &str, reason: &str) -> Result<(), String> {
        let inner = &self.inner;
        let peer = {
            let calls = inner
                .calls
                .lock()
                .map_err(|_| "call lock poisoned".to_string())?;
            calls
                .get(id)
                .map(|s| s.peer.clone())
                .ok_or_else(|| "That call is no longer available".to_string())?
        };
        let _ = send_frame_to(
            inner,
            Some(peer),
            Frame::CallDecline {
                id: id.to_string(),
                reason: reason.to_string(),
            },
        );
        end_call_session(inner, id, "declined", reason, false, true);
        Ok(())
    }

    pub fn end_call(&self, id: &str, reason: &str) -> Result<(), String> {
        let inner = &self.inner;
        let peer = {
            let calls = inner
                .calls
                .lock()
                .map_err(|_| "call lock poisoned".to_string())?;
            calls
                .get(id)
                .map(|s| s.peer.clone())
                .ok_or_else(|| "That call is no longer available".to_string())?
        };
        let _ = send_frame_to(
            inner,
            Some(peer),
            Frame::CallEnd {
                id: id.to_string(),
                reason: reason.to_string(),
            },
        );
        end_call_session(inner, id, "ended", reason, false, true);
        Ok(())
    }

    pub fn start_screen(&self, target: String) -> Result<String, String> {
        let inner = &self.inner;
        if target.trim().is_empty() || target == inner.self_public {
            return Err("Pick a device to share your screen with".into());
        }
        if inner.contact(&target).is_none() {
            return Err("That device is not in your contacts".into());
        }
        let id = random_id();
        let peer_name = inner.contact_name(&target);
        let session = ScreenSession {
            id: id.clone(),
            peer: target.clone(),
            peer_name: peer_name.clone(),
            direction: "out".into(),
            state: "ringing".into(),
            stop: None,
        };
        inner
            .screens
            .lock()
            .map_err(|_| "screen lock poisoned".to_string())?
            .insert(id.clone(), session);
        inner.emit(MessengerEvent::ScreenState {
            id: id.clone(),
            state: "ringing".into(),
            peer: target.clone(),
            peer_name,
            detail: String::new(),
        });
        let frame = Frame::ScreenOffer {
            id: id.clone(),
            from_name: inner.self_name.clone(),
        };
        if let Err(error) = send_frame_to(inner, Some(target), frame) {
            if let Ok(mut screens) = inner.screens.lock() {
                screens.remove(&id);
            }
            inner.emit(MessengerEvent::ScreenState {
                id,
                state: "ended".into(),
                peer: String::new(),
                peer_name: String::new(),
                detail: error.clone(),
            });
            return Err(error);
        }
        Ok(id)
    }

    pub fn accept_screen(&self, id: &str) -> Result<(), String> {
        let inner = &self.inner;
        let peer = {
            let mut screens = inner
                .screens
                .lock()
                .map_err(|_| "screen lock poisoned".to_string())?;
            let session = screens
                .get_mut(id)
                .ok_or_else(|| "That screen share is no longer available".to_string())?;
            if session.direction != "in" || session.state != "ringing" {
                return Err("That screen share cannot be accepted".into());
            }
            session.state = "active".into();
            session.peer.clone()
        };
        let frame = Frame::ScreenAccept { id: id.to_string() };
        if let Err(error) = send_frame_to(inner, Some(peer), frame) {
            if let Ok(mut screens) = inner.screens.lock() {
                screens.remove(id);
            }
            return Err(error);
        }
        emit_screen_state(inner, id, "active", "");
        Ok(())
    }

    pub fn decline_screen(&self, id: &str, reason: &str) -> Result<(), String> {
        let inner = &self.inner;
        let peer = {
            let mut screens = inner
                .screens
                .lock()
                .map_err(|_| "screen lock poisoned".to_string())?;
            let session = screens
                .remove(id)
                .ok_or_else(|| "That screen share is no longer available".to_string())?;
            if let Some(stop) = session.stop {
                stop.store(true, Ordering::SeqCst);
            }
            session.peer
        };
        let _ = send_frame_to(
            inner,
            Some(peer),
            Frame::ScreenDecline {
                id: id.to_string(),
                reason: reason.to_string(),
            },
        );
        emit_screen_state(inner, id, "declined", reason);
        Ok(())
    }

    pub fn stop_screen(&self, id: &str, reason: &str) -> Result<(), String> {
        let inner = &self.inner;
        let peer = {
            let mut screens = inner
                .screens
                .lock()
                .map_err(|_| "screen lock poisoned".to_string())?;
            let session = screens
                .remove(id)
                .ok_or_else(|| "That screen share is no longer available".to_string())?;
            if let Some(stop) = session.stop {
                stop.store(true, Ordering::SeqCst);
            }
            session.peer
        };
        let _ = send_frame_to(
            inner,
            Some(peer),
            Frame::ScreenEnd {
                id: id.to_string(),
                reason: reason.to_string(),
            },
        );
        emit_screen_state(inner, id, "ended", reason);
        Ok(())
    }
}

fn emit_call_state(inner: &Arc<Inner>, id: &str, state: &str, detail: &str) {
    let (peer, peer_name) = inner
        .calls
        .lock()
        .ok()
        .and_then(|c| c.get(id).map(|s| (s.peer.clone(), s.peer_name.clone())))
        .unwrap_or_default();
    inner.emit(MessengerEvent::CallState {
        id: id.to_string(),
        state: state.to_string(),
        peer,
        peer_name,
        detail: detail.to_string(),
    });
}

fn emit_screen_state(inner: &Arc<Inner>, id: &str, state: &str, detail: &str) {
    let (peer, peer_name) = inner
        .screens
        .lock()
        .ok()
        .and_then(|s| s.get(id).map(|x| (x.peer.clone(), x.peer_name.clone())))
        .unwrap_or_default();
    inner.emit(MessengerEvent::ScreenState {
        id: id.to_string(),
        state: state.to_string(),
        peer,
        peer_name,
        detail: detail.to_string(),
    });
}

fn end_call_session(
    inner: &Arc<Inner>,
    id: &str,
    state: &str,
    detail: &str,
    send_frame: bool,
    emit: bool,
) {
    let removed = inner
        .calls
        .lock()
        .ok()
        .and_then(|mut calls| calls.remove(id));
    let Some(mut session) = removed else { return };
    session.stop_media();
    if send_frame {
        let _ = send_frame_to(
            inner,
            Some(session.peer.clone()),
            Frame::CallEnd {
                id: id.to_string(),
                reason: detail.to_string(),
            },
        );
    }
    if emit {
        inner.emit(MessengerEvent::CallState {
            id: id.to_string(),
            state: state.to_string(),
            peer: session.peer,
            peer_name: session.peer_name,
            detail: detail.to_string(),
        });
    }
}

fn start_call_media(inner: &Arc<Inner>, call_id: &str) -> Result<(), String> {
    let peer = inner
        .calls
        .lock()
        .ok()
        .and_then(|c| c.get(call_id).map(|s| s.peer.clone()))
        .ok_or_else(|| "call not found".to_string())?;
    let playback_slot: Arc<Mutex<Option<audio::PlaybackHandle>>> = Arc::new(Mutex::new(None));

    let weak_capture = Arc::downgrade(inner);
    let capture_call = call_id.to_string();
    let capture_peer = peer.clone();
    let capture = audio::start_capture(
        move |pcm| {
            let Some(inner) = weak_capture.upgrade() else { return };
            let seq = inner.seq.fetch_add(1, Ordering::SeqCst);
            let frame = Frame::CallAudio {
                id: capture_call.clone(),
                seq,
                pcm: B64.encode(&pcm),
            };
            let _ = send_frame_to(&inner, Some(capture_peer.clone()), frame);
        },
        Box::new({
            let weak = Arc::downgrade(inner);
            let id = call_id.to_string();
            move |error| {
                if let Some(inner) = weak.upgrade() {
                    inner.log(format!("Microphone: {error}"));
                    emit_call_state(&inner, &id, "error", &error);
                }
            }
        }),
    )?;

    let weak_playback = Arc::downgrade(inner);
    let playback_call = call_id.to_string();
    let playback = match audio::start_playback(Box::new(move |error| {
        if let Some(inner) = weak_playback.upgrade() {
            inner.log(format!("Speaker: {error}"));
            emit_call_state(&inner, &playback_call, "error", &error);
        }
    })) {
        Ok(playback) => playback,
        Err(error) => {
            capture.stop();
            return Err(error);
        }
    };
    if let Ok(mut slot) = playback_slot.lock() {
        *slot = Some(playback);
    }
    let mut calls = inner
        .calls
        .lock()
        .map_err(|_| "call lock poisoned".to_string())?;
    let session = calls
        .get_mut(call_id)
        .ok_or_else(|| "call ended before audio started".to_string())?;
    session.capture = Some(capture);
    session.playback = playback_slot;
    Ok(())
}

fn accept_loop(inner: Arc<Inner>, listener: TcpListener) {
    while !inner.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _addr)) => {
                let inner = inner.clone();
                std::thread::spawn(move || {
                    if let Err(error) = handle_incoming(inner.clone(), stream) {
                        if !inner.stop.load(Ordering::SeqCst) {
                            inner.log(format!("Incoming connection failed: {error}"));
                        }
                    }
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(error) => {
                if !inner.stop.load(Ordering::SeqCst) {
                    inner.log(format!("Listener error: {error}"));
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
    }
}

fn handle_incoming(inner: Arc<Inner>, mut stream: TcpStream) -> Result<(), String> {
    let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT));
    let mut nonce = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut nonce);
    let mut greeting = Vec::with_capacity(17);
    greeting.push(1u8);
    greeting.extend_from_slice(&nonce);
    stream
        .write_all(&greeting)
        .map_err(|e| format!("handshake write: {e}"))?;
    let hello_raw = read_u16_frame(&mut stream).map_err(|e| format!("handshake read: {e}"))?;
    let hello: Hello =
        serde_json::from_slice(&hello_raw).map_err(|e| format!("handshake parse: {e}"))?;
    if inner.known_peer(&hello.public).is_none() {
        return Err("unknown device key".into());
    }
    let key = shared_key(&inner.self_public, &hello.public, &inner.subnet)?;
    let mut proof_input = nonce.to_vec();
    proof_input.extend_from_slice(hello.public.as_bytes());
    let expected = hex_hmac(&key, &proof_input);
    if hello.proof != expected {
        return Err("authentication failed".into());
    }
    let mut reply_input = nonce.to_vec();
    reply_input.extend_from_slice(inner.self_public.as_bytes());
    let reply = HelloReply {
        proof: hex_hmac(&key, &reply_input),
    };
    let reply_raw = serde_json::to_vec(&reply).map_err(|e| e.to_string())?;
    write_u16_frame(&mut stream, &reply_raw)?;
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    let name = if hello.name.trim().is_empty() {
        inner.contact_name(&hello.public)
    } else {
        hello.name.clone()
    };
    register_link(inner, hello.public, name, stream)?;
    Ok(())
}

fn connect_to(inner: &Arc<Inner>, public: &str) -> Result<TcpStream, String> {
    let contact = inner
        .contact(public)
        .ok_or_else(|| "device is not in your contacts".to_string())?;
    if contact.ip.trim().is_empty() {
        return Err("device address is missing".into());
    }
    let addr_str = format!("{}:{}", contact.ip.trim(), inner.contact_port(&contact));
    let addr: SocketAddr = addr_str
        .parse()
        .map_err(|_| format!("bad device address {addr_str}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|e| format!("cannot reach {} ({addr_str}): {e}", contact.name))?;
    let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT));
    let mut kind = [0u8; 1];
    stream
        .read_exact(&mut kind)
        .map_err(|e| format!("handshake read: {e}"))?;
    if kind[0] != 1 {
        return Err("unexpected handshake".into());
    }
    let mut nonce = [0u8; 16];
    stream
        .read_exact(&mut nonce)
        .map_err(|e| format!("handshake nonce: {e}"))?;
    let key = shared_key(&inner.self_public, public, &inner.subnet)?;
    let mut proof_input = nonce.to_vec();
    proof_input.extend_from_slice(inner.self_public.as_bytes());
    let hello = Hello {
        public: inner.self_public.clone(),
        name: inner.self_name.clone(),
        proof: hex_hmac(&key, &proof_input),
    };
    let hello_raw = serde_json::to_vec(&hello).map_err(|e| e.to_string())?;
    write_u16_frame(&mut stream, &hello_raw)?;
    let reply_raw = read_u16_frame(&mut stream).map_err(|e| format!("handshake reply: {e}"))?;
    let reply: HelloReply =
        serde_json::from_slice(&reply_raw).map_err(|e| format!("handshake reply: {e}"))?;
    let mut reply_input = nonce.to_vec();
    reply_input.extend_from_slice(public.as_bytes());
    let expected = hex_hmac(&key, &reply_input);
    if reply.proof != expected {
        return Err("authentication failed".into());
    }
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    Ok(stream)
}

fn ensure_link(inner: &Arc<Inner>, public: &str) -> Result<Arc<Link>, String> {
    if public == inner.self_public {
        return Err("cannot connect to self".into());
    }
    if let Ok(links) = inner.links.lock() {
        if let Some(link) = links.get(public) {
            if link.is_alive() {
                return Ok(link.clone());
            }
        }
    }
    let _guard = inner
        .connect_lock
        .lock()
        .map_err(|_| "connect lock poisoned".to_string())?;
    if let Ok(links) = inner.links.lock() {
        if let Some(link) = links.get(public) {
            if link.is_alive() {
                return Ok(link.clone());
            }
        }
    }
    let stream = connect_to(inner, public)?;
    let name = inner.contact_name(public);
    register_link(inner.clone(), public.to_string(), name, stream)
}

fn register_link(
    inner: Arc<Inner>,
    peer_public: String,
    peer_name: String,
    stream: TcpStream,
) -> Result<Arc<Link>, String> {
    let writer = stream
        .try_clone()
        .map_err(|e| format!("link clone failed: {e}"))?;
    let id = inner.link_seq.fetch_add(1, Ordering::SeqCst);
    let link = Arc::new(Link {
        id,
        peer_public: peer_public.clone(),
        peer_name: peer_name.clone(),
        writer: Mutex::new(writer),
        closed: AtomicBool::new(false),
    });
    if let Ok(mut links) = inner.links.lock() {
        if let Some(old) = links.insert(peer_public.clone(), link.clone()) {
            if old.id != link.id {
                old.close();
            }
        }
    }
    if let Ok(mut contacts) = inner.contacts.write() {
        if let Some(contact) = contacts.iter_mut().find(|c| c.public == peer_public) {
            contact.online = true;
            if contact.name.trim().is_empty() && !peer_name.trim().is_empty() {
                contact.name = peer_name.clone();
            }
        }
    }
    inner.emit_state();
    if inner.is_host() {
        send_roster_to(&inner, &link);
        broadcast_roster_except(&inner, Some(&peer_public));
    }

    let reader_inner = inner.clone();
    let reader_link = link.clone();
    std::thread::spawn(move || {
        reader_loop(reader_inner, reader_link, stream);
    });
    Ok(link)
}

fn reader_loop(inner: Arc<Inner>, link: Arc<Link>, mut stream: TcpStream) {
    loop {
        if inner.stop.load(Ordering::SeqCst) || link.closed.load(Ordering::SeqCst) {
            break;
        }
        let raw = match read_frame(&mut stream) {
            Ok(raw) => raw,
            Err(_) => break,
        };
        let envelope: Envelope = match serde_json::from_slice(&raw) {
            Ok(env) => env,
            Err(error) => {
                inner.log(format!("Bad frame: {error}"));
                continue;
            }
        };
        if inner.is_host() && envelope.from != link.peer_public {
            inner.log("Refused spoofed sender");
            continue;
        }
        handle_envelope(&inner, &link.peer_public, envelope);
    }
    link.closed.store(true, Ordering::SeqCst);
    if !inner.stop.load(Ordering::SeqCst) {
        if let Ok(mut links) = inner.links.lock() {
            if let Some(current) = links.get(&link.peer_public) {
                if current.id == link.id {
                    links.remove(&link.peer_public);
                }
            }
        }
        if let Ok(mut contacts) = inner.contacts.write() {
            if let Some(contact) = contacts.iter_mut().find(|c| c.public == link.peer_public) {
                contact.online = false;
            }
        }
        inner.log(format!("{} disconnected", link.peer_name));
        inner.emit_state();
        if inner.is_host() {
            broadcast_roster(&inner);
        }
        // End any calls/screens with that peer.
        let call_ids: Vec<String> = inner
            .calls
            .lock()
            .map(|c| {
                c.values()
                    .filter(|s| s.peer == link.peer_public)
                    .map(|s| s.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for id in call_ids {
            end_call_session(&inner, &id, "ended", "connection lost", false, true);
        }
        let screen_ids: Vec<String> = inner
            .screens
            .lock()
            .map(|s| {
                s.values()
                    .filter(|x| x.peer == link.peer_public)
                    .map(|x| x.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for id in screen_ids {
            if let Ok(mut screens) = inner.screens.lock() {
                if let Some(session) = screens.remove(&id) {
                    if let Some(stop) = session.stop {
                        stop.store(true, Ordering::SeqCst);
                    }
                    inner.emit(MessengerEvent::ScreenState {
                        id: session.id,
                        state: "ended".into(),
                        peer: session.peer,
                        peer_name: session.peer_name,
                        detail: "connection lost".into(),
                    });
                }
            }
        }
    }
}

fn roster_entries(inner: &Arc<Inner>) -> Vec<Contact> {
    let links = inner.links.lock().map(|g| g.clone()).unwrap_or_default();
    let mut entries = vec![Contact {
        public: inner.self_public.clone(),
        name: inner.self_name.clone(),
        ip: inner.bind_ip.clone(),
        online: true,
        is_host: true,
        port: inner.port,
    }];
    if let Ok(contacts) = inner.contacts.read() {
        for contact in contacts.iter().filter(|c| !c.is_host && c.public != inner.self_public) {
            entries.push(Contact {
                public: contact.public.clone(),
                name: contact.name.clone(),
                ip: contact.ip.clone(),
                online: links
                    .get(&contact.public)
                    .map(|l| l.is_alive())
                    .unwrap_or(false),
                is_host: false,
                port: inner.contact_port(contact),
            });
        }
    }
    entries
}

fn send_roster_to(inner: &Arc<Inner>, link: &Arc<Link>) {
    let frame = Frame::Roster {
        entries: roster_entries(inner),
    };
    let envelope = Envelope {
        from: inner.self_public.clone(),
        to: Some(link.peer_public.clone()),
        frame,
    };
    let _ = link.send(&envelope);
}

fn broadcast_roster_except(inner: &Arc<Inner>, skip: Option<&str>) {
    if !inner.is_host() {
        return;
    }
    let entries = roster_entries(inner);
    let links: Vec<Arc<Link>> = inner
        .links
        .lock()
        .map(|g| g.values().cloned().collect())
        .unwrap_or_default();
    for link in links {
        if Some(link.peer_public.as_str()) == skip || !link.is_alive() {
            continue;
        }
        let envelope = Envelope {
            from: inner.self_public.clone(),
            to: Some(link.peer_public.clone()),
            frame: Frame::Roster {
                entries: entries.clone(),
            },
        };
        let _ = link.send(&envelope);
    }
}

fn broadcast_roster(inner: &Arc<Inner>) {
    broadcast_roster_except(inner, None);
}

fn send_frame_to(inner: &Arc<Inner>, to: Option<String>, frame: Frame) -> Result<(), String> {
    let target = to.filter(|t| !t.trim().is_empty());
    if inner.is_host() {
        match target {
            Some(t) if t == inner.self_public => Ok(()),
            Some(t) => {
                let link = ensure_link(inner, &t)?;
                let envelope = Envelope {
                    from: inner.self_public.clone(),
                    to: Some(t),
                    frame,
                };
                link.send(&envelope)
            }
            None => {
                let contacts = inner.contacts_snapshot();
                if contacts.is_empty() {
                    return Err("No devices are connected yet".into());
                }
                let mut sent = 0usize;
                let mut last_error = String::new();
                for contact in contacts.iter().filter(|c| !c.is_host) {
                    match ensure_link(inner, &contact.public) {
                        Ok(link) => {
                            let envelope = Envelope {
                                from: inner.self_public.clone(),
                                to: None,
                                frame: frame.clone(),
                            };
                            match link.send(&envelope) {
                                Ok(()) => sent += 1,
                                Err(error) => last_error = error,
                            }
                        }
                        Err(error) => last_error = error,
                    }
                }
                if sent == 0 {
                    return Err(if last_error.is_empty() {
                        "No devices are connected yet".into()
                    } else {
                        last_error
                    });
                }
                Ok(())
            }
        }
    } else {
        let link = ensure_link(inner, &inner.host_public)?;
        let envelope = Envelope {
            from: inner.self_public.clone(),
            to: target,
            frame,
        };
        link.send(&envelope)
    }
}

fn handle_envelope(inner: &Arc<Inner>, link_peer: &str, envelope: Envelope) {
    let target = envelope.to.clone().filter(|t| !t.trim().is_empty());
    if inner.is_host() {
        let deliver_local = target
            .as_deref()
            .map(|t| t == inner.self_public)
            .unwrap_or(true);
        if deliver_local {
            deliver_frame(inner, &envelope.from, envelope.frame.clone());
        }
        match target {
            Some(t) if t != inner.self_public => {
                if t != envelope.from {
                    if let Ok(link) = ensure_link(inner, &t) {
                        let forwarded = Envelope {
                            from: envelope.from.clone(),
                            to: Some(t),
                            frame: envelope.frame,
                        };
                        if let Err(error) = link.send(&forwarded) {
                            inner.log(format!("Relay failed: {error}"));
                        }
                    } else {
                        inner.log(format!("Relay target {} is offline", inner.contact_name(&t)));
                    }
                }
            }
            _ => {
                // Broadcast (or self-targeted): deliver locally and fan out.
                let links: Vec<Arc<Link>> = inner
                    .links
                    .lock()
                    .map(|g| g.values().cloned().collect())
                    .unwrap_or_default();
                for link in links {
                    if !link.is_alive()
                        || link.peer_public == envelope.from
                        || link.peer_public == link_peer
                    {
                        continue;
                    }
                    let forwarded = Envelope {
                        from: envelope.from.clone(),
                        to: None,
                        frame: envelope.frame.clone(),
                    };
                    let _ = link.send(&forwarded);
                }
                // Peers that are not connected yet still need the broadcast.
                let contacts = inner.contacts_snapshot();
                let linked: Vec<String> = inner
                    .links
                    .lock()
                    .map(|g| g.keys().cloned().collect())
                    .unwrap_or_default();
                for contact in contacts.iter().filter(|c| !c.is_host) {
                    if contact.public == envelope.from
                        || contact.public == link_peer
                        || linked.contains(&contact.public)
                    {
                        continue;
                    }
                    if let Ok(link) = ensure_link(inner, &contact.public) {
                        let forwarded = Envelope {
                            from: envelope.from.clone(),
                            to: None,
                            frame: envelope.frame.clone(),
                        };
                        let _ = link.send(&forwarded);
                    }
                }
            }
        }
    } else {
        let for_me = target
            .as_deref()
            .map(|t| t == inner.self_public)
            .unwrap_or(true);
        if for_me {
            deliver_frame(inner, &envelope.from, envelope.frame);
        }
    }
}

fn deliver_frame(inner: &Arc<Inner>, from_public: &str, frame: Frame) {
    match frame {
        Frame::Roster { entries } => {
            if !inner.is_host() {
                let mut cleaned: Vec<Contact> = entries
                    .into_iter()
                    .filter(|c| c.public != inner.self_public)
                    .collect();
                for contact in cleaned.iter_mut() {
                    if contact.public == inner.host_public {
                        contact.is_host = true;
                        contact.online = true;
                    }
                }
                if let Ok(mut contacts) = inner.contacts.write() {
                    *contacts = cleaned;
                }
                inner.emit_state();
            }
        }
        Frame::Chat {
            id,
            at,
            from_name,
            text,
        } => {
            let message = ChatMessage {
                id,
                at,
                from: from_public.to_string(),
                from_name: if from_name.trim().is_empty() {
                    inner.contact_name(from_public)
                } else {
                    from_name
                },
                text,
                mine: false,
                kind: "text".into(),
                file_name: None,
                file_path: None,
                file_sent: false,
            };
            inner.add_history(message);
        }
        Frame::FileStart {
            id,
            from_name,
            name,
            size,
        } => {
            let dir = paths::received_files_dir();
            if let Err(error) = fs::create_dir_all(&dir) {
                let message = format!("cannot create {}: {error}", dir.display());
                let _ = send_frame_to(
                    inner,
                    Some(from_public.to_string()),
                    Frame::FileError {
                        id: id.clone(),
                        error: message.clone(),
                    },
                );
                inner.emit(MessengerEvent::FileError { id, error: message });
                return;
            }
            let clean = sanitize_file_name(&name);
            let temp_path = dir.join(format!(".{id}.part"));
            match File::create(&temp_path) {
                Ok(file) => {
                    if let Ok(mut files) = inner.incoming_files.lock() {
                        files.insert(
                            id.clone(),
                            IncomingFile {
                                from: from_public.to_string(),
                                from_name: if from_name.trim().is_empty() {
                                    inner.contact_name(from_public)
                                } else {
                                    from_name
                                },
                                name: clean.clone(),
                                size,
                                received: 0,
                                last_emit: 0,
                                temp_path,
                                file,
                            },
                        );
                    }
                    inner.emit(MessengerEvent::FileProgress {
                        id,
                        from: from_public.to_string(),
                        name: clean,
                        sent: 0,
                        total: size,
                    });
                }
                Err(error) => {
                    inner.emit(MessengerEvent::FileError {
                        id,
                        error: format!("cannot save file: {error}"),
                    });
                }
            }
        }
        Frame::FileChunk { id, seq: _, data } => {
            let chunk = match B64.decode(data.as_bytes()) {
                Ok(chunk) => chunk,
                Err(error) => {
                    inner.log(format!("Bad file chunk: {error}"));
                    return;
                }
            };
            let mut progress = None;
            let mut error_out = None;
            if let Ok(mut files) = inner.incoming_files.lock() {
                if let Some(entry) = files.get_mut(&id) {
                    if let Err(error) = entry.file.write_all(&chunk) {
                        error_out = Some(format!("write failed: {error}"));
                        files.remove(&id);
                    } else {
                        entry.received += chunk.len() as u64;
                        if entry.received.saturating_sub(entry.last_emit) >= 256 * 1024
                            || entry.received >= entry.size
                        {
                            entry.last_emit = entry.received;
                            progress = Some((entry.from.clone(), entry.name.clone(), entry.received, entry.size));
                        }
                    }
                }
            }
            if let Some(error) = error_out {
                inner.emit(MessengerEvent::FileError { id, error });
                return;
            }
            if let Some((from, name, sent, total)) = progress {
                inner.emit(MessengerEvent::FileProgress {
                    id,
                    from,
                    name,
                    sent,
                    total,
                });
            }
        }
        Frame::FileDone { id, sha256 } => {
            let entry = inner
                .incoming_files
                .lock()
                .ok()
                .and_then(|mut files| files.remove(&id));
            let Some(entry) = entry else { return };
            let _ = entry.file.sync_all();
            drop(entry.file);
            let digest = match file_sha256(&entry.temp_path) {
                Ok(digest) => digest,
                Err(error) => {
                    let _ = fs::remove_file(&entry.temp_path);
                    inner.emit(MessengerEvent::FileError {
                        id,
                        error: format!("cannot read received file: {error}"),
                    });
                    return;
                }
            };
            if !sha256.trim().is_empty() && !sha256.eq_ignore_ascii_case(&digest) {
                let _ = fs::remove_file(&entry.temp_path);
                inner.emit(MessengerEvent::FileError {
                    id,
                    error: "file checksum mismatch".into(),
                });
                return;
            }
            let final_path = unique_path(&paths::received_files_dir(), &entry.name);
            if let Err(error) = fs::rename(&entry.temp_path, &final_path) {
                let _ = fs::remove_file(&entry.temp_path);
                inner.emit(MessengerEvent::FileError {
                    id,
                    error: format!("cannot save received file: {error}"),
                });
                return;
            }
            let size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(entry.received);
            let path_string = final_path.to_string_lossy().to_string();
            inner.emit(MessengerEvent::FileReceived {
                id: id.clone(),
                from: entry.from.clone(),
                from_name: entry.from_name.clone(),
                name: entry.name.clone(),
                path: path_string.clone(),
                size,
            });
            inner.add_history(ChatMessage {
                id,
                at: now_secs(),
                from: entry.from,
                from_name: entry.from_name,
                text: entry.name.clone(),
                mine: false,
                kind: "file".into(),
                file_name: Some(entry.name),
                file_path: Some(path_string),
                file_sent: false,
            });
        }
        Frame::FileError { id, error } => {
            if let Ok(mut files) = inner.incoming_files.lock() {
                if let Some(entry) = files.remove(&id) {
                    let _ = fs::remove_file(&entry.temp_path);
                }
            }
            inner.emit(MessengerEvent::FileError { id, error });
        }
        Frame::CallOffer { id, from_name } => {
            let peer_name = if from_name.trim().is_empty() {
                inner.contact_name(from_public)
            } else {
                from_name
            };
            let session = CallSession {
                id: id.clone(),
                peer: from_public.to_string(),
                peer_name: peer_name.clone(),
                direction: "in".into(),
                state: "ringing".into(),
                capture: None,
                playback: Arc::new(Mutex::new(None)),
            };
            if let Ok(mut calls) = inner.calls.lock() {
                calls.insert(id.clone(), session);
            }
            inner.emit(MessengerEvent::CallState {
                id,
                state: "ringing".into(),
                peer: from_public.to_string(),
                peer_name,
                detail: String::new(),
            });
        }
        Frame::CallAccept { id } => {
            let start = inner
                .calls
                .lock()
                .ok()
                .and_then(|mut calls| {
                    let session = calls.get_mut(&id)?;
                    if session.direction == "out" && session.state == "ringing" {
                        session.state = "active".into();
                        Some(session.peer.clone())
                    } else {
                        None
                    }
                });
            if let Some(peer) = start {
                if let Err(error) = start_call_media(inner, &id) {
                    let _ = send_frame_to(
                        inner,
                        Some(peer),
                        Frame::CallEnd {
                            id: id.clone(),
                            reason: format!("audio unavailable: {error}"),
                        },
                    );
                    end_call_session(
                        inner,
                        &id,
                        "ended",
                        &format!("audio unavailable: {error}"),
                        false,
                        true,
                    );
                } else {
                    emit_call_state(inner, &id, "active", "");
                }
            }
        }
        Frame::CallDecline { id, reason } => {
            end_call_session(inner, &id, "declined", &reason, false, true);
        }
        Frame::CallAudio { id, seq: _, pcm } => {
            let playback = inner.calls.lock().ok().and_then(|calls| {
                calls
                    .get(&id)
                    .filter(|s| s.state == "active")
                    .map(|s| s.playback.clone())
            });
            if let Some(slot) = playback {
                if let Ok(bytes) = B64.decode(pcm.as_bytes()) {
                    if let Ok(guard) = slot.lock() {
                        if let Some(handle) = guard.as_ref() {
                            let _ = handle.write(&bytes);
                        }
                    }
                }
            }
        }
        Frame::CallEnd { id, reason } => {
            end_call_session(inner, &id, "ended", &reason, false, true);
        }
        Frame::ScreenOffer { id, from_name } => {
            let peer_name = if from_name.trim().is_empty() {
                inner.contact_name(from_public)
            } else {
                from_name
            };
            let session = ScreenSession {
                id: id.clone(),
                peer: from_public.to_string(),
                peer_name: peer_name.clone(),
                direction: "in".into(),
                state: "ringing".into(),
                stop: None,
            };
            if let Ok(mut screens) = inner.screens.lock() {
                screens.insert(id.clone(), session);
            }
            inner.emit(MessengerEvent::ScreenState {
                id,
                state: "ringing".into(),
                peer: from_public.to_string(),
                peer_name,
                detail: String::new(),
            });
        }
        Frame::ScreenAccept { id } => {
            let target = inner.screens.lock().ok().and_then(|mut screens| {
                let session = screens.get_mut(&id)?;
                if session.direction == "out" && session.state == "ringing" {
                    session.state = "active".into();
                    Some(session.peer.clone())
                } else {
                    None
                }
            });
            if let Some(peer) = target {
                let stop = Arc::new(AtomicBool::new(false));
                if let Ok(mut screens) = inner.screens.lock() {
                    if let Some(session) = screens.get_mut(&id) {
                        session.stop = Some(stop.clone());
                    }
                }
                spawn_screen_share(inner.clone(), id.clone(), peer, stop);
                emit_screen_state(inner, &id, "active", "");
            }
        }
        Frame::ScreenDecline { id, reason } => {
            if let Ok(mut screens) = inner.screens.lock() {
                if let Some(session) = screens.remove(&id) {
                    if let Some(stop) = session.stop {
                        stop.store(true, Ordering::SeqCst);
                    }
                    inner.emit(MessengerEvent::ScreenState {
                        id: session.id,
                        state: "declined".into(),
                        peer: session.peer,
                        peer_name: session.peer_name,
                        detail: reason,
                    });
                }
            }
        }
        Frame::ScreenFrame { id, seq: _, jpeg } => {
            let session = inner.screens.lock().ok().and_then(|screens| {
                screens
                    .get(&id)
                    .filter(|s| s.state == "active")
                    .map(|s| (s.peer.clone(), s.peer_name.clone()))
            });
            if let Some((peer, peer_name)) = session {
                inner.emit(MessengerEvent::ScreenFrame {
                    id,
                    from: peer,
                    from_name: peer_name,
                    jpeg,
                });
            }
        }
        Frame::ScreenEnd { id, reason } => {
            if let Ok(mut screens) = inner.screens.lock() {
                if let Some(session) = screens.remove(&id) {
                    if let Some(stop) = session.stop {
                        stop.store(true, Ordering::SeqCst);
                    }
                    inner.emit(MessengerEvent::ScreenState {
                        id: session.id,
                        state: "ended".into(),
                        peer: session.peer,
                        peer_name: session.peer_name,
                        detail: reason,
                    });
                }
            }
        }
    }
}

fn spawn_screen_share(inner: Arc<Inner>, id: String, peer: String, stop: Arc<AtomicBool>) {
    let weak = Arc::downgrade(&inner);
    std::thread::spawn(move || {
        let mut seq = 0u64;
        loop {
            if stop.load(Ordering::SeqCst) || inner.stop.load(Ordering::SeqCst) {
                break;
            }
            let started = Instant::now();
            match capture::capture_screen_jpeg(55) {
                Ok(jpeg) => {
                    let Some(inner) = weak.upgrade() else { return };
                    let frame = Frame::ScreenFrame {
                        id: id.clone(),
                        seq,
                        jpeg: B64.encode(&jpeg),
                    };
                    if let Err(error) = send_frame_to(&inner, Some(peer.clone()), frame) {
                        let _ = stop_screen_on_error(&inner, &id, &error);
                        return;
                    }
                    seq += 1;
                }
                Err(error) => {
                    if let Some(inner) = weak.upgrade() {
                        let _ = stop_screen_on_error(&inner, &id, &error);
                    }
                    return;
                }
            }
            let elapsed = started.elapsed();
            let frame_time = Duration::from_millis(400);
            if elapsed < frame_time {
                let mut slept = Duration::ZERO;
                let remaining = frame_time - elapsed;
                while slept < remaining && !stop.load(Ordering::SeqCst) {
                    let step = Duration::from_millis(50).min(remaining - slept);
                    std::thread::sleep(step);
                    slept += step;
                }
            }
        }
    });
}

fn stop_screen_on_error(inner: &Arc<Inner>, id: &str, error: &str) -> Result<(), String> {
    let peer = inner
        .screens
        .lock()
        .ok()
        .and_then(|mut screens| screens.remove(id))
        .map(|session| {
            if let Some(stop) = session.stop {
                stop.store(true, Ordering::SeqCst);
            }
            session.peer
        });
    inner.emit(MessengerEvent::ScreenState {
        id: id.to_string(),
        state: "error".into(),
        peer: peer.clone().unwrap_or_default(),
        peer_name: String::new(),
        detail: error.to_string(),
    });
    if let Some(peer) = peer {
        let _ = send_frame_to(
            inner,
            Some(peer),
            Frame::ScreenEnd {
                id: id.to_string(),
                reason: error.to_string(),
            },
        );
    }
    Ok(())
}

fn sanitize_file_name(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "file".into()
    } else {
        cleaned
    }
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = path.extension().and_then(|s| s.to_str());
    for index in 1..10_000 {
        let file_name = match ext {
            Some(ext) => format!("{stem} ({index}).{ext}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = dir.join(file_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}", random_id()))
}

fn file_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Convenience used by the app: build guest identity and update host's peer
/// list after settings/state change.
pub fn host_contacts_from(settings: &Settings, state: &State) -> Vec<Contact> {
    state
        .enabled_peers()
        .into_iter()
        .map(|peer| Contact {
            public: peer.public.clone(),
            name: if peer.name.trim().is_empty() {
                "Peer".into()
            } else {
                peer.name.clone()
            },
            ip: peer.ip.clone(),
            online: false,
            is_host: false,
            port: settings.messenger_port,
        })
        .collect()
}

/// Validate that a guest config contains a usable identity (used by tests).
pub fn guest_public_from_config(config: &str) -> Option<String> {
    let conf = WgConf::parse(config);
    let private = conf.get("Interface", "PrivateKey", "");
    keys::public_from_private(&private).ok()
}
