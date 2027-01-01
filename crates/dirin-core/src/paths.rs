//! Filesystem locations. Everything the app writes lives in one private dir.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn home_dir() -> PathBuf {
    if let Ok(home) = env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home);
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        if !profile.is_empty() {
            return PathBuf::from(profile);
        }
    }
    PathBuf::from(".")
}

pub fn config_dir() -> PathBuf {
    if let Ok(dir) = env::var("DIRIN_CONFIG_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if cfg!(windows) {
        if let Ok(appdata) = env::var("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("dirin");
            }
        }
    }
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("dirin");
        }
    }
    home_dir().join(".config").join("dirin")
}

pub fn settings_file() -> PathBuf {
    config_dir().join("settings.ini")
}
pub fn secrets_file() -> PathBuf {
    config_dir().join("secrets.ini")
}
pub fn state_file() -> PathBuf {
    config_dir().join("state.json")
}
pub fn log_file() -> PathBuf {
    config_dir().join("dirin.log")
}
pub fn guest_dir() -> PathBuf {
    config_dir().join("guest")
}
pub fn guest_profile_file() -> PathBuf {
    guest_dir().join("profile.json")
}
pub fn guest_conf_file() -> PathBuf {
    guest_dir().join("dirin-guest.conf")
}
pub fn messenger_dir() -> PathBuf {
    config_dir().join("messenger")
}
pub fn received_files_dir() -> PathBuf {
    if let Ok(dir) = env::var("DIRIN_RECEIVED_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    home_dir().join("Downloads").join("Dirin")
}

pub fn out_dir() -> PathBuf {
    if let Ok(dir) = env::var("DIRIN_OUT_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    home_dir().join("Dirin")
}

pub fn wg_dir() -> PathBuf {
    if cfg!(windows) {
        let program_data = env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
        PathBuf::from(program_data).join("Dirin")
    } else {
        PathBuf::from("/etc/wireguard")
    }
}

pub fn program_data_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into())).join("Dirin")
    } else {
        wg_dir()
    }
}

pub fn ensure_config_dir() -> io::Result<PathBuf> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Ok(dir)
}

/// Write a file that holds secrets: 0600, atomic replace.
pub fn secure_write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    let owner = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(path)
            .ok()
            .map(|meta| (meta.uid(), meta.gid()))
            .or_else(|| {
                path.parent()
                    .and_then(|parent| fs::metadata(parent).ok())
                    .map(|meta| (meta.uid(), meta.gid()))
            })
    };
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into())
    ));
    fs::write(&tmp, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        if let Some((uid, gid)) = owner {
            let _ = std::os::unix::fs::chown(&tmp, Some(uid), Some(gid));
        }
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn redact(text: &str) -> String {
    text.lines()
        .map(|line| {
            let stripped = line.trim().to_ascii_lowercase();
            if stripped.starts_with("privatekey") || stripped.starts_with("presharedkey") {
                if let Some((key, _)) = line.split_once('=') {
                    format!("{key}=<hidden>")
                } else {
                    "<hidden>".into()
                }
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn scrub_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, item) in map {
                let lower = key.to_ascii_lowercase();
                if lower.contains("private")
                    || lower.contains("secret")
                    || lower.contains("password")
                    || lower.contains("preshared")
                {
                    out.insert(key.clone(), serde_json::Value::String("<hidden>".into()));
                } else {
                    out.insert(key.clone(), scrub_json(item));
                }
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(scrub_json).collect())
        }
        serde_json::Value::String(text) => {
            serde_json::Value::String(redact(text))
        }
        other => other.clone(),
    }
}
