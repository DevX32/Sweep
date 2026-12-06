use crate::log::{append_log, load_backups, load_logs, log_path};
use crate::models::{ScanMode, SweepApp, Tab};
use cpui::{Color, IconName, Sizing, Ui};
use std::os::windows::process::CommandExt;
use std::process::Command;

pub(crate) fn badge(ui: &mut Ui<'_>, text: impl std::fmt::Display) {
    let t = ui.theme();
    ui.row()
        .px(8)
        .py(2)
        .gap(4)
        .items_center()
        .bg(t.muted)
        .rounded(3.0)
        .children(|ui| {
            ui.text(text).text_sm().text_color(t.muted_foreground);
        });
}

pub(crate) fn progress_bar(ui: &mut Ui<'_>, this: &SweepApp) {
    let Some((label, frac)) = this.progress() else {
        return;
    };
    ui.column().w_fill().gap(4).children(|ui| {
        ui.row()
            .w_fill()
            .justify_between()
            .items_center()
            .children(|ui| {
                ui.text(label).muted();
                ui.text(format!("{:.0}%", frac * 100.0)).muted();
            });
        ui.progress(frac).w_fill().aria_label("Operation progress");
    });
}

fn logo_mark(ui: &mut Ui<'_>) {
    ui.canvas(Sizing::Fixed(30.0), 30).paint(|p| {
        let (w, h) = (30.0, 30.0);
        let col = Color::hex(0xc9bcff);
        let curves = [
            ((0.08, 0.82), (0.52, 0.82), (0.92, 0.30)),
            ((0.08, 0.62), (0.42, 0.62), (0.70, 0.26)),
            ((0.08, 0.42), (0.34, 0.42), (0.50, 0.20)),
        ];
        for (a, c, b) in curves {
            let mut prev = a;
            for i in 1..=12 {
                let t = i as f32 / 12.0;
                let u = 1.0 - t;
                let pt = (
                    u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                    u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
                );
                p.line((prev.0 * w, prev.1 * h), (pt.0 * w, pt.1 * h), 2.5, col);
                prev = pt;
            }
        }
    });
}

pub(crate) fn title_bar(ui: &mut Ui<'_>, this: &mut SweepApp) {
    ui.row()
        .w_fill()
        .h(52)
        .px(16)
        .gap(8)
        .items_center()
        .justify_between()
        .drag_window()
        .children(|ui| {
            ui.row().gap(10).items_center().children(|ui| {
                logo_mark(ui);
                ui.heading("Sweep").font_semibold();
            });
            ui.row().gap(6).children(|ui| {
                if ui
                    .button("Minimize")
                    .icon(IconName::Minus)
                    .small()
                    .outline()
                    .icon_only()
                    .tooltip("Minimize")
                    .clicked()
                {
                    this.minimize_window();
                }
                let (max_icon, max_tip) = if this.is_maximized() {
                    (IconName::WindowRestore, "Restore")
                } else {
                    (IconName::WindowMaximize, "Maximize")
                };
                if ui
                    .button(max_tip)
                    .icon(max_icon)
                    .small()
                    .outline()
                    .icon_only()
                    .tooltip(max_tip)
                    .clicked()
                {
                    this.toggle_maximize();
                }
                if ui
                    .button("Close")
                    .icon(IconName::Close)
                    .small()
                    .danger()
                    .icon_only()
                    .tooltip("Close")
                    .clicked()
                {
                    ui.close_window();
                }
            });
        });
    ui.separator();
}

