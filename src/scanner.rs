use crate::models::{JunkItem, Leftover, ScanMode};
use crate::registry::root_name;
use std::path::PathBuf;
use winreg::RegKey;
use winreg::enums::*;

pub(crate) fn scan_leftovers(name: &str, install_location: &str, mode: ScanMode) -> Vec<Leftover> {
    let needle = name.to_lowercase();
    let needle_compact: String = needle.chars().filter(|c| c.is_alphanumeric()).collect();
    let mut found: Vec<Leftover> = Vec::new();

    let strong_match = |cand: &str| {
        let lc = cand.to_lowercase();
        let compact: String = lc.chars().filter(|c| c.is_alphanumeric()).collect();
        if needle.is_empty() {
            return false;
        }
        lc == needle
            || compact == needle_compact
            || lc.starts_with(&needle)
            || needle.starts_with(&lc)
    };
    let weak_match = |cand: &str| {
        let lc = cand.to_lowercase();
        let compact: String = lc.chars().filter(|c| c.is_alphanumeric()).collect();
        needle_compact.len() >= 4 && (lc.contains(&needle) || compact.contains(&needle_compact))
    };

    let uninstall_roots = [
        (
            HKEY_LOCAL_MACHINE,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
    ];
    for (root, path) in uninstall_roots {
        let Ok(key) = RegKey::predef(root).open_subkey(path) else {
            continue;
        };
        for kname in key.enum_keys().filter_map(|k| k.ok()) {
            let mut hit = strong_match(&kname);
            if !hit && let Ok(sub) = key.open_subkey(&kname) {
                let dn: String = sub.get_value("DisplayName").unwrap_or_default();
                hit = strong_match(&dn)
                    || (mode != ScanMode::Safe
                        && weak_match(&dn)
                        && dn.to_lowercase().contains(&needle));
            }
            if hit {
                found.push(Leftover {
                    kind: "regkey".into(),
                    path: format!("{}\\{}\\{}", root_name(root), path, kname),
                    checked: mode == ScanMode::Advanced,
                });
            }
        }
    }

    if mode == ScanMode::Advanced {
        let software_roots = [
            (HKEY_LOCAL_MACHINE, "Software"),
            (HKEY_CURRENT_USER, "Software"),
        ];
        for (root, path) in software_roots {
            let Ok(key) = RegKey::predef(root).open_subkey(path) else {
                continue;
            };
            for kname in key.enum_keys().filter_map(|k| k.ok()) {
                if strong_match(&kname) {
                    found.push(Leftover {
                        kind: "regkey".into(),
                        path: format!("{}\\{}\\{}", root_name(root), path, kname),
                        checked: mode == ScanMode::Advanced,
                    });
                }
            }
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if !install_location.trim().is_empty() {
        candidates.push(PathBuf::from(install_location.trim()));
    }
    for var in [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "LOCALAPPDATA",
        "APPDATA",
        "ProgramData",
    ] {
        if let Ok(v) = std::env::var(var) {
            candidates.push(PathBuf::from(&v).join(name));
        }
    }
    if mode != ScanMode::Safe {
        if let Ok(v) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(&v).join("Programs").join(name));
        }
        if let Ok(v) = std::env::var("APPDATA") {
            candidates.push(
                PathBuf::from(&v)
                    .join("Microsoft\\Windows\\Start Menu\\Programs")
                    .join(name),
            );
        }
    }
    for c in candidates {
        if c.exists() {
            let kind = if c.is_dir() { "dir" } else { "file" };
            found.push(Leftover {
                kind: kind.into(),
                path: c.to_string_lossy().to_string(),
                checked: true,
            });
        }
    }

    found.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });
    found.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path) && a.kind == b.kind);

    found
}

pub(crate) fn scan_junk() -> Vec<JunkItem> {
    let mut roots: Vec<PathBuf> = vec![];
    if let Ok(t) = std::env::var("TEMP") {
        roots.push(PathBuf::from(t));
    }
    if let Ok(w) = std::env::var("WINDIR") {
        roots.push(PathBuf::from(w).join("Temp"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("Temp"));
    }
    let mut items = vec![];
    for r in roots {
        let Ok(rd) = std::fs::read_dir(&r) else {
            continue;
        };
        for e in rd.flatten().take(500) {
            let p = e.path();
            let meta = e.metadata().ok();
            let size_kb = meta
                .as_ref()
                .map(|m| if m.is_file() { m.len() / 1024 } else { 0 })
                .unwrap_or(0);
            items.push(JunkItem {
                path: p.to_string_lossy().to_string(),
                size_kb,
                checked: true,
            });
        }
    }
    items.sort_by_key(|a| a.path.to_lowercase());
    items.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path));
    items.sort_by_key(|a| std::cmp::Reverse(a.size_kb));

    items
}
