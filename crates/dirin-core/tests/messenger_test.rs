use std::net::TcpListener;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use dirin_core::keys;
use dirin_core::messenger::{Contact, Messenger, MessengerEvent, MessengerIdentity};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn wait_for<F>(
    rx: &mpsc::Receiver<MessengerEvent>,
    timeout: Duration,
    mut f: F,
) -> Option<MessengerEvent>
where
    F: FnMut(&MessengerEvent) -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(event) => {
                if f(&event) {
                    return Some(event);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    None
}

fn identities() -> (MessengerIdentity, MessengerIdentity, String, String) {
    let (_host_private, host_public) = keys::gen_keypair();
    let (_guest_private, guest_public) = keys::gen_keypair();
    let host_port = free_port();
    let guest_port = free_port();
    let subnet = "10.8.0.0/24".to_string();
    let host = MessengerIdentity {
        role: "host".into(),
        self_public: host_public.clone(),
        self_name: "Host".into(),
        host_public: host_public.clone(),
        bind_ip: "127.0.0.1".into(),
        port: host_port,
        subnet: subnet.clone(),
        contacts: vec![Contact {
            public: guest_public.clone(),
            name: "Guest".into(),
            ip: "127.0.0.1".into(),
            online: false,
            is_host: false,
            port: guest_port,
        }],
    };
    let guest = MessengerIdentity {
        role: "guest".into(),
        self_public: guest_public.clone(),
        self_name: "Guest".into(),
        host_public: host_public.clone(),
        bind_ip: "127.0.0.1".into(),
        port: guest_port,
        subnet,
        contacts: vec![Contact {
            public: host_public.clone(),
            name: "Host".into(),
            ip: "127.0.0.1".into(),
            online: false,
            is_host: true,
            port: host_port,
        }],
    };
    (host, guest, host_public, guest_public)
}

#[test]
fn messenger_text_file_and_events() {
    let _guard = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("dirin-msg-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("DIRIN_CONFIG_DIR", &dir);
    std::env::set_var("DIRIN_RECEIVED_DIR", dir.join("received"));

    let (host_id, guest_id, host_public, guest_public) = identities();
    let (host_tx, host_rx) = mpsc::channel();
    let (guest_tx, guest_rx) = mpsc::channel();
    let host = Messenger::start(host_id, host_tx).expect("host start");
    let guest = Messenger::start(guest_id, guest_tx).expect("guest start");

    // Guest sends first, which connects to host and authenticates.
    let msg = guest.send_text("hello host").expect("guest send");
    assert!(msg.mine);
    wait_for(&host_rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::Message { message } if message.text == "hello host" && !message.mine)
    })
    .expect("host should receive guest text");

    // Host broadcasts to guest.
    host.send_text("hello guest").expect("host send");
    wait_for(&guest_rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::Message { message } if message.text == "hello guest" && !message.mine)
    })
    .expect("guest should receive host text");

    let guest_contacts = guest.contacts();
    assert!(guest_contacts.iter().any(|c| c.public == host_public));
    let host_contacts = host.contacts();
    assert!(host_contacts
        .iter()
        .any(|c| c.public == guest_public && c.online));

    // File from guest to host.
    let payload = b"Dirin file payload over messenger 1234567890".repeat(200);
    let file_id = guest
        .send_file(Some(host_public.clone()), "hello.txt".into(), payload.clone())
        .expect("send file");
    let received = wait_for(&host_rx, Duration::from_secs(10), |e| {
        matches!(e, MessengerEvent::FileReceived { id, .. } if id == &file_id)
    })
    .expect("host should receive file");
    let path = if let MessengerEvent::FileReceived { path, size, .. } = received {
        assert_eq!(size, payload.len() as u64);
        path
    } else {
        unreachable!()
    };
    let saved = std::fs::read(&path).expect("saved file readable");
    assert_eq!(saved, payload);
    wait_for(&guest_rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::FileSent { id } if id == &file_id)
    })
    .expect("sender should see file_sent");
    assert!(guest
        .history()
        .iter()
        .any(|m| m.id == file_id && m.file_sent));

    // Call signaling: offer rings on host; host accepts; media may fail in
    // headless environments, either way the state machine settles.
    let call_id = guest
        .start_call(host_public.clone())
        .expect("call offer sent");
    wait_for(&host_rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::CallState { id, state, .. } if id == &call_id && state == "ringing")
    })
    .expect("host should see ringing call");
    match host.accept_call(&call_id) {
        Ok(()) => {
            wait_for(&guest_rx, Duration::from_secs(5), |e| {
                matches!(e, MessengerEvent::CallState { id, state, .. } if id == &call_id && state == "active")
            });
            let _ = guest.end_call(&call_id, "done");
        }
        Err(_) => {
            wait_for(&guest_rx, Duration::from_secs(5), |e| {
                matches!(e, MessengerEvent::CallState { id, .. } if id == &call_id)
            });
        }
    }

    // Screen share signaling with real capture under the test display.
    let screen_id = guest
        .start_screen(host_public.clone())
        .expect("screen offer sent");
    wait_for(&host_rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::ScreenState { id, state, .. } if id == &screen_id && state == "ringing")
    })
    .expect("host should see ringing screen");
    let _ = host.accept_screen(&screen_id);
    let frame = wait_for(&host_rx, Duration::from_secs(8), |e| {
        matches!(e, MessengerEvent::ScreenFrame { id, .. } if id == &screen_id)
    });
    if let Some(MessengerEvent::ScreenFrame { jpeg, .. }) = frame {
        assert!(jpeg.len() > 100);
    }
    let _ = guest.stop_screen(&screen_id, "done");

    guest.stop();
    host.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn messenger_relays_between_two_guests() {
    let _guard = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("dirin-relay-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("DIRIN_CONFIG_DIR", &dir);
    std::env::set_var("DIRIN_RECEIVED_DIR", dir.join("received"));

    let (_hp, host_public) = keys::gen_keypair();
    let (_g1p, g1_public) = keys::gen_keypair();
    let (_g2p, g2_public) = keys::gen_keypair();
    let host_port = free_port();
    let g1_port = free_port();
    let g2_port = free_port();
    let subnet = "10.8.0.0/24".to_string();
    let host_contact = |public: &str, name: &str, port: u16| Contact {
        public: public.to_string(),
        name: name.into(),
        ip: "127.0.0.1".into(),
        online: false,
        is_host: true,
        port,
    };
    let host = MessengerIdentity {
        role: "host".into(),
        self_public: host_public.clone(),
        self_name: "Host".into(),
        host_public: host_public.clone(),
        bind_ip: "127.0.0.1".into(),
        port: host_port,
        subnet: subnet.clone(),
        contacts: vec![
            Contact {
                public: g1_public.clone(),
                name: "Guest1".into(),
                ip: "127.0.0.1".into(),
                online: false,
                is_host: false,
                port: g1_port,
            },
            Contact {
                public: g2_public.clone(),
                name: "Guest2".into(),
                ip: "127.0.0.1".into(),
                online: false,
                is_host: false,
                port: g2_port,
            },
        ],
    };
    let guest = |name: &str, public: &str, port: u16| MessengerIdentity {
        role: "guest".into(),
        self_public: public.to_string(),
        self_name: name.into(),
        host_public: host_public.clone(),
        bind_ip: "127.0.0.1".into(),
        port,
        subnet: subnet.clone(),
        contacts: vec![host_contact(&host_public, "Host", host_port)],
    };
    let (htx, hrx) = mpsc::channel();
    let (g1tx, g1rx) = mpsc::channel();
    let (g2tx, g2rx) = mpsc::channel();
    let host = Messenger::start(host, htx).expect("host start");
    let g1 = Messenger::start(guest("Guest1", &g1_public, g1_port), g1tx).expect("g1 start");
    let g2 = Messenger::start(guest("Guest2", &g2_public, g2_port), g2tx).expect("g2 start");

    // Both guests talk to the host once so they learn the roster.
    g1.send_text("g1 online").expect("g1 hello");
    g2.send_text("g2 online").expect("g2 hello");
    wait_for(&hrx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::Message { message } if message.text == "g2 online")
    })
    .expect("host sees g2");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline
        && !g1.contacts().iter().any(|c| c.public == g2_public && !c.is_host)
    {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(g1.contacts().iter().any(|c| c.public == g2_public));

    // Guest1 broadcasts: host and guest2 receive it.
    g1.send_text("hello everyone").expect("g1 broadcast");
    wait_for(&hrx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::Message { message } if message.text == "hello everyone")
    })
    .expect("host sees broadcast");
    wait_for(&g2rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::Message { message } if message.text == "hello everyone")
    })
    .expect("g2 sees broadcast");

    // Guest2 replies; guest1 should receive it through the host.
    g2.send_text("hi from g2").expect("g2 broadcast");
    wait_for(&g1rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::Message { message } if message.text == "hi from g2")
    })
    .expect("g1 sees g2 broadcast");

    // Guest1 sends a file directly to guest2 via host relay.
    let payload = b"relayed file content".repeat(100);
    let file_id = g1
        .send_file(Some(g2_public.clone()), "relay.bin".into(), payload.clone())
        .expect("g1 file");
    let got = wait_for(&g2rx, Duration::from_secs(10), |e| {
        matches!(e, MessengerEvent::FileReceived { id, .. } if id == &file_id)
    })
    .expect("g2 gets relayed file");
    if let MessengerEvent::FileReceived { path, .. } = got {
        assert_eq!(std::fs::read(path).unwrap(), payload);
    }

    // Call signaling relayed guest1 -> host -> guest2.
    let call_id = g1.start_call(g2_public.clone()).expect("relayed call");
    wait_for(&g2rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::CallState { id, state, .. } if id == &call_id && state == "ringing")
    })
    .expect("g2 sees ringing");
    let _ = g2.decline_call(&call_id, "busy");
    wait_for(&g1rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::CallState { id, state, .. } if id == &call_id && state == "declined")
    })
    .expect("g1 sees decline");

    // Screen share relayed guest1 -> guest2.
    let screen_id = g1.start_screen(g2_public.clone()).expect("relayed screen");
    wait_for(&g2rx, Duration::from_secs(5), |e| {
        matches!(e, MessengerEvent::ScreenState { id, state, .. } if id == &screen_id && state == "ringing")
    })
    .expect("g2 sees screen offer");
    let _ = g2.accept_screen(&screen_id);
    let frame = wait_for(&g2rx, Duration::from_secs(8), |e| {
        matches!(e, MessengerEvent::ScreenFrame { id, .. } if id == &screen_id)
    });
    assert!(frame.is_some(), "g2 should get screen frames via relay");
    let _ = g1.stop_screen(&screen_id, "done");

    g1.stop();
    g2.stop();
    host.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