pub(crate) fn sidebar(ui: &mut Ui<'_>, this: &mut SweepApp) {
    ui.column().w(260).h_fill().p(20).gap(10).children(|ui| {
        ui.text("Clean. Uninstall. Manage.").muted();
        ui.separator();

        ui.text("MANAGE").muted();
        let nav = [
            ("Programs", 0, format!("{}", this.apps.len())),
            ("Windows Apps", 1, format!("{}", this.win_apps.len())),
            ("Startup", 2, format!("{}", this.startups.len())),
            ("Services", 11, format!("{}", this.services.len())),
            ("Processes", 12, format!("{}", this.processes.len())),
            ("Browsers", 3, format!("{}", this.browser_exts.len())),
            ("Network", 4, format!("{}", this.net_entries.len())),
            ("Junk Cleaner", 5, format!("{}", this.junk.len())),
            ("Evidence Cleaner", 6, "".to_string()),
            ("History / Backups", 7, format!("{}", this.logs.len())),
            ("Windows Tools", 8, "".to_string()),
        ];
        for (label, idx, count) in nav {
            let active = this.tab == idx;
            let text = if count.is_empty() {
                label.to_string()
            } else {
                format!("{} ({})", label, count)
            };
            if active {
                if ui.button(text).primary().w_fill().clicked() {
                    this.tab = idx;
                    this.selected = None;
                    this.filter.clear();
                    this.leftovers.clear();
                }
            } else {
                if ui.button(text).outline().w_fill().clicked() {
                    this.tab = idx;
                    this.selected = None;
                    this.filter.clear();
                    this.leftovers.clear();
                }
            }
        }

        ui.separator();
        ui.text("SCAN MODE").muted();
        ui.row().gap(6).children(|ui| {
            let m = this.mode();
            if m == ScanMode::Safe {
                if ui.button("Safe").primary().small().clicked() {
                    this.scan_mode = 0;
                }
            } else {
                if ui.button("Safe").outline().small().clicked() {
                    this.scan_mode = 0;
                }
            }
            if m == ScanMode::Moderate {
                if ui.button("Moderate").primary().small().clicked() {
                    this.scan_mode = 1;
                }
            } else {
                if ui.button("Moderate").outline().small().clicked() {
                    this.scan_mode = 1;
                }
            }
            if m == ScanMode::Advanced {
                if ui.button("Advanced").primary().small().clicked() {
                    this.scan_mode = 2;
                }
            } else {
                if ui.button("Advanced").outline().small().clicked() {
                    this.scan_mode = 2;
                }
            }
        });
        ui.text(match this.mode() {
            ScanMode::Safe => "Only obvious leftovers",
            ScanMode::Moderate => "Common leftovers + uninstall entries",
            ScanMode::Advanced => "Wider registry/name match (review carefully)",
        })
        .muted();
        ui.separator();
        ui.text("OPTIONS").muted();
        let sys_label = if this.show_system_components {
            "Hide system components"
        } else {
            "Show system components"
        };
        if ui.button(sys_label).outline().w_fill().clicked() {
            this.show_system_components = !this.show_system_components;
            this.refresh();
        }
        let check_label = if this.update_checking {
            "Checking..."
        } else {
            "Check for updates"
        };
        if ui.button(check_label).outline().w_fill().clicked() {
            this.check_updates_async(true);
        }
        let update = this.update_available.clone();
        if let Some(u) = update {
            if ui
                .button(format!("Download update {}", u.version))
                .primary()
                .w_fill()
                .clicked()
            {
                this.download_update();
            }
            ui.text(format!("New version {} available", u.version))
                .muted();
        }
    });
}

pub(crate) fn status_bar(ui: &mut Ui<'_>, this: &SweepApp) {
    ui.separator();
    ui.row()
        .w_fill()
        .h(32)
        .px(12)
        .items_center()
        .children(|ui| {
            ui.text(&this.status).muted();
        });
}

pub(crate) fn header(ui: &mut Ui<'_>, this: &mut SweepApp) {
    ui.row()
        .w_fill()
        .justify_between()
        .items_center()
        .children(|ui| {
            ui.column().gap(4).children(|ui| {
                ui.heading(match this.current_tab() {
                    Tab::Programs => "Programs",
                    Tab::WindowsApps => "Windows Apps",
                    Tab::Startup => "Startup Manager",
                    Tab::Browsers => "Browser Extensions",
                    Tab::Network => "Network Connections",
                    Tab::Junk => "Junk Cleaner",
                    Tab::Evidence => "Evidence Cleaner",
                    Tab::History => "History / Backups",
                    Tab::Tools => "Windows Tools",
                    Tab::Services => "Services",
                    Tab::Processes => "Processes",
                });
                ui.text(match this.current_tab() {
                    Tab::Programs => "Uninstall apps and clean leftovers.",
                    Tab::WindowsApps => "Remove built-in/store apps you don't need.",
                    Tab::Startup => "Control what runs when Windows starts.",
                    Tab::Browsers => "Find browser extension folders to review/remove.",
                    Tab::Network => "TCP/UDP connections and listening ports (netstat).",
                    Tab::Junk => "Scan temp files and clean common traces.",
                    Tab::Evidence => {
                        "Clear common Windows traces (recent, recycle bin, temp, DNS, clipboard)."
                    }
                    Tab::History => "Uninstall/delete log and registry backup files.",
                    Tab::Tools => "Quick access to Windows system tools.",
                    Tab::Services => "Windows services: start or stop the selected service.",
                    Tab::Processes => "Running processes by memory. End the selected process.",
                })
                .muted();
            });
            ui.row().gap(8).children(|ui| {
                if ui.button("Refresh").outline().clicked() {
                    this.refresh();
                }
                if this.current_tab() == Tab::Programs
                    && ui.button("Export CSV").outline().clicked()
                {
                    this.export_apps_csv();
                }
            });
        });
}

