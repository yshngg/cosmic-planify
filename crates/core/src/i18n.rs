use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Default)]
pub struct Translator {
    entries: HashMap<String, String>,
}

impl Translator {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn from_po_file(path: impl AsRef<Path>) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let entries = parse_po(&content);
        Ok(Self { entries })
    }

    pub fn from_po_dir(dir: impl AsRef<Path>, locale: &str) -> Result<Self> {
        let dir = dir.as_ref();
        let candidates = locale_candidates(locale);
        for candidate in candidates {
            let path: PathBuf = dir.join(format!("{candidate}.po"));
            if path.exists() {
                return Self::from_po_file(path);
            }
        }
        Ok(Self::empty())
    }

    pub fn tr<'a>(&'a self, msgid: &'a str) -> &'a str {
        self.entries
            .get(msgid)
            .filter(|value| !value.is_empty())
            .map(String::as_str)
            .unwrap_or(msgid)
    }

    pub fn entries(&self) -> &HashMap<String, String> {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn locale_candidates(locale: &str) -> Vec<String> {
    let normalized = locale.trim().to_string();
    if normalized.is_empty() {
        return vec![];
    }
    let mut result = vec![normalized.clone()];
    let base = normalized.split(['_', '-', '.', '@']).next().unwrap_or(&normalized).to_string();
    if base != normalized {
        result.push(base);
    }
    result
}

/// Minimal gettext `.po` parser supporting multiline strings, comments,
/// fuzzy skipping, and the header entry. Plural forms are skipped.
pub fn parse_po(content: &str) -> HashMap<String, String> {
    let mut entries = HashMap::new();
    let mut msgid = String::new();
    let mut msgstr = String::new();
    let mut active_field: Option<Field> = None;
    let mut fuzzy = false;
    let mut ignore_entry = false;
    let mut in_plural = false;

    fn flush(
        entries: &mut HashMap<String, String>,
        msgid: &mut String,
        msgstr: &mut String,
        fuzzy: &mut bool,
        ignore_entry: &mut bool,
        in_plural: &mut bool,
    ) {
        if !msgid.is_empty() && !*fuzzy && !*ignore_entry && !*in_plural {
            entries.insert(msgid.clone(), msgstr.clone());
        }
        msgid.clear();
        msgstr.clear();
        *fuzzy = false;
        *ignore_entry = false;
        *in_plural = false;
    }

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush(
                &mut entries,
                &mut msgid,
                &mut msgstr,
                &mut fuzzy,
                &mut ignore_entry,
                &mut in_plural,
            );
            active_field = None;
            continue;
        }
        if line.starts_with('#') {
            if line.starts_with("#,") && line.contains("fuzzy") {
                fuzzy = true;
            }
            continue;
        }
        if line.starts_with("msgctxt") {
            ignore_entry = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid_plural") {
            let _ = rest;
            in_plural = true;
            continue;
        }
        if line.starts_with("msgstr[") {
            in_plural = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid") {
            if !msgid.is_empty() || !msgstr.is_empty() {
                flush(
                    &mut entries,
                    &mut msgid,
                    &mut msgstr,
                    &mut fuzzy,
                    &mut ignore_entry,
                    &mut in_plural,
                );
            }
            msgid = parse_quoted(rest.trim()).unwrap_or_default();
            active_field = Some(Field::MsgId);
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgstr") {
            if rest.starts_with('[') {
                in_plural = true;
            } else {
                msgstr = parse_quoted(rest.trim()).unwrap_or_default();
                active_field = Some(Field::MsgStr);
            }
            continue;
        }
        if line.starts_with('"') {
            if let Some(value) = parse_quoted(line) {
                match active_field {
                    Some(Field::MsgId) => msgid.push_str(&value),
                    Some(Field::MsgStr) => msgstr.push_str(&value),
                    None => {}
                }
            }
        }
    }
    flush(&mut entries, &mut msgid, &mut msgstr, &mut fuzzy, &mut ignore_entry, &mut in_plural);
    entries.remove("");
    entries
}

enum Field {
    MsgId,
    MsgStr,
}

fn parse_quoted(value: &str) -> Option<String> {
    let value = value.trim();
    if !value.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = value[1..].chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => break,
            },
            other => out.push(other),
        }
    }
    Some(out)
}

pub fn po_dir_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(dir) = std::env::var("COSMIC_PLANIFY_PO_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("../share/cosmic-planify/po"));
            candidates.push(parent.join("../../po"));
        }
    }
    candidates.push(PathBuf::from("po"));
    candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../po")));
    candidates
}

pub fn load_system_translator(locale: &str) -> Result<Translator> {
    for dir in po_dir_candidates() {
        if dir.exists() {
            let translator = Translator::from_po_dir(&dir, locale)?;
            if !translator.is_empty() {
                return Ok(translator);
            }
        }
    }
    Ok(Translator::empty())
}

#[allow(dead_code)]
fn _keep_error_used(_: Error) -> Result<()> {
    Ok(())
}
