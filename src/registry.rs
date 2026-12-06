use crate::models::{
    AppEntry, BrowserExt, NetEntry, ProcessEntry, ServiceEntry, StartupEntry, UpdateInfo,
};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows_sys::Win32::Graphics::Gdi::{
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, ReleaseDC,
};
use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGetFileInfoW};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use winreg::RegKey;
use winreg::enums::*;

pub(crate) fn root_name(h: winreg::HKEY) -> &'static str {
    if h == HKEY_LOCAL_MACHINE {
        "HKLM"
    } else if h == HKEY_CURRENT_USER {
        "HKCU"
    } else {
        "HK?"
    }
}

fn split_reg_path(full: &str) -> Result<(&str, &str), String> {
    let (root, rest) = full.split_once('\\').ok_or("bad reg path")?;
    if rest.is_empty() || rest.ends_with('\\') {
        return Err("bad reg path".into());
    }
    Ok((root, rest))
}

pub(crate) fn backup_regkey(full: &str) -> Result<String, String> {
    let (root, rest) = split_reg_path(full)?;
    let slug: String = rest
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let slug = slug.trim_end_matches(['.', ' ']);
    let file = std::env::temp_dir().join(format!("sweep-backup-{}.reg", slug));
    let out = Command::new("reg")
        .creation_flags(0x0800_0000)
        .args([
            "export",
            &format!("{}\\{}", root, rest),
            &file.to_string_lossy(),
            "/y",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(file.to_string_lossy().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}

pub(crate) fn delete_regkey(full: &str) -> Result<(), String> {
    let (root, rest) = split_reg_path(full)?;
    let root = match root {
        "HKLM" => HKEY_LOCAL_MACHINE,
        "HKCU" => HKEY_CURRENT_USER,
        _ => return Err("unknown root".into()),
    };
    let (parent, leaf) = rest.rsplit_once('\\').unwrap_or((rest, ""));
    if leaf.is_empty() {
        return Err("refusing to delete root".into());
    }
    let parent_key = RegKey::predef(root)
        .open_subkey_with_flags(parent, KEY_WRITE)
        .map_err(|e| e.to_string())?;
    parent_key
        .delete_subkey_all(leaf)
        .map_err(|e| e.to_string())
}

pub(crate) fn delete_startup_entry(e: &StartupEntry) -> Result<(), String> {
    if e.location.contains("StartupFolder") {
        let p = PathBuf::from(&e.command);
        let r = if p.is_dir() {
            std::fs::remove_dir_all(&p)
        } else {
            std::fs::remove_file(&p)
        };
        return r.map_err(|e| e.to_string());
    }
    let parts: Vec<&str> = e.location.splitn(2, '\\').collect();
    if parts.len() < 2 {
        return Err("bad location".into());
    }
    let root = match parts[0] {
        "HKLM" => HKEY_LOCAL_MACHINE,
        "HKCU" => HKEY_CURRENT_USER,
        _ => return Err("unknown root".into()),
    };
    let key = RegKey::predef(root)
        .open_subkey_with_flags(parts[1], KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    key.delete_value(&e.name).map_err(|e| e.to_string())
}

pub(crate) fn load_apps(show_system_components: bool) -> Vec<AppEntry> {
    let mut out: Vec<AppEntry> = Vec::new();
    let roots = [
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
    for (root, path) in roots {
        let Ok(key) = RegKey::predef(root).open_subkey(path) else {
            continue;
        };
        for name in key.enum_keys().filter_map(|k| k.ok()) {
            let Ok(sub) = key.open_subkey(&name) else {
                continue;
            };
            let Ok(display_name): Result<String, _> = sub.get_value("DisplayName") else {
                continue;
            };
            let display_name = display_name.trim().to_string();
            if display_name.is_empty() {
                continue;
            }
            let version: String = sub.get_value("DisplayVersion").unwrap_or_default();
            let publisher: String = sub.get_value("Publisher").unwrap_or_default();
            let uninstall: String = sub.get_value("UninstallString").unwrap_or_default();
            let quiet: String = sub.get_value("QuietUninstallString").unwrap_or_default();
            let install_location: String = sub.get_value("InstallLocation").unwrap_or_default();
            let install_location = install_location.trim().trim_matches('"').to_string();
            let display_icon: String = sub.get_value("DisplayIcon").unwrap_or_default();
            let size_kb: u64 = sub.get_value::<u32, _>("EstimatedSize").unwrap_or(0) as u64;
            let system_component: u32 = sub.get_value("SystemComponent").unwrap_or(0);
            let parent_key: String = sub.get_value("ParentKeyName").unwrap_or_default();
            if !show_system_components && (system_component == 1 || !parent_key.trim().is_empty()) {
                continue;
            }
            let mut uninstall = if !uninstall.trim().is_empty() {
                uninstall
            } else {
                quiet
            };
            if uninstall.trim().is_empty() && !install_location.trim().is_empty() {
                let dir = PathBuf::from(install_location.trim());
                for name in [
                    "unins000.exe",
                    "unins001.exe",
                    "uninstall.exe",
                    "uninst.exe",
                ] {
                    let cand = dir.join(name);
                    if cand.exists() {
                        uninstall = format!("\"{}\"", cand.display());
                        break;
                    }
                }
            }
            if uninstall.trim().is_empty() && install_location.trim().is_empty() {
                continue;
            }
            let icon_path = {
                let raw = display_icon
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"');
                let from_display = expand_env(raw);
                let display_is_update = PathBuf::from(&from_display)
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().to_lowercase().contains("update"));
                if !from_display.is_empty()
                    && !display_is_update
                    && PathBuf::from(&from_display).exists()
                {
                    from_display
                } else {
                    let from_install_exe = if install_location.trim().is_empty() {
                        String::new()
                    } else {
                        let dir = PathBuf::from(install_location.trim());
                        let mut best: Option<(u64, String)> = None;
                        let mut stack = vec![(dir, 0usize)];
                        while let Some((d, depth)) = stack.pop() {
                            if let Ok(rd) = std::fs::read_dir(&d) {
                                for e in rd.flatten() {
                                    let p = e.path();
                                    if p.is_dir() {
                                        if depth < 3 {
                                            stack.push((p, depth + 1));
                                        }
                                        continue;
                                    }
                                    let name = e.file_name().to_string_lossy().to_lowercase();
                                    if p.extension().is_none_or(|x| !x.eq_ignore_ascii_case("exe"))
                                        || name.contains("uninstall")
                                        || name.contains("uninst")
                                        || name.starts_with("setup")
                                        || name.contains("installer")
                                    {
                                        continue;
                                    }
                                    if let Ok(meta) = e.metadata()
                                        && best.as_ref().is_none_or(|(size, _)| meta.len() > *size)
                                    {
                                        best = Some((meta.len(), p.to_string_lossy().to_string()));
                                    }
                                }
                            }
                        }
                        best.map(|(_, p)| p).unwrap_or_default()
                    };
                    if !from_install_exe.is_empty() {
                        from_install_exe
                    } else {
                        let from_uninstall = split_command(&uninstall).0;
                        if !from_uninstall.trim().is_empty() {
                            expand_env(&from_uninstall)
                        } else if !install_location.trim().is_empty() {
                            let dir = PathBuf::from(install_location.trim());
                            [
                                "unins000.exe",
                                "unins001.exe",
                                "uninstall.exe",
                                "uninst.exe",
                            ]
                            .iter()
                            .find_map(|name| {
                                let cand = dir.join(name);
                                cand.exists().then(|| cand.to_string_lossy().to_string())
                            })
                            .unwrap_or_default()
                        } else {
                            String::new()
                        }
                    }
                }
            };
            out.push(AppEntry {
                name: display_name,
                version,
                publisher,
                uninstall,
                install_location,
                icon_path,
                size_kb,
            });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| {
        a.name.eq_ignore_ascii_case(&b.name) && a.version == b.version && a.publisher == b.publisher
    });
    out
}

fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn split_command(s: &str) -> (String, Vec<String>) {
    let s = s.trim();
    if s.is_empty() {
        return (String::new(), Vec::new());
    }
    let (program, rest) = if let Some(stripped) = s.strip_prefix('"') {
        match stripped.find('"') {
            Some(end) => (stripped[..end].to_string(), &stripped[end + 1..]),
            None => (stripped.to_string(), ""),
        }
    } else if let Some(idx) = s.to_ascii_lowercase().find(".exe") {
        (s[..idx + 4].to_string(), &s[idx + 4..])
    } else if let Some(idx) = {
        let l = s.to_ascii_lowercase();
        [".bat", ".cmd"]
            .iter()
            .filter_map(|e| {
                let end = l.find(e)? + e.len();
                (end == l.len() || l[end..].starts_with(char::is_whitespace)).then_some(end)
            })
            .min()
    } {
        (s[..idx].to_string(), &s[idx..])
    } else {
        match s.find(char::is_whitespace) {
            Some(i) => (s[..i].to_string(), &s[i..]),
            None => (s.to_string(), ""),
        }
    };
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in rest.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has || !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            _ => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has || !cur.is_empty() {
        args.push(cur);
    }
    (program, args)
}

fn fix_msiexec(program: &str, args: &mut [String]) {
    let base = program.rsplit(['\\', '/']).next().unwrap_or(program);
    if base.eq_ignore_ascii_case("msiexec.exe") || base.eq_ignore_ascii_case("msiexec") {
        for a in args.iter_mut() {
            if let Some(rest) = a
                .get(..2)
                .filter(|p| p.eq_ignore_ascii_case("/I"))
                .and_then(|_| a.get(2..))
                .filter(|r| r.starts_with('{'))
            {
                *a = format!("/X{}", rest);
            }
        }
    }
}

pub(crate) fn run_uninstall_command(uninstall: &str) -> Result<std::process::Child, String> {
    let (program, mut args) = split_command(uninstall);
    if program.trim().is_empty() {
        return Err("empty uninstall command".to_string());
    }
    let program = expand_env(&program);
    for a in &mut args {
        *a = expand_env(a);
    }
    fix_msiexec(&program, &mut args);
    let lower = program.to_lowercase();
    if lower.ends_with(".bat") || lower.ends_with(".cmd") {
        Command::new("cmd")
            .creation_flags(0x0800_0000)
            .arg("/C")
            .arg(&program)
            .args(&args)
            .spawn()
            .map_err(|e| e.to_string())
    } else {
        Command::new(&program)
            .creation_flags(0x0800_0000)
            .args(&args)
            .spawn()
            .map_err(|e| e.to_string())
    }
}

pub(crate) fn load_windows_apps() -> Vec<AppEntry> {
    let out = Command::new("powershell").creation_flags(0x0800_0000).args(["-NoProfile","-Command",
        "Get-AppxPackage | Where-Object { $_.NonRemovable -eq $false -and $_.IsFramework -eq $false -and $_.Name -notlike 'Microsoft.Windows*' -and $_.Name -notlike 'Microsoft.UI*' -and $_.Name -notlike 'Microsoft.VCLibs*' -and $_.Name -notlike 'Microsoft.NET*' -and $_.Publisher -notlike 'CN=Microsoft Windows*' } | Select-Object Name,Version,Publisher,PackageFullName | ForEach-Object { $_.Name + '|' + $_.Version + '|' + $_.Publisher + '|' + $_.PackageFullName }"
    ]).output();
    let mut res = Vec::new();
    let Ok(out) = out else {
        return res;
    };
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        if parts.len() < 4 {
            continue;
        }
        res.push(AppEntry {
            name: parts[0].trim().into(),
            version: parts[1].trim().into(),
            publisher: parts[2].trim().into(),
            uninstall: String::new(),
            install_location: parts[3].trim().into(),
            icon_path: String::new(),
            size_kb: 0,
        });
    }
    res.sort_by_key(|a| a.name.to_lowercase());
    res
}

pub(crate) fn load_startups() -> Vec<StartupEntry> {
    let mut out = Vec::new();
    let regs = [
        (
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "HKCU",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "HKLM",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run",
            "HKLM",
        ),
        (
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            "HKCU",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            "HKLM",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            "HKLM",
        ),
    ];
    for (root, path, root_s) in regs {
        let Ok(key) = RegKey::predef(root).open_subkey(path) else {
            continue;
        };
        for (name, _val) in key.enum_values().filter_map(|v| v.ok()) {
            let cmd = key
                .get_value::<String, _>(&name)
                .unwrap_or_else(|_| "<binary>".into());
            out.push(StartupEntry {
                name,
                command: cmd,
                location: format!("{}\\{}", root_s, path),
            });
        }
    }
    for (var, location) in [
        ("APPDATA", "StartupFolder(CurrentUser)"),
        ("ProgramData", "StartupFolder(Common)"),
    ] {
        let Ok(base) = std::env::var(var) else {
            continue;
        };
        let p = PathBuf::from(base).join("Microsoft\\Windows\\Start Menu\\Programs\\Startup");
        let Ok(rd) = std::fs::read_dir(&p) else {
            continue;
        };
        for e in rd.flatten() {
            if e.file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("desktop.ini")
            {
                continue;
            }
            out.push(StartupEntry {
                name: e.file_name().to_string_lossy().to_string(),
                command: e.path().to_string_lossy().to_string(),
                location: location.into(),
            });
        }
    }

    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

pub(crate) fn load_browser_exts() -> Vec<BrowserExt> {
    let mut out = vec![];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let roots = [
            (
                "Edge",
                PathBuf::from(&local).join("Microsoft\\Edge\\User Data"),
            ),
            (
                "Chrome",
                PathBuf::from(&local).join("Google\\Chrome\\User Data"),
            ),
            (
                "Brave",
                PathBuf::from(&local).join("BraveSoftware\\Brave-Browser\\User Data"),
            ),
        ];
        for (browser, root) in roots {
            let Ok(rd) = std::fs::read_dir(&root) else {
                continue;
            };
            for profile in rd.flatten() {
                let ext_dir = profile.path().join("Extensions");
                let Ok(erd) = std::fs::read_dir(&ext_dir) else {
                    continue;
                };
                for e in erd.flatten() {
                    out.push(BrowserExt {
                        browser: browser.into(),
                        id: e.file_name().to_string_lossy().to_string(),
                        path: e.path().to_string_lossy().to_string(),
                    });
                }
            }
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let root = PathBuf::from(&appdata).join("Mozilla\\Firefox\\Profiles");
        if let Ok(rd) = std::fs::read_dir(&root) {
            for profile in rd.flatten() {
                let ext_dir = profile.path().join("extensions");
                if let Ok(erd) = std::fs::read_dir(&ext_dir) {
                    for e in erd.flatten() {
                        out.push(BrowserExt {
                            browser: "Firefox".into(),
                            id: e.file_name().to_string_lossy().to_string(),
                            path: e.path().to_string_lossy().to_string(),
                        });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| {
        a.browser
            .to_lowercase()
            .cmp(&b.browser.to_lowercase())
            .then_with(|| a.id.to_lowercase().cmp(&b.id.to_lowercase()))
    });
    out
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push(chars.next().unwrap());
            }
            '"' => quoted = !quoted,
            ',' if !quoted => {
                out.push(cur);
                cur = String::new();
            }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

pub(crate) fn load_processes() -> Vec<ProcessEntry> {
    let mut out = Vec::new();
    let Ok(res) = Command::new("tasklist")
        .creation_flags(0x0800_0000)
        .args(["/FO", "CSV", "/NH"])
        .output()
    else {
        return out;
    };
    for line in String::from_utf8_lossy(&res.stdout).lines() {
        let f = parse_csv_line(line);
        if f.len() < 5 {
            continue;
        }
        let Ok(pid) = f[1].parse::<u32>() else {
            continue;
        };
        let memory_kb: u64 = f[4]
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap_or(0);
        out.push(ProcessEntry {
            name: f[0].clone(),
            pid,
            session: f[2].clone(),
            memory_kb,
        });
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.memory_kb));
    out
}

pub(crate) fn load_services() -> Vec<ServiceEntry> {
    let mut out = Vec::new();
    let mut cur: Option<ServiceEntry> = None;
    let Ok(res) = Command::new("sc")
        .creation_flags(0x0800_0000)
        .args(["query", "type=", "service", "state=", "all"])
        .output()
    else {
        return out;
    };
    for line in String::from_utf8_lossy(&res.stdout).lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix("SERVICE_NAME:") {
            if let Some(s) = cur.take() {
                out.push(s);
            }
            cur = Some(ServiceEntry {
                name: name.trim().to_string(),
                display_name: String::new(),
                state: String::new(),
            });
        } else if let Some(s) = cur.as_mut() {
            let Some((key, value)) = t.split_once(':') else {
                continue;
            };
            match key.trim() {
                "DISPLAY_NAME" => s.display_name = value.trim().to_string(),
                "STATE" => {
                    s.state = value.split_whitespace().last().unwrap_or("").to_string();
                }
                _ => {}
            }
        }
    }
    if let Some(s) = cur {
        out.push(s);
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

pub(crate) fn load_net_connections() -> Vec<NetEntry> {
    let processes: HashMap<u32, String> = load_processes()
        .into_iter()
        .map(|p| (p.pid, p.name))
        .collect();
    let mut out = Vec::new();
    let Ok(res) = Command::new("netstat")
        .creation_flags(0x0800_0000)
        .args(["-ano"])
        .output()
    else {
        return out;
    };
    for line in String::from_utf8_lossy(&res.stdout).lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        let (proto, local, remote, state, pid_s) = match cols.len() {
            5 => (cols[0], cols[1], cols[2], cols[3], cols[4]),
            4 => (cols[0], cols[1], cols[2], "", cols[3]),
            _ => continue,
        };
        if proto != "TCP" && proto != "UDP" {
            continue;
        }
        let Ok(pid) = pid_s.parse::<u32>() else {
            continue;
        };
        let process = processes
            .get(&pid)
            .cloned()
            .unwrap_or_else(|| "-".to_string());
        out.push(NetEntry {
            proto: proto.to_string(),
            local: local.to_string(),
            remote: remote.to_string(),
            state: state.to_string(),
            pid,
            process,
        });
    }
    out.sort_by(|a, b| a.proto.cmp(&b.proto).then(a.local.cmp(&b.local)));
    out
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| {
        s.split('.')
            .map(|p| p.trim().parse::<u32>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let a = parse(latest);
    let b = parse(current);
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

pub(crate) fn fetch_latest_update() -> Result<Option<UpdateInfo>, String> {
    let out = Command::new("powershell")
        .creation_flags(0x0800_0000)
        .args(["-NoProfile", "-Command", "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; try { $r = Invoke-RestMethod 'https://api.github.com/repos/DevX32/Sweep/releases/latest' -Headers @{ 'User-Agent' = 'Sweep' }; $a = $r.assets | Where-Object { $_.name -eq 'Sweep-Setup.exe' } | Select-Object -First 1; Write-Output ($r.tag_name + '|' + $a.browser_download_url + '|' + $r.html_url) } catch { Write-Output '' }"])
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next().unwrap_or("").trim();
    let parts: Vec<&str> = line.splitn(3, '|').collect();
    if parts.len() < 3 || parts[0].is_empty() || parts[1].is_empty() {
        return Err("request failed (offline?)".to_string());
    }
    let latest = parts[0].trim().trim_start_matches('v');
    if !is_newer_version(latest, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    Ok(Some(UpdateInfo {
        version: parts[0].trim().to_string(),
        download_url: parts[1].trim().to_string(),
    }))
}

pub(crate) fn load_icon_bitmap(path: &str) -> Option<cpui::Bitmap> {
    if path.is_empty() {
        return None;
    }
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        )
    };
    if ok == 0 || info.hIcon.is_null() {
        return None;
    }
    let hicon = info.hIcon;
    let result = unsafe { icon_to_bitmap(hicon) };
    unsafe {
        DestroyIcon(hicon);
    }
    result
}

unsafe fn icon_to_bitmap(hicon: HICON) -> Option<cpui::Bitmap> {
    unsafe {
        let mut iconinfo: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut iconinfo) == 0 {
            return None;
        }
        let use_color = !iconinfo.hbmColor.is_null();
        let hbm = if use_color {
            iconinfo.hbmColor
        } else {
            iconinfo.hbmMask
        };
        let mut result = None;
        let mut bm: BITMAP = std::mem::zeroed();
        let gotten = GetObjectW(
            hbm,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bm as *mut BITMAP as *mut std::ffi::c_void,
        );
        if gotten != 0 && bm.bmWidth > 0 && bm.bmHeight > 0 {
            let w = bm.bmWidth as usize;
            let h = if use_color {
                bm.bmHeight as usize
            } else {
                (bm.bmHeight as usize) / 2
            };
            if h > 0 && h <= 256 {
                let mut bmi: BITMAPINFO = std::mem::zeroed();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = w as i32;
                bmi.bmiHeader.biHeight = -(h as i32);
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                let mut rgba = vec![0u8; w * h * 4];
                let dc = GetDC(std::ptr::null_mut());
                let lines = GetDIBits(
                    dc,
                    hbm,
                    0,
                    h as u32,
                    rgba.as_mut_ptr() as *mut std::ffi::c_void,
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                ReleaseDC(std::ptr::null_mut(), dc);
                if lines == h as i32 {
                    let mut any_alpha = false;
                    for px in rgba.as_chunks_mut::<4>().0 {
                        if px[3] != 0 {
                            any_alpha = true;
                        }
                        px.swap(0, 2);
                    }
                    if !any_alpha {
                        for px in rgba.as_chunks_mut::<4>().0 {
                            px[3] = 255;
                        }
                    }
                    result = cpui::Bitmap::from_rgba(w as u32, h as u32, rgba);
                }
            }
        }
        if use_color {
            DeleteObject(iconinfo.hbmColor);
            DeleteObject(iconinfo.hbmMask);
        } else {
            DeleteObject(iconinfo.hbmMask);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::split_command;

    #[test]
    fn split_uninstall_commands() {
        let s = |x: &str| split_command(x);
        assert_eq!(
            s(r#"C:\App\uninstall.exe /S"#),
            (r"C:\App\uninstall.exe".into(), vec!["/S".into()])
        );
        assert_eq!(
            s(r#""C:\Program Files\App\uninstall.exe" /S"#),
            (
                r"C:\Program Files\App\uninstall.exe".into(),
                vec!["/S".into()]
            )
        );
        assert_eq!(
            s(r"C:\Program Files\App\uninstall.exe /S"),
            (
                r"C:\Program Files\App\uninstall.exe".into(),
                vec!["/S".into()]
            )
        );
        assert_eq!(
            s(r"C:\Program Files\App\uninstall.cmd /S"),
            (
                r"C:\Program Files\App\uninstall.cmd".into(),
                vec!["/S".into()]
            )
        );
        assert_eq!(
            s(r"C:\Program Files\App\uninstall.bat"),
            (r"C:\Program Files\App\uninstall.bat".into(), vec![])
        );
        assert_eq!(
            s(r#""C:\Program Files\App\uninstall.cmd" /S"#),
            (
                r"C:\Program Files\App\uninstall.cmd".into(),
                vec!["/S".into()]
            )
        );
        assert_eq!(
            s(r"MsiExec.exe /X{GUID}"),
            ("MsiExec.exe".into(), vec!["/X{GUID}".into()])
        );
    }
}