pub(crate) fn actions_bar(ui: &mut Ui<'_>, this: &mut SweepApp) {
    ui.row().gap(8).children(|ui| match this.current_tab() {
        Tab::Programs => {
            if ui.button("Uninstall").primary().clicked() && this.request_uninstall() {
                ui.open_dialog("confirm-uninstall");
                ui.request_repaint();
            }
            if ui.button("Open install location").outline().clicked() {
                this.open_install_location();
            }
            if ui.button("Scan leftovers").outline().clicked() && this.scan_selected_leftovers() {
                ui.open_dialog("leftovers");
                ui.request_repaint();
            }
        }
        Tab::WindowsApps => {
            if ui.button("Remove selected").primary().clicked() {
                this.remove_windows_app();
            }
        }
        Tab::Startup => {
            if ui.button("Delete selected entry").primary().clicked() {
                this.delete_startup();
            }
        }
        Tab::Browsers => {
            if ui.button("Open folder").outline().clicked() {
                this.open_browser_ext_folder();
            }
        }
        Tab::Services => {
            if ui.button("Start service").primary().clicked() {
                this.start_selected_service();
            }
            if ui.button("Stop service").outline().clicked() {
                this.stop_selected_service();
            }
            if ui.button("Refresh services").outline().clicked() {
                this.refresh_services();
            }
        }
        Tab::Processes => {
            if ui.button("Refresh processes").primary().clicked() {
                this.refresh_processes();
            }
            if ui.button("End selected process").outline().clicked() {
                this.end_selected_task();
            }
        }
        Tab::Network => {
            if ui.button("Refresh connections").primary().clicked() {
                this.refresh_network();
            }
            if ui.button("Listening only").outline().clicked() {
                this.show_listening_only = !this.show_listening_only;
                this.selected = None;
            }
            if ui.button("End selected process").outline().clicked() {
                this.end_selected_process();
            }
        }
        Tab::Junk => {
            if ui.button("Scan junk").primary().clicked() {
                this.scan_junk();
            }
            {
                let n = this.junk.iter().filter(|j| j.checked).count();
                let label = format!("Delete selected junk ({})", n);
                if ui.button(label).outline().clicked() {
                    this.delete_junk();
                }
            }
            if ui.button("Select all").outline().clicked() {
                this.select_all_junk(true);
            }
            if ui.button("Select none").outline().clicked() {
                this.select_all_junk(false);
            }
        }
        Tab::Evidence => {
            if ui.button("Clear Recent").outline().clicked() {
                this.clear_recent();
            }
            if ui.button("Empty Recycle Bin").outline().clicked() {
                this.empty_recycle_bin();
            }
            if ui.button("Scan Temp").outline().clicked() {
                this.scan_junk();
                this.status = "Temp scanned. Review in Junk Cleaner.".into();
            }
            if ui.button("Flush DNS").outline().clicked() {
                let r = Command::new("ipconfig")
                    .creation_flags(0x0800_0000)
                    .args(["/flushdns"])
                    .status();
                this.status = match r {
                    Ok(s) if s.success() => "DNS cache flushed.".into(),
                    Ok(_) => "Failed to flush the DNS cache.".into(),
                    Err(e) => format!("Failed: {}", e),
                };
            }
            if ui.button("Clear Clipboard").outline().clicked() {
                let r = Command::new("cmd")
                    .creation_flags(0x0800_0000)
                    .args(["/C", "echo. | clip"])
                    .status();
                this.status = match r {
                    Ok(s) if s.success() => "Clipboard cleared.".into(),
                    _ => "Failed to clear clipboard.".into(),
                };
            }
            if ui.button("Clear Browser Caches").outline().clicked() {
                let mut cleared = 0usize;
                if let Ok(local) = std::env::var("LOCALAPPDATA") {
                    for root in [
                        r"Google\Chrome\User Data",
                        r"Microsoft\Edge\User Data",
                        r"BraveSoftware\Brave-Browser\User Data",
                    ] {
                        let Ok(rd) = std::fs::read_dir(std::path::PathBuf::from(&local).join(root))
                        else {
                            continue;
                        };
                        for profile in rd.flatten() {
                            let dir = profile.path().join("Cache");
                            if dir.exists() && std::fs::remove_dir_all(&dir).is_ok() {
                                cleared += 1;
                            }
                        }
                    }
                }
                this.status = format!(
                    "Cleared {} browser cache folders (close browsers first for best result).",
                    cleared
                );
            }
        }
        Tab::History => {
            if ui.button("Refresh").outline().clicked() {
                this.logs = load_logs();
                this.backups = load_backups();
                this.status = "Refreshed.".into();
            }
            if ui.button("Open log file").outline().clicked() {
                let _ = Command::new("notepad.exe").arg(log_path()).spawn();
            }
            if ui.button("Open backups folder").outline().clicked() {
                let _ = Command::new("explorer.exe")
                    .arg(std::env::temp_dir())
                    .spawn();
            }
            if ui.button("Restore latest backup").outline().clicked() {
                if let Some(p) = this.backups.first().cloned() {
                    let r = Command::new("reg")
                        .creation_flags(0x0800_0000)
                        .args(["import", &p])
                        .status();
                    this.status = match r {
                        Ok(s) if s.success() => format!("Restored backup: {}", p),
                        _ => format!("Failed to restore: {}", p),
                    };
                    append_log(&this.status.clone());
                    this.logs = load_logs();
                    this.backups = load_backups();
                } else {
                    this.status = "No backup files found.".into();
                }
            }
        }
        Tab::Tools => {
            ui.text("Open a Windows tool:").muted();
        }
    });
}

