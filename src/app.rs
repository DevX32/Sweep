use crate::log::{append_log, load_backups, load_logs};
use crate::models::{
    AppEntry, BrowserExt, Job, JobKind, Leftover, LiveUpdate, NetEntry, ProcessEntry, ScanMode,
    ServiceEntry, StartupEntry, SweepApp, Tab,
};
use crate::registry::{
    backup_regkey, delete_regkey, delete_startup_entry, load_apps, load_browser_exts,
    load_net_connections, load_processes, load_services, load_startups, load_windows_apps,
};
use std::collections::VecDeque;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

impl Default for SweepApp {
    fn default() -> Self {
        let mut s = Self {
            tab: 0,
            scan_mode: 1,
            apps: vec![],
            win_apps: vec![],
            startups: vec![],
            browser_exts: vec![],
            junk: vec![],
            filter: String::new(),
            selected: None,
            status: "Ready".into(),
            leftovers: vec![],
            logs: load_logs(),
            backups: load_backups(),
            show_system_components: false,
            job: None,
            pending_leftovers: VecDeque::new(),
            pending_junk: VecDeque::new(),
            native_hwnd: None,
            border_color: 0,
            corners_round: false,
            net_entries: vec![],
            show_listening_only: false,
            services: vec![],
            processes: vec![],
            icons: std::collections::HashMap::new(),
            update_available: None,
            update_checking: false,
            update_manual_check: false,
            update_rx: None,
            live_tab: Arc::new(AtomicUsize::new(0)),
            live_rx: None,
            apps_rx: None,
            service_rx: None,
            waker: None,
            last_live_refresh: Instant::now(),
            uninstall_child: None,
            uninstall_scan: None,
            uninstall_finished_pending: false,
            pending_uninstall: None,
            confirm_opened_at: None,
        };
        s.refresh();
        s.check_updates_async(false);
        s
    }
}

impl SweepApp {
    pub(crate) fn ensure_borderless(&mut self, border_colorref: u32) {
        if self.native_hwnd.is_none() {
            self.native_hwnd = crate::native::find_sweep_window();
        }
        if let Some(h) = self.native_hwnd {
            if !self.corners_round {
                crate::native::set_corner_round(h);
                self.corners_round = true;
            }
            if border_colorref != 0 && border_colorref != self.border_color {
                crate::native::set_border_color(h, border_colorref);
                self.border_color = border_colorref;
            }
            crate::native::strip_caption(h);
        }
    }

