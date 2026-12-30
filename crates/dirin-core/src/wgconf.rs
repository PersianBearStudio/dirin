//! The small ini dialect WireGuard configs use.

use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct WgConf {
    /// list of (section name, [(key, value), ...])
    pub sections: Vec<(String, Vec<(String, String)>)>,
}

impl WgConf {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        Ok(Self::parse(&fs::read_to_string(path)?))
    }

    pub fn parse(text: &str) -> Self {
        let mut conf = WgConf::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let name = line[1..line.len() - 1].trim().to_string();
                conf.sections.push((name, Vec::new()));
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if conf.sections.is_empty() {
                conf.sections.push(("Interface".into(), Vec::new()));
            }
            let section = conf.sections.last_mut().unwrap();
            section
                .1
                .push((key.trim().to_string(), value.trim().to_string()));
        }
        conf
    }

    pub fn dumps(&self, header: &str) -> String {
        let mut out: Vec<String> = Vec::new();
        if !header.is_empty() {
            for line in header.lines() {
                out.push(format!("# {line}"));
            }
            out.push(String::new());
        }
        for (name, items) in &self.sections {
            out.push(format!("[{name}]"));
            for (key, value) in items {
                out.push(format!("{key} = {value}"));
            }
            out.push(String::new());
        }
        let mut text = out.join("\n");
        while text.ends_with('\n') {
            text.pop();
        }
        text.push('\n');
        text
    }

    pub fn save(&self, path: &Path, header: &str) -> std::io::Result<()> {
        fs::write(path, self.dumps(header))
    }

    fn section(&self, name: &str) -> Option<&(String, Vec<(String, String)>)> {
        self.sections
            .iter()
            .find(|(section, _)| section.eq_ignore_ascii_case(name))
    }

    fn section_mut(&mut self, name: &str) -> Option<&mut (String, Vec<(String, String)>)> {
        self.sections
            .iter_mut()
            .find(|(section, _)| section.eq_ignore_ascii_case(name))
    }

    pub fn get(&self, section: &str, key: &str, default: &str) -> String {
        let Some((_, items)) = self.section(section) else {
            return default.to_string();
        };
        items
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| default.to_string())
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        if self.section(section).is_none() {
            self.sections
                .push((section.to_string(), Vec::new()));
        }
        let (_, items) = self.section_mut(section).unwrap();
        if let Some((_, existing)) = items
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
        {
            *existing = value.to_string();
            return;
        }
        items.push((key.to_string(), value.to_string()));
    }

    pub fn setting(&mut self, key: &str, value: &str) {
        self.set("Interface", key, value);
    }
}