pub(crate) fn selected_details(ui: &mut Ui<'_>, this: &mut SweepApp) {
    match this.current_tab() {
        Tab::Programs | Tab::WindowsApps => {
            if let Some(app) = this.selected_app() {
                ui.text(format!(
                    "Selected: {}  •  {}  •  {}  •  {}",
                    app.name,
                    if app.version.is_empty() {
                        "-"
                    } else {
                        &app.version
                    },
                    if app.publisher.is_empty() {
                        "-"
                    } else {
                        &app.publisher
                    },
                    if app.install_location.is_empty() {
                        "no install location"
                    } else {
                        &app.install_location
                    }
                ))
                .muted();
            } else {
                ui.text("No item selected").muted();
            }
        }
        Tab::Startup => {
            if let Some(i) = this.selected {
                let rows = this.filtered_startups();
                if let Some(e) = rows.get(i) {
                    ui.text(format!("Selected: {}  •  {}", e.name, e.command))
                        .muted();
                } else {
                    ui.text("No item selected").muted();
                }
            } else {
                ui.text("No item selected").muted();
            }
        }
        Tab::Browsers => {
            if let Some(i) = this.selected {
                let rows = this.filtered_exts();
                if let Some(e) = rows.get(i) {
                    ui.text(format!("Selected: {}  •  {}", e.browser, e.path))
                        .muted();
                } else {
                    ui.text("No item selected").muted();
                }
            } else {
                ui.text("No item selected").muted();
            }
        }
        Tab::Services => {
            if let Some(i) = this.selected {
                let rows = this.filtered_services();
                if let Some(e) = rows.get(i) {
                    ui.text(format!(
                        "Selected: {}  •  {}  •  {}",
                        e.name, e.display_name, e.state
                    ))
                    .muted();
                } else {
                    ui.text("No item selected").muted();
                }
            } else {
                ui.text("No item selected").muted();
            }
        }
        Tab::Processes => {
            if let Some(i) = this.selected {
                let rows = this.filtered_processes();
                if let Some(e) = rows.get(i) {
                    ui.text(format!(
                        "Selected: {}  •  PID {}  •  {}  •  {} MB",
                        e.name,
                        e.pid,
                        e.session,
                        e.memory_kb / 1024
                    ))
                    .muted();
                } else {
                    ui.text("No item selected").muted();
                }
            } else {
                ui.text("No item selected").muted();
            }
        }
        Tab::Network => {
            if let Some(i) = this.selected {
                let rows = this.filtered_net();
                if let Some(e) = rows.get(i) {
                    ui.text(format!(
                        "Selected: {} {} -> {}  •  {}  •  {} ({})",
                        e.proto, e.local, e.remote, e.state, e.process, e.pid
                    ))
                    .muted();
                } else {
                    ui.text("No item selected").muted();
                }
            } else {
                ui.text("No item selected").muted();
            }
        }
        _ => {}
    }
}