    pub(crate) fn start_live_ticker(&mut self, waker: cpui::Waker) {
        if self.waker.is_some() {
            return;
        }
        self.waker = Some(waker.clone());
        let live_tab = self.live_tab.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                if matches!(live_tab.load(Ordering::Relaxed), 4 | 11 | 12) {
                    waker.wake();
                }
            }
        });
    }

    fn live_interval(tab: Tab) -> Option<Duration> {
        match tab {
            Tab::Network | Tab::Processes => Some(Duration::from_secs(2)),
            Tab::Services => Some(Duration::from_secs(5)),
            _ => None,
        }
    }

    pub(crate) fn maybe_live_refresh(&mut self) {
        if self.live_rx.is_some() {
            return;
        }
        let Some(interval) = Self::live_interval(self.current_tab()) else {
            return;
        };
        if self.last_live_refresh.elapsed() < interval {
            return;
        }
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let tab = self.tab;
        let (tx, rx) = std::sync::mpsc::channel();
        self.live_rx = Some(rx);
        self.last_live_refresh = Instant::now();
        std::thread::spawn(move || {
            let update = match tab {
                4 => LiveUpdate::Network(load_net_connections()),
                11 => LiveUpdate::Services(load_services()),
                12 => LiveUpdate::Processes(load_processes()),
                _ => return,
            };
            if tx.send(update).is_ok() {
                waker.wake();
            }
        });
    }

    fn poll_live(&mut self) {
        let Some(rx) = &self.live_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(update) => {
                self.live_rx = None;
                match update {
                    LiveUpdate::Network(rows) if self.tab == 4 => self.apply_network(rows, false),
                    LiveUpdate::Services(rows) if self.tab == 11 => {
                        self.apply_services(rows, false);
                    }
                    LiveUpdate::Processes(rows) if self.tab == 12 => {
                        self.apply_processes(rows, false);
                    }
                    _ => {}
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.live_rx = None,
        }
    }

    fn poll_apps(&mut self) {
        let Some(rx) = &self.apps_rx else {
            return;
        };
        match rx.try_recv() {
            Ok((name, ok, apps)) => {
                self.apps_rx = None;
                let still = apps.iter().any(|a| a.name == name);
                self.win_apps = apps;
                self.selected = None;
                self.status = if !ok {
                    format!("Failed to remove {}.", name)
                } else if still {
                    format!("{} is still installed.", name)
                } else {
                    format!("Removed Windows app {}.", name)
                };
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.apps_rx = None,
        }
    }

    fn poll_service_action(&mut self) {
        let Some(rx) = &self.service_rx else {
            return;
        };
        match rx.try_recv() {
            Ok((name, msg, rows)) => {
                self.service_rx = None;
                let old = Some(name);
                self.services = rows;
                self.selected = reselect(&self.filtered_services(), old, |s| s.name.clone());
                self.last_live_refresh = Instant::now();
                self.status = msg;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.service_rx = None,
        }
    }

    pub(crate) fn minimize_window(&mut self) {
        self.ensure_borderless(self.border_color);
        if let Some(h) = self.native_hwnd {
            crate::native::minimize(h);
        }
    }

    pub(crate) fn is_maximized(&self) -> bool {
        self.native_hwnd
            .map(crate::native::is_zoomed)
            .unwrap_or(false)
    }

    pub(crate) fn toggle_maximize(&mut self) {
        self.ensure_borderless(self.border_color);
        if let Some(h) = self.native_hwnd {
            crate::native::toggle_zoom(h);
        }
    }

    pub(crate) fn current_tab(&self) -> Tab {
        match self.tab {
            1 => Tab::WindowsApps,
            2 => Tab::Startup,
            3 => Tab::Browsers,
            4 => Tab::Network,
            5 => Tab::Junk,
            6 => Tab::Evidence,
            7 => Tab::History,
            8 => Tab::Tools,
            11 => Tab::Services,
            12 => Tab::Processes,
            _ => Tab::Programs,
        }
    }
    pub(crate) fn mode(&self) -> ScanMode {
        match self.scan_mode {
            0 => ScanMode::Safe,
            2 => ScanMode::Advanced,
            _ => ScanMode::Moderate,
        }
    }

    pub(crate) fn refresh(&mut self) {
        self.apps = load_apps(self.show_system_components);
        self.win_apps = load_windows_apps();
        self.startups = load_startups();
        self.browser_exts = load_browser_exts();
        self.net_entries = load_net_connections();
        self.services = load_services();
        self.processes = load_processes();
        self.ensure_icons();
        self.selected = None;
        self.leftovers.clear();
        self.logs = load_logs();
        self.backups = load_backups();
        self.last_live_refresh = Instant::now();
        self.status = format!(
            "{} programs, {} windows apps, {} startup, {} browser extensions, {} network connections, {} services, {} processes",
            self.apps.len(),
            self.win_apps.len(),
            self.startups.len(),
            self.browser_exts.len(),
            self.net_entries.len(),
            self.services.len(),
            self.processes.len()
        );
    }

    fn ensure_icons(&mut self) {
        let paths: Vec<String> = self
            .apps
            .iter()
            .map(|a| a.icon_path.clone())
            .filter(|p| !p.is_empty())
            .collect();
        for path in paths {
            if let std::collections::hash_map::Entry::Vacant(e) = self.icons.entry(path) {
                let bmp = crate::registry::load_icon_bitmap(e.key());
                e.insert(bmp);
            }
        }
    }

    pub(crate) fn filtered_apps(&self) -> Vec<&AppEntry> {
        let f = self.filter.to_lowercase();
        self.apps
            .iter()
            .filter(|a| {
                f.is_empty()
                    || a.name.to_lowercase().contains(&f)
                    || a.publisher.to_lowercase().contains(&f)
            })
            .collect()
    }
    pub(crate) fn filtered_win_apps(&self) -> Vec<&AppEntry> {
        let f = self.filter.to_lowercase();
        self.win_apps
            .iter()
            .filter(|a| f.is_empty() || a.name.to_lowercase().contains(&f))
            .collect()
    }
    pub(crate) fn filtered_startups(&self) -> Vec<&StartupEntry> {
        let f = self.filter.to_lowercase();
        self.startups
            .iter()
            .filter(|a| {
                f.is_empty()
                    || a.name.to_lowercase().contains(&f)
                    || a.command.to_lowercase().contains(&f)
            })
            .collect()
    }
    pub(crate) fn filtered_exts(&self) -> Vec<&BrowserExt> {
        let f = self.filter.to_lowercase();
        self.browser_exts
            .iter()
            .filter(|a| {
                f.is_empty()
                    || a.browser.to_lowercase().contains(&f)
                    || a.id.to_lowercase().contains(&f)
            })
            .collect()
    }

    pub(crate) fn filtered_net(&self) -> Vec<&NetEntry> {
        let f = self.filter.to_lowercase();
        self.net_entries
            .iter()
            .filter(|a| {
                if self.show_listening_only
                    && !(a.state.eq_ignore_ascii_case("LISTENING") || a.proto == "UDP")
                {
                    return false;
                }
                f.is_empty()
                    || a.proto.to_lowercase().contains(&f)
                    || a.local.to_lowercase().contains(&f)
                    || a.remote.to_lowercase().contains(&f)
                    || a.state.to_lowercase().contains(&f)
                    || a.process.to_lowercase().contains(&f)
                    || a.pid.to_string() == f
            })
            .collect()
    }

    pub(crate) fn refresh_network(&mut self) {
        let rows = load_net_connections();
        self.apply_network(rows, true);
    }

    fn apply_network(&mut self, rows: Vec<NetEntry>, manual: bool) {
        let old = self
            .selected
            .and_then(|i| self.filtered_net().get(i).map(|e| net_key(e)));
        self.net_entries = rows;
        self.selected = reselect(&self.filtered_net(), old, |e| net_key(e));
        self.last_live_refresh = Instant::now();
        if manual {
            self.status = format!("{} network connections.", self.net_entries.len());
        }
    }

    pub(crate) fn filtered_services(&self) -> Vec<&ServiceEntry> {
        let f = self.filter.to_lowercase();
        self.services
            .iter()
            .filter(|a| {
                f.is_empty()
                    || a.name.to_lowercase().contains(&f)
                    || a.display_name.to_lowercase().contains(&f)
                    || a.state.to_lowercase().contains(&f)
            })
            .collect()
    }

    pub(crate) fn filtered_processes(&self) -> Vec<&ProcessEntry> {
        let f = self.filter.to_lowercase();
        self.processes
            .iter()
            .filter(|a| {
                f.is_empty()
                    || a.name.to_lowercase().contains(&f)
                    || a.session.to_lowercase().contains(&f)
                    || a.pid.to_string() == f
            })
            .collect()
    }

    pub(crate) fn refresh_services(&mut self) {
        let rows = load_services();
        self.apply_services(rows, true);
    }

    fn apply_services(&mut self, rows: Vec<ServiceEntry>, manual: bool) {
        let old = self
            .selected
            .and_then(|i| self.filtered_services().get(i).map(|s| s.name.clone()));
        self.services = rows;
        self.selected = reselect(&self.filtered_services(), old, |s| s.name.clone());
        self.last_live_refresh = Instant::now();
        if manual {
            self.status = format!("{} services.", self.services.len());
        }
    }

    pub(crate) fn refresh_processes(&mut self) {
        let rows = load_processes();
        self.apply_processes(rows, true);
    }

    fn apply_processes(&mut self, rows: Vec<ProcessEntry>, manual: bool) {
        let old = self
            .selected
            .and_then(|i| self.filtered_processes().get(i).map(|p| process_key(p)));
        self.processes = rows;
        self.selected = reselect(&self.filtered_processes(), old, |p| process_key(p));
        self.last_live_refresh = Instant::now();
        if manual {
            self.status = format!("{} processes.", self.processes.len());
        }
    }

    pub(crate) fn check_updates_async(&mut self, manual: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        self.update_manual_check = manual;
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::registry::fetch_latest_update());
        });
        if manual {
            self.status = "Checking for updates...".into();
        }
    }

    fn poll_update(&mut self) {
        let Some(rx) = &self.update_rx else { return };
        match rx.try_recv() {
            Ok(Ok(Some(info))) => {
                self.update_rx = None;
                self.update_checking = false;
                self.update_manual_check = false;
                self.status = format!(
                    "Update {} available — use Download update in the sidebar.",
                    info.version
                );
                self.update_available = Some(info);
            }
            Ok(Ok(None)) => {
                self.update_rx = None;
                self.update_checking = false;
                if self.update_manual_check {
                    self.status = "You are up to date.".into();
                }
                self.update_manual_check = false;
            }
            Ok(Err(e)) => {
                self.update_rx = None;
                self.update_checking = false;
                if self.update_manual_check {
                    self.status = format!("Update check failed: {}", e);
                }
                self.update_manual_check = false;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
                self.update_checking = false;
                self.update_manual_check = false;
            }
        }
    }

    pub(crate) fn download_update(&mut self) {
        let Some(u) = self.update_available.clone() else {
            self.status = "No update available. Check for updates first.".into();
            return;
        };
        let file = format!("Sweep-Setup-{}.exe", u.version.trim_start_matches('v'));
        let script = format!(
            "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; Invoke-WebRequest '{}' -UseBasicParsing -OutFile \"$env:TEMP\\{}\" ; Start-Process \"$env:TEMP\\{}\"",
            u.download_url, file, file
        );
        match Command::new("powershell")
            .creation_flags(0x0800_0000)
            .args(["-NoProfile", "-Command", &script])
            .spawn()
        {
            Ok(_) => self.status = format!("Downloading Sweep {} installer...", u.version),
            Err(e) => self.status = format!("Failed to start update download: {}", e),
        }
    }

    pub(crate) fn end_process_by_pid(&mut self, pid: u32, process: &str) -> bool {
        const PROTECTED: [&str; 8] = [
            "csrss.exe",
            "wininit.exe",
            "winlogon.exe",
            "services.exe",
            "lsass.exe",
            "smss.exe",
            "system",
            "memory compression",
        ];
        if pid == 0 || pid == 4 || PROTECTED.iter().any(|p| process.eq_ignore_ascii_case(p)) {
            self.status = "Refusing to end a protected system process.".into();
            return false;
        }
        match Command::new("taskkill")
            .creation_flags(0x0800_0000)
            .args(["/PID", &pid.to_string()])
            .status()
        {
            Ok(s) if s.success() => {
                self.status = format!("Ended {} (PID {}).", process, pid);
                true
            }
            Ok(_) => {
                self.status = format!("Failed to end PID {} (maybe access denied).", pid);
                false
            }
            Err(err) => {
                self.status = format!("Failed to end PID {}: {}", pid, err);
                false
            }
        }
    }

    pub(crate) fn end_selected_process(&mut self) {
        let Some(i) = self.selected else {
            self.status = "Select a connection first".into();
            return;
        };
        let rows = self.filtered_net();
        let Some(e) = rows.get(i) else { return };
        let (pid, process) = (e.pid, e.process.clone());
        if self.end_process_by_pid(pid, &process) {
            self.refresh_network();
            self.status = format!("Ended {} (PID {}).", process, pid);
        }
    }

    pub(crate) fn end_selected_task(&mut self) {
        let Some(i) = self.selected else {
            self.status = "Select a process first".into();
            return;
        };
        let rows = self.filtered_processes();
        let Some(e) = rows.get(i) else { return };
        let (pid, process) = (e.pid, e.name.clone());
        if self.end_process_by_pid(pid, &process) {
            self.processes = load_processes();
            self.selected = None;
            self.status = format!("Ended {} (PID {}).", process, pid);
        }
    }

    pub(crate) fn start_selected_service(&mut self) {
        self.service_action(true);
    }

    pub(crate) fn stop_selected_service(&mut self) {
        self.service_action(false);
    }

    fn service_action(&mut self, start: bool) {
        if self.service_rx.is_some() {
            self.status = "Please wait for the current service action to finish.".into();
            return;
        }
        let Some(i) = self.selected else {
            self.status = "Select a service first".into();
            return;
        };
        let rows = self.filtered_services();
        let Some(e) = rows.get(i) else { return };
        let name = e.name.clone();
        let cmd = if start { "start" } else { "stop" };
        let waker = self.waker.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.service_rx = Some(rx);
        self.status = format!(
            "{} service '{}'...",
            if start { "Starting" } else { "Stopping" },
            name
        );
        std::thread::spawn(move || {
            let msg = match Command::new("sc")
                .creation_flags(0x0800_0000)
                .args([cmd, &name])
                .status()
            {
                Ok(s) if s.success() => format!(
                    "{} service '{}'.",
                    if start { "Started" } else { "Stopped" },
                    name
                ),
                Ok(_) => format!(
                    "Failed to {} service '{}' (maybe access denied).",
                    cmd, name
                ),
                Err(err) => format!("Failed to {} service '{}': {}", cmd, name, err),
            };
            let rows = load_services();
            if tx.send((name, msg, rows)).is_ok()
                && let Some(waker) = waker
            {
                waker.wake();
            }
        });
    }

    pub(crate) fn selected_app(&self) -> Option<AppEntry> {
        match self.current_tab() {
            Tab::Programs => self
                .filtered_apps()
                .get(self.selected?)
                .map(|a| (*a).clone()),
            Tab::WindowsApps => self
                .filtered_win_apps()
                .get(self.selected?)
                .map(|a| (*a).clone()),
            _ => None,
        }
    }

    pub(crate) fn scan_selected_leftovers(&mut self) -> bool {
        let Some(app) = self.selected_app() else {
            self.status = "Select an app first".into();
            return false;
        };
        self.uninstall_scan = Some((app.name.clone(), app.install_location.clone()));
        self.scan_leftovers_for(&app.name, &app.install_location);
        true
    }

    pub(crate) fn request_uninstall(&mut self) -> bool {
        let Some(app) = self.selected_app() else {
            self.status = "Select an app first".into();
            return false;
        };
        if app.uninstall.trim().is_empty() {
            self.status = format!("No uninstall command for {}", app.name);
            return false;
        }
        self.pending_uninstall = Some(app);
        self.confirm_opened_at = Some(std::time::Instant::now());
        true
    }

    fn create_restore_point(&self, app_name: &str) -> Result<(), String> {
        let desc = format!("Sweep before uninstalling {}", app_name);
        let script = format!(
            "try {{ Checkpoint-Computer -Description '{}' -RestorePointType MODIFY_SETTINGS -ErrorAction Stop; Write-Output 'OK' }} catch {{ Write-Output ('ERR ' + $_.Exception.Message) }}",
            desc.replace('\'', "''")
        );
        let out = Command::new("powershell")
            .creation_flags(0x0800_0000)
            .args(["-NoProfile", "-Command", &script])
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.contains("OK") {
            Ok(())
        } else {
            Err(text)
        }
    }

    pub(crate) fn confirm_uninstall(&mut self, create_restore: bool) {
        let Some(app) = self.pending_uninstall.take() else {
            return;
        };
        self.confirm_opened_at = None;
        if create_restore && let Err(e) = self.create_restore_point(&app.name) {
            append_log(&format!("Restore point failed for {}: {}", app.name, e));
        }
        match crate::registry::run_uninstall_command(&app.uninstall) {
            Ok(child) => {
                append_log(&format!("Uninstall launched: {}", app.name));
                self.logs = load_logs();
                self.uninstall_child = Some(child);
                self.uninstall_scan = Some((app.name.clone(), app.install_location.clone()));
                self.status = format!(
                    "Uninstaller launched for {}. Leftovers will be scanned when it closes.",
                    app.name
                );
            }
            Err(e) => self.status = format!("Failed to start uninstall for {}: {}", app.name, e),
        }
    }

    fn poll_uninstall(&mut self) {
        let Some(mut child) = self.uninstall_child.take() else {
            return;
        };
        match child.try_wait() {
            Ok(Some(_)) => {
                self.apps = load_apps(self.show_system_components);
                if let Some((name, loc)) = self.uninstall_scan.clone() {
                    self.scan_leftovers_for(&name, &loc);
                    self.uninstall_finished_pending = true;
                }
            }
            Ok(None) => {
                self.uninstall_child = Some(child);
            }
            Err(_) => {}
        }
    }

    pub(crate) fn rescan_uninstall_leftovers(&mut self) {
        if let Some((name, loc)) = self.uninstall_scan.clone() {
            self.scan_leftovers_for(&name, &loc);
        }
    }

    pub(crate) fn scan_leftovers_for(&mut self, name: &str, install_location: &str) {
        self.leftovers = crate::scanner::scan_leftovers(name, install_location, self.mode());
        let still_installed = self.apps.iter().any(|a| a.name == name);
        if still_installed {
            for l in &mut self.leftovers {
                l.checked = false;
            }
        }
        self.status = format!(
            "Found {} leftover items for '{}' ({:?}). {}",
            self.leftovers.len(),
            name,
            self.mode(),
            if still_installed {
                "App still installed — nothing preselected."
            } else if self.mode() == ScanMode::Advanced {
                "Everything preselected — review carefully."
            } else {
                "Files/folders preselected; registry unchecked."
            }
        );
    }
    pub(crate) fn delete_leftovers(&mut self) {
        if self.job.is_some() {
            self.status = "Please wait for the current operation to finish.".into();
            return;
        }
        let mut keep = Vec::new();
        let mut queue = VecDeque::new();
        for item in self.leftovers.drain(..) {
            if item.checked {
                queue.push_back(item);
            } else {
                keep.push(item);
            }
        }
        self.leftovers = keep;
        if queue.is_empty() {
            self.status = "No leftovers selected.".into();
            return;
        }
        let mut checked: Vec<Leftover> = queue.into_iter().collect();
        checked.sort_by_key(|l| l.kind == "regkey");
        let queue: VecDeque<Leftover> = checked.into();
        let total = queue.len();
        self.pending_leftovers = queue;
        self.job = Some(Job {
            kind: JobKind::LeftoverDelete,
            total,
            done: 0,
            errors: vec![],
            skipped: 0,
        });
        self.status = format!("Deleting {} leftovers...", total);
    }

    pub(crate) fn progress(&self) -> Option<(String, f64)> {
        let job = self.job.as_ref()?;
        let frac = if job.total == 0 {
            1.0
        } else {
            job.done as f64 / job.total as f64
        };
        let label = match job.kind {
            JobKind::LeftoverDelete => {
                format!("Deleting leftovers {} / {}", job.done, job.total)
            }
            JobKind::JunkDelete => format!("Deleting junk {} / {}", job.done, job.total),
        };
        Some((label, frac))
    }

    pub(crate) fn step_work(&mut self) {
        self.poll_update();
        self.poll_uninstall();
        self.poll_live();
        self.poll_apps();
        self.poll_service_action();
        let Some(kind) = self.job.as_ref().map(|j| j.kind) else {
            return;
        };
        match kind {
            JobKind::LeftoverDelete => {
                let mut failed = Vec::new();
                for _ in 0..25 {
                    let Some(item) = self.pending_leftovers.pop_front() else {
                        break;
                    };
                    if matches!(item.kind.as_str(), "file" | "dir")
                        && !PathBuf::from(&item.path).exists()
                    {
                        let job = self.job.as_mut().unwrap();
                        job.done += 1;
                        job.skipped += 1;
                        continue;
                    }
                    let ok = match item.kind.as_str() {
                        "file" => std::fs::remove_file(&item.path).map_err(|e| e.to_string()),
                        "dir" => std::fs::remove_dir_all(&item.path).map_err(|e| e.to_string()),
                        "regkey" => match backup_regkey(&item.path) {
                            Ok(_) => delete_regkey(&item.path),
                            Err(e) => Err(format!("backup failed, not deleted: {}", e)),
                        },
                        _ => Ok(()),
                    };
                    let job = self.job.as_mut().unwrap();
                    job.done += 1;
                    if let Err(e) = ok {
                        job.errors.push(format!("{}: {}", item.path, e));
                        failed.push(item);
                    }
                }
                self.leftovers.extend(failed);
            }
            JobKind::JunkDelete => {
                let mut failed = Vec::new();
                for _ in 0..25 {
                    let Some(item) = self.pending_junk.pop_front() else {
                        break;
                    };
                    let p = PathBuf::from(&item.path);
                    let ok = if p.is_dir() {
                        std::fs::remove_dir_all(&p)
                    } else {
                        std::fs::remove_file(&p)
                    };
                    let job = self.job.as_mut().unwrap();
                    job.done += 1;
                    if let Err(e) = ok {
                        job.errors.push(format!("{}: {}", item.path, e));
                        failed.push(item);
                    }
                }
                self.junk.extend(failed);
            }
        }
        let finished = match kind {
            JobKind::LeftoverDelete => self.pending_leftovers.is_empty(),
            JobKind::JunkDelete => self.pending_junk.is_empty(),
        };
        if finished {
            let job = self.job.take().unwrap();
            self.finish_job(job);
        }
    }

    fn finish_job(&mut self, job: Job) {
        match job.kind {
            JobKind::LeftoverDelete => {
                let deleted = job.done - job.errors.len() - job.skipped;
                let skipped_note = if job.skipped > 0 {
                    format!(", {} already gone", job.skipped)
                } else {
                    String::new()
                };
                let msg = if job.errors.is_empty() {
                    format!("Deleted {} leftover items{}.", deleted, skipped_note)
                } else {
                    format!(
                        "Deleted {} items, {} errors{skipped_note} (first: {})",
                        deleted,
                        job.errors.len(),
                        job.errors[0]
                    )
                };
                append_log(&msg);
                self.logs = load_logs();
                self.backups = load_backups();
                self.status = msg;
            }
            JobKind::JunkDelete => {
                let failed = job.errors.len();
                self.status = if failed == 0 {
                    format!("Deleted {} junk items.", job.done)
                } else {
                    format!(
                        "Deleted {} junk items, {} failed.",
                        job.done - failed,
                        failed
                    )
                };
            }
        }
    }

    pub(crate) fn select_all_leftovers(&mut self, checked: bool) {
        for l in &mut self.leftovers {
            l.checked = checked;
        }
    }
    pub(crate) fn select_all_junk(&mut self, checked: bool) {
        for j in &mut self.junk {
            j.checked = checked;
        }
    }

    pub(crate) fn export_apps_csv(&mut self) {
        let path = std::env::temp_dir().join("sweep-apps.csv");
        let mut lines = vec!["Name,Version,Publisher,InstallLocation".to_string()];
        for a in &self.apps {
            lines.push(format!(
                "\"{}\",\"{}\",\"{}\",\"{}\"",
                a.name.replace('"', "'"),
                a.version.replace('"', "'"),
                a.publisher.replace('"', "'"),
                a.install_location.replace('"', "'")
            ));
        }
        match std::fs::write(&path, lines.join("\n")) {
            Ok(_) => {
                self.status = format!("Exported app list to {}", path.display());
                let _ = Command::new("explorer.exe")
                    .arg(format!("/select,{}", path.display()))
                    .spawn();
            }
            Err(e) => self.status = format!("Export failed: {}", e),
        }
    }

    pub(crate) fn empty_recycle_bin(&mut self) {
        let r = Command::new("powershell")
            .creation_flags(0x0800_0000)
            .args([
                "-NoProfile",
                "-Command",
                "try { Clear-RecycleBin -Force -ErrorAction Stop; exit 0 } catch { exit 1 }",
            ])
            .status();
        self.status = match r {
            Ok(s) if s.success() => "Recycle Bin cleared.".into(),
            Ok(_) => "Failed to clear the Recycle Bin (items may be in use).".into(),
            Err(e) => format!("Failed: {}", e),
        };
    }

    pub(crate) fn clear_recent(&mut self) {
        let mut removed = 0usize;
        if let Ok(appdata) = std::env::var("APPDATA") {
            let recent = std::path::PathBuf::from(appdata).join("Microsoft\\Windows\\Recent");
            if let Ok(rd) = std::fs::read_dir(recent) {
                for e in rd.flatten() {
                    let p = e.path();
                    let ok = if p.is_dir() {
                        std::fs::remove_dir_all(&p).is_ok()
                    } else {
                        std::fs::remove_file(&p).is_ok()
                    };
                    if ok {
                        removed += 1;
                    }
                }
            }
        }
        self.status = format!("Cleared {} recent items.", removed);
    }

    pub(crate) fn remove_windows_app(&mut self) {
        if self.apps_rx.is_some() {
            self.status = "Please wait for the current removal to finish.".into();
            return;
        }
        let Some(app) = self.selected_app() else {
            self.status = "Select a Windows app first".into();
            return;
        };
        let pkg = app.install_location.clone();
        if pkg.is_empty() {
            self.status = "No package name found".into();
            return;
        }
        let name = app.name.clone();
        let waker = self.waker.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.apps_rx = Some(rx);
        self.status = format!("Removing Windows app {}...", name);
        std::thread::spawn(move || {
            let ok = Command::new("powershell")
                .creation_flags(0x0800_0000)
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!("Remove-AppxPackage -Package '{}'", pkg.replace('\'', "''")),
                ])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            let apps = load_windows_apps();
            if tx.send((name, ok, apps)).is_ok()
                && let Some(waker) = waker
            {
                waker.wake();
            }
        });
    }

    pub(crate) fn delete_startup(&mut self) {
        let Some(i) = self.selected else {
            self.status = "Select a startup entry first".into();
            return;
        };
        let list = self.filtered_startups();
        let Some(entry) = list.get(i).map(|e| (*e).clone()) else {
            return;
        };
        match delete_startup_entry(&entry) {
            Ok(_) => {
                let msg = format!("Deleted startup entry '{}'", entry.name);
                self.startups = load_startups();
                self.selected = None;
                self.status = msg;
            }
            Err(e) => self.status = format!("Failed to delete startup '{}': {}", entry.name, e),
        }
    }

    pub(crate) fn scan_junk(&mut self) {
        self.junk = crate::scanner::scan_junk();
        let total: u64 = self.junk.iter().map(|j| j.size_kb).sum();
        self.status = format!(
            "Found {} junk items (~{} MB). Review and delete selected.",
            self.junk.len(),
            total / 1024
        );
    }

    pub(crate) fn delete_junk(&mut self) {
        if self.job.is_some() {
            self.status = "Please wait for the current operation to finish.".into();
            return;
        }
        let mut keep = Vec::new();
        let mut queue = VecDeque::new();
        for item in self.junk.drain(..) {
            if item.checked {
                queue.push_back(item);
            } else {
                keep.push(item);
            }
        }
        self.junk = keep;
        if queue.is_empty() {
            self.status = "No junk selected.".into();
            return;
        }
        let total = queue.len();
        self.pending_junk = queue;
        self.job = Some(Job {
            kind: JobKind::JunkDelete,
            total,
            done: 0,
            errors: vec![],
            skipped: 0,
        });
        self.status = format!("Deleting {} junk items...", total);
    }

    pub(crate) fn open_install_location(&mut self) {
        let Some(app) = self.selected_app() else {
            self.status = "Select an app first".into();
            return;
        };
        let p = app.install_location.trim().trim_matches('"').to_string();
        if p.is_empty() || !std::path::PathBuf::from(&p).exists() {
            self.status = "No install location found".into();
            return;
        }
        let path = std::path::PathBuf::from(&p);
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(&path).to_path_buf()
        };
        match Command::new("explorer.exe").arg(&target).spawn() {
            Ok(_) => self.status = format!("Opened {}", target.display()),
            Err(e) => self.status = format!("Failed to open {}: {}", target.display(), e),
        }
    }

    pub(crate) fn open_browser_ext_folder(&mut self) {
        let Some(i) = self.selected else {
            self.status = "Select an extension first".into();
            return;
        };
        let list = self.filtered_exts();
        let Some(ext) = list.get(i) else {
            return;
        };
        let path = std::path::PathBuf::from(&ext.path);
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(&path).to_path_buf()
        };
        match Command::new("explorer.exe").arg(&target).spawn() {
            Ok(_) => self.status = format!("Opened {}", target.display()),
            Err(e) => self.status = format!("Failed to open {}: {}", target.display(), e),
        }
    }
}

fn net_key(e: &NetEntry) -> (String, String, String, u32) {
    (e.proto.clone(), e.local.clone(), e.remote.clone(), e.pid)
}

fn process_key(p: &ProcessEntry) -> (u32, String) {
    (p.pid, p.name.clone())
}

fn reselect<T, K: PartialEq>(rows: &[T], old: Option<K>, key: impl Fn(&T) -> K) -> Option<usize> {
    let old = old?;
    rows.iter().position(|row| key(row) == old)
}
