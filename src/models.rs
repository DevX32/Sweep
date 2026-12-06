use std::collections::{HashMap, VecDeque};
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::Receiver;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Programs,
    WindowsApps,
    Startup,
    Browsers,
    Network,
    Junk,
    Evidence,
    History,
    Tools,
    Services,
    Processes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ScanMode {
    Safe,
    Moderate,
    Advanced,
}

#[derive(Clone)]
pub(crate) struct AppEntry {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) publisher: String,
    pub(crate) uninstall: String,
    pub(crate) install_location: String,
    pub(crate) icon_path: String,
    pub(crate) size_kb: u64,
}

#[derive(Clone)]
pub(crate) struct StartupEntry {
    pub(crate) name: String,
    pub(crate) command: String,
    pub(crate) location: String,
}

#[derive(Clone)]
pub(crate) struct BrowserExt {
    pub(crate) browser: String,
    pub(crate) id: String,
    pub(crate) path: String,
}

#[derive(Clone)]
pub(crate) struct NetEntry {
    pub(crate) proto: String,
    pub(crate) local: String,
    pub(crate) remote: String,
    pub(crate) state: String,
    pub(crate) pid: u32,
    pub(crate) process: String,
}

#[derive(Clone)]
pub(crate) struct ServiceEntry {
    pub(crate) name: String,
    pub(crate) display_name: String,
    pub(crate) state: String,
}

#[derive(Clone)]
pub(crate) struct ProcessEntry {
    pub(crate) name: String,
    pub(crate) pid: u32,
    pub(crate) session: String,
    pub(crate) memory_kb: u64,
}

#[derive(Clone)]
pub(crate) struct JunkItem {
    pub(crate) path: String,
    pub(crate) size_kb: u64,
    pub(crate) checked: bool,
}

#[derive(Clone)]
pub(crate) struct Leftover {
    pub(crate) kind: String,
    pub(crate) path: String,
    pub(crate) checked: bool,
}

#[derive(Clone)]
pub(crate) struct UpdateInfo {
    pub(crate) version: String,
    pub(crate) download_url: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobKind {
    LeftoverDelete,
    JunkDelete,
}

pub(crate) enum LiveUpdate {
    Network(Vec<NetEntry>),
    Services(Vec<ServiceEntry>),
    Processes(Vec<ProcessEntry>),
}

pub(crate) struct Job {
    pub(crate) kind: JobKind,
    pub(crate) total: usize,
    pub(crate) done: usize,
    pub(crate) errors: Vec<String>,
    pub(crate) skipped: usize,
}

pub(crate) struct SweepApp {
    pub(crate) tab: usize,
    pub(crate) scan_mode: usize,
    pub(crate) apps: Vec<AppEntry>,
    pub(crate) win_apps: Vec<AppEntry>,
    pub(crate) startups: Vec<StartupEntry>,
    pub(crate) browser_exts: Vec<BrowserExt>,
    pub(crate) junk: Vec<JunkItem>,
    pub(crate) filter: String,
    pub(crate) selected: Option<usize>,
    pub(crate) status: String,
    pub(crate) leftovers: Vec<Leftover>,
    pub(crate) logs: Vec<String>,
    pub(crate) backups: Vec<String>,
    pub(crate) show_system_components: bool,
    pub(crate) job: Option<Job>,
    pub(crate) pending_leftovers: VecDeque<Leftover>,
    pub(crate) pending_junk: VecDeque<JunkItem>,
    pub(crate) native_hwnd: Option<isize>,
    pub(crate) border_color: u32,
    pub(crate) corners_round: bool,
    pub(crate) net_entries: Vec<NetEntry>,
    pub(crate) show_listening_only: bool,
    pub(crate) services: Vec<ServiceEntry>,
    pub(crate) processes: Vec<ProcessEntry>,
    pub(crate) icons: HashMap<String, Option<cpui::Bitmap>>,
    pub(crate) update_available: Option<UpdateInfo>,
    pub(crate) update_checking: bool,
    pub(crate) update_manual_check: bool,
    pub(crate) update_rx: Option<Receiver<Result<Option<UpdateInfo>, String>>>,
    pub(crate) live_tab: Arc<AtomicUsize>,
    pub(crate) live_rx: Option<Receiver<LiveUpdate>>,
    pub(crate) apps_rx: Option<Receiver<(String, bool, Vec<AppEntry>)>>,
    pub(crate) service_rx: Option<Receiver<(String, String, Vec<ServiceEntry>)>>,
    pub(crate) waker: Option<cpui::Waker>,
    pub(crate) last_live_refresh: Instant,
    pub(crate) uninstall_child: Option<Child>,
    pub(crate) uninstall_scan: Option<(String, String)>,
    pub(crate) uninstall_finished_pending: bool,
    pub(crate) pending_uninstall: Option<AppEntry>,
    pub(crate) confirm_opened_at: Option<Instant>,
}