pub(crate) fn confirm_uninstall_modal(ui: &mut Ui<'_>, this: &mut SweepApp) {
    let Some(app) = this.pending_uninstall.clone() else {
        return;
    };
    let title = format!("Uninstall {}", app.name);
    let detail = format!(
        "{} • {} • {}",
        if app.version.is_empty() {
            "-"
        } else {
            &app.version
        },
        if app.publisher.is_empty() {
            "-"
        } else {
            &app.publisher
        },
        if app.install_location.is_empty() {
            "no install location"
        } else {
            &app.install_location
        }
    );
    let ready = this
        .confirm_opened_at
        .map(|t| t.elapsed() >= std::time::Duration::from_millis(300))
        .unwrap_or(true);
    ui.dialog("confirm-uninstall").title(title).children(|ui| {
        ui.text(detail).muted();
        ui.text(
            "The uninstaller will open next. Leftovers are scanned automatically after it closes.",
        )
        .muted();
        ui.row().gap(8).children(|ui| {
            let c1 = ui
                .button("Create restore point & uninstall")
                .primary()
                .clicked();
            if ready && c1 {
                this.confirm_uninstall(true);
                ui.close_dialog("confirm-uninstall");
            }
            let c2 = ui.button("Uninstall without restore").outline().clicked();
            if ready && c2 {
                this.confirm_uninstall(false);
                ui.close_dialog("confirm-uninstall");
            }
            let c3 = ui.button("Cancel").outline().clicked();
            if ready && c3 {
                this.pending_uninstall = None;
                this.confirm_opened_at = None;
                ui.close_dialog("confirm-uninstall");
            }
        });
    });
}

pub(crate) fn leftovers_modal(ui: &mut Ui<'_>, this: &mut SweepApp) {
    let title = match &this.uninstall_scan {
        Some((name, _)) => format!("Leftovers — {}", name),
        None => "Leftovers".to_string(),
    };
    let still_installed = match &this.uninstall_scan {
        Some((name, _)) => this.apps.iter().any(|a| &a.name == name),
        None => false,
    };
    ui.dialog("leftovers").title(title).children(|ui| {
        if still_installed {
            ui.text(
                "This app still appears installed — the uninstall may have been cancelled. Nothing is preselected.",
            )
            .muted();
        }
        if this.leftovers.is_empty() {
            ui.text("No leftovers found.").muted();
        } else {
            let selected = this.leftovers.iter().filter(|l| l.checked).count();
            ui.text(format!(
                "{} found, {} selected. Registry entries are unchecked by default.",
                this.leftovers.len(),
                selected
            ))
            .muted();
            ui.row().gap(8).children(|ui| {
                if ui.button("Select all").small().outline().clicked() {
                    this.select_all_leftovers(true);
                }
                if ui.button("Select none").small().outline().clicked() {
                    this.select_all_leftovers(false);
                }
            });
            let file_idx: Vec<usize> = this
                .leftovers
                .iter()
                .enumerate()
                .filter(|(_, l)| l.kind != "regkey")
                .map(|(i, _)| i)
                .collect();
            let reg_idx: Vec<usize> = this
                .leftovers
                .iter()
                .enumerate()
                .filter(|(_, l)| l.kind == "regkey")
                .map(|(i, _)| i)
                .collect();
            ui.text(format!("Files & folders ({})", file_idx.len())).font_medium();
            if file_idx.is_empty() {
                ui.text("None").muted();
            } else {
                let file_count = file_idx.len();
                ui.list(file_count).row_height(28).h(170).show(|ui, j| {
                    let Some(&idx) = file_idx.get(j) else { return };
                    ui.row().fill().px(8).gap(8).items_center().children(|ui| {
                        if let Some(l) = this.leftovers.get_mut(idx) {
                            ui.checkbox(&mut l.checked, "");
                        }
                        if let Some(l) = this.leftovers.get(idx) {
                            badge(ui, &l.kind);
                            ui.text(&l.path).muted();
                        }
                    });
                });
            }
            ui.separator();
            ui.text(format!("Registry ({})", reg_idx.len())).font_medium();
            if reg_idx.is_empty() {
                ui.text("None").muted();
            } else {
                let reg_count = reg_idx.len();
                ui.list(reg_count).row_height(28).h(170).show(|ui, j| {
                    let Some(&idx) = reg_idx.get(j) else { return };
                    ui.row().fill().px(8).gap(8).items_center().children(|ui| {
                        if let Some(l) = this.leftovers.get_mut(idx) {
                            ui.checkbox(&mut l.checked, "");
                        }
                        if let Some(l) = this.leftovers.get(idx) {
                            ui.text(&l.path).muted();
                        }
                    });
                });
            }
        }
        ui.row().gap(8).children(|ui| {
            if ui.button("Rescan").outline().clicked() {
                this.rescan_uninstall_leftovers();
            }
            if ui.button("Cancel").outline().clicked() {
                ui.close_dialog("leftovers");
            }
            let n = this.leftovers.iter().filter(|l| l.checked).count();
            if ui
                .button(format!("Delete selected ({})", n))
                .primary()
                .clicked()
            {
                this.delete_leftovers();
                if n > 0 && this.job.is_some() {
                    ui.close_dialog("leftovers");
                }
            }
        });
    });
}

