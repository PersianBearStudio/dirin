//! A tiny ini reader/writer that keeps comments and section order.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct Ini {
    pub lines: Vec<String>,
}

impl Ini {
    pub fn load(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        Ini {
            lines: text.lines().map(|line| line.to_string()).collect(),
        }
    }

    pub fn parse(text: &str) -> Self {
        Ini {
            lines: text.lines().map(|line| line.to_string()).collect(),
        }
    }

    fn bounds(&self, section: &str) -> Option<(usize, usize)> {
        let mut start: Option<usize> = None;
        for (index, line) in self.lines.iter().enumerate() {
            let stripped = line.trim();
            if stripped.starts_with('[') && stripped.ends_with(']') {
                let name = stripped[1..stripped.len() - 1].trim();
                if let Some(s) = start {
                    return Some((s, index));
                }
                if name.eq_ignore_ascii_case(section) {
                    start = Some(index + 1);
                }
            }
        }
        start.map(|s| (s, self.lines.len()))
    }

    pub fn get(&self, section: &str, key: &str, default: &str) -> String {
        let Some((start, end)) = self.bounds(section) else {
            return default.to_string();
        };
        for line in &self.lines[start..end] {
            let stripped = line.trim();
            if stripped.is_empty() || stripped.starts_with('#') || stripped.starts_with(';') {
                continue;
            }
            if let Some((name, value)) = stripped.split_once('=') {
                if name.trim().eq_ignore_ascii_case(key) {
                    return value.trim().to_string();
                }
            }
        }
        default.to_string()
    }

    pub fn get_int(&self, section: &str, key: &str, default: i64) -> i64 {
        self.get(section, key, &default.to_string())
            .trim()
            .parse()
            .unwrap_or(default)
    }

    pub fn sections(&self) -> Vec<String> {
        self.lines
            .iter()
            .filter_map(|line| {
                let stripped = line.trim();
                if stripped.starts_with('[') && stripped.ends_with(']') {
                    Some(stripped[1..stripped.len() - 1].trim().to_string())
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let Some((start, end)) = self.bounds(section) else {
            if self
                .lines
                .last()
                .map(|line| !line.trim().is_empty())
                .unwrap_or(false)
            {
                self.lines.push(String::new());
            }
            self.lines.push(format!("[{section}]"));
            self.lines.push(format!("{key} = {value}"));
            return;
        };
        for index in start..end {
            let stripped = self.lines[index].trim();
            if stripped.is_empty() || stripped.starts_with('#') || stripped.starts_with(';') {
                continue;
            }
            if let Some((name, _)) = stripped.split_once('=') {
                if name.trim().eq_ignore_ascii_case(key) {
                    self.lines[index] = format!("{key} = {value}");
                    return;
                }
            }
        }
        let mut insert = start;
        for index in start..end {
            if !self.lines[index].trim().is_empty() {
                insert = index + 1;
            }
        }
        self.lines.insert(insert, format!("{key} = {value}"));
    }

    pub fn update(&mut self, section: &str, values: &[(&str, String)]) {
        for (key, value) in values {
            self.set(section, key, value);
        }
    }

    pub fn update_map(&mut self, section: &str, values: &BTreeMap<&str, String>) {
        for (key, value) in values {
            self.set(section, key, value);
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut text = self.lines.join("\n");
        while text.ends_with('\n') {
            text.pop();
        }
        text.push('\n');
        fs::write(path, text)
    }
}
