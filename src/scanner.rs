use crate::models::{JunkItem, Leftover, ScanMode};
use crate::registry::root_name;
use std::path::{Component, Path, PathBuf};
use winreg::RegKey;
use winreg::enums::*;

pub(crate) fn scan_leftovers(name: &str, install_location: &str, mode: ScanMode) -> Vec<Leftover> {
    let needle = name.to_lowercase();
    let needle_compact: String = needle.chars().filter(|c| c.is_alphanumeric()).collect();
    let mut found: Vec<Leftover> = Vec::new();

    let strong_match = |cand: &str| {
        let lc = cand.to_lowercase();
        let compact: String = lc.chars().filter(|c| c.is_alphanumeric()).collect();
        if needle.is_empty() || lc.is_empty() {
            return false;
        }
        if lc == needle || (needle_compact.len() >= 4 && compact == needle_compact) {
            return true;
        }
        if needle.len() < 4 || lc.len() < 4 {
            return false;
        }
        if lc.starts_with(&needle) {
            let rest = &lc[needle.len()..];
            return rest.chars().next().is_some_and(|c| !c.is_alphanumeric()) || rest.len() <= 4;
        }
        needle.starts_with(&lc) && needle.len() - lc.len() <= 4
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
        const CONTAINER_KEYS: [&str; 12] = [
            "microsoft",
            "windows",
            "google",
            "mozilla",
            "adobe",
            "apple",
            "intel",
            "nvidia",
            "classes",
            "policies",
            "wow6432node",
            "common files",
        ];
        let software_roots = [
            (HKEY_LOCAL_MACHINE, "Software"),
            (HKEY_CURRENT_USER, "Software"),
        ];
        for (root, path) in software_roots {
            let Ok(key) = RegKey::predef(root).open_subkey(path) else {
                continue;
            };
            for kname in key.enum_keys().filter_map(|k| k.ok()) {
                if CONTAINER_KEYS.iter().any(|k| kname.eq_ignore_ascii_case(k)) {
                    continue;
                }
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
        let loc = PathBuf::from(install_location.trim().trim_matches('"'));
        if is_safe_install_location(&loc) {
            candidates.push(loc);
        }
    }
    let safe_name = name.trim().trim_end_matches(['.', ' ']);
    if !safe_name.is_empty()
        && safe_name != "."
        && safe_name != ".."
        && !safe_name.contains('\\')
        && !safe_name.contains('/')
        && !safe_name.contains(':')
    {
        for var in [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LOCALAPPDATA",
            "APPDATA",
        ] {
            if let Ok(v) = std::env::var(var) {
                let cand = PathBuf::from(&v).join(safe_name);
                if is_safe_install_location(&cand) {
                    candidates.push(cand);
                }
            }
        }
        if mode != ScanMode::Safe {
            if let Ok(v) = std::env::var("LOCALAPPDATA") {
                let cand = PathBuf::from(&v).join("Programs").join(safe_name);
                if is_safe_install_location(&cand) {
                    candidates.push(cand);
                }
            }
            if let Ok(v) = std::env::var("APPDATA") {
                let cand = PathBuf::from(&v)
                    .join("Microsoft\\Windows\\Start Menu\\Programs")
                    .join(safe_name);
                if is_safe_install_location(&cand) {
                    candidates.push(cand);
                }
            }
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

fn norm_path(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn is_safe_install_location(p: &Path) -> bool {
    if !p.is_absolute()
        || p.components().any(|c| matches!(c, Component::ParentDir))
        || p.components()
            .any(|c| matches!(c, Component::Normal(s) if s.to_string_lossy().contains(':')))
    {
        return false;
    }
    let norm = norm_path(p);
    let mut blocked = Vec::new();
    for (var, suffix) in [
        ("LOCALAPPDATA", "Programs"),
        ("LOCALAPPDATA", "Microsoft"),
        ("LOCALAPPDATA", "Temp"),
        ("APPDATA", "Microsoft"),
    ] {
        if let Ok(v) = std::env::var(var) {
            blocked.push(norm_path(&PathBuf::from(v).join(suffix)));
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Ok(root) = std::env::var(var) else {
            continue;
        };
        for suffix in [
            "Common Files",
            "WindowsApps",
            "Windows Defender",
            "Windows NT",
            "Windows Mail",
            "Windows Media Player",
            "Windows Photo Viewer",
            "Windows Portable Devices",
            "Windows Sidebar",
            "WindowsPowerShell",
            "Internet Explorer",
            "dotnet",
            "MSBuild",
            "Reference Assemblies",
        ] {
            blocked.push(norm_path(&PathBuf::from(&root).join(suffix)));
        }
    }
    if blocked.contains(&norm) {
        return false;
    }
    for var in [
        "WINDIR",
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "USERPROFILE",
        "PUBLIC",
        "LOCALAPPDATA",
        "APPDATA",
        "TEMP",
        "TMP",
    ] {
        let Ok(v) = std::env::var(var) else {
            continue;
        };
        let v = norm_path(Path::new(&v));
        if v.is_empty() {
            continue;
        }
        if v == norm || v.starts_with(&format!("{}\\", norm)) {
            return false;
        }
        if matches!(var, "WINDIR" | "SystemRoot" | "ProgramData")
            && norm.starts_with(&format!("{}\\", v))
        {
            return false;
        }
    }
    p.components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count()
        >= 2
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
            if is_sweep_file(&e.file_name().to_string_lossy()) {
                continue;
            }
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

fn is_sweep_file(name: &str) -> bool {
    name.to_lowercase().starts_with("sweep-")
}