fn launch_tool(prog: &str) {
    let _ = Command::new("cmd")
        .creation_flags(0x0800_0000)
        .args(["/C", "start", "", prog])
        .spawn();
}

pub(crate) fn tools_rows(ui: &mut Ui<'_>) {
    ui.row().gap(8).children(|ui| {
        if ui.button("Services").outline().clicked() {
            launch_tool("services.msc");
        }
        if ui.button("Task Scheduler").outline().clicked() {
            launch_tool("taskschd.msc");
        }
        if ui.button("System Config").outline().clicked() {
            launch_tool("msconfig");
        }
        if ui.button("Registry Editor").outline().clicked() {
            launch_tool("regedit");
        }
    });
    ui.row().gap(8).children(|ui| {
        if ui.button("Disk Cleanup").outline().clicked() {
            let _ = Command::new("cleanmgr").spawn();
        }
        if ui.button("Device Manager").outline().clicked() {
            launch_tool("devmgmt.msc");
        }
        if ui.button("Programs & Features").outline().clicked() {
            launch_tool("appwiz.cpl");
        }
        if ui.button("Windows Update").outline().clicked() {
            let _ = Command::new("cmd")
                .creation_flags(0x0800_0000)
                .args(["/C", "start ms-settings:windowsupdate"])
                .spawn();
        }
    });
    ui.row().gap(8).children(|ui| {
        if ui.button("System Info").outline().clicked() {
            let _ = Command::new("msinfo32").spawn();
        }
        if ui.button("Event Viewer").outline().clicked() {
            launch_tool("eventvwr.msc");
        }
        if ui.button("Defragment").outline().clicked() {
            launch_tool("dfrgui");
        }
        if ui.button("Command Prompt").outline().clicked() {
            let _ = Command::new("cmd").spawn();
        }
    });
    ui.row().gap(8).children(|ui| {
        if ui.button("Task Manager").outline().clicked() {
            let _ = Command::new("taskmgr").spawn();
        }
        if ui.button("Resource Monitor").outline().clicked() {
            let _ = Command::new("resmon").spawn();
        }
        if ui.button("Network Connections").outline().clicked() {
            let _ = Command::new("cmd")
                .creation_flags(0x0800_0000)
                .args(["/C", "start ncpa.cpl"])
                .spawn();
        }
        if ui.button("Hosts File").outline().clicked() {
            let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
            let _ = Command::new("notepad.exe")
                .arg(format!("{}\\System32\\drivers\\etc\\hosts", windir))
                .spawn();
        }
        if ui.button("PowerShell").outline().clicked() {
            let _ = Command::new("powershell").spawn();
        }
    });
}
