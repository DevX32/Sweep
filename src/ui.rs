use crate::models::{SweepApp, Tab};
use cpui::{App, TableColumn, Ui};
use std::sync::atomic::Ordering;

impl App for SweepApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let status_at_start = self.status.clone();
        self.start_live_ticker(ui.waker());
        self.step_work();
        let bg = ui.theme().background;
        let border_colorref = ((bg.b.clamp(0.0, 1.0) * 255.0) as u32) << 16
            | ((bg.g.clamp(0.0, 1.0) * 255.0) as u32) << 8
            | (bg.r.clamp(0.0, 1.0) * 255.0) as u32;
        self.ensure_borderless(border_colorref);
        if self.uninstall_finished_pending {
            self.uninstall_finished_pending = false;
            ui.open_dialog("leftovers");
            ui.request_repaint();
        }
        if self.job.is_some()
            || self.update_checking
            || self.uninstall_child.is_some()
            || self.apps_rx.is_some()
            || self.service_rx.is_some()
        {
            ui.request_repaint();
        }
        ui.column().w_fill().h_fill().children(|ui| {
            crate::components::title_bar(ui, self);
            ui.row().w_fill().h_fill().children(|ui| {
                crate::components::sidebar(ui, self);


            ui.column().w_fill().h_fill().p(24).gap(14).children(|ui| {
                crate::components::header(ui, self);
                ui.separator();


                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    if !matches!(self.current_tab(), Tab::Junk | Tab::Tools | Tab::Evidence | Tab::History) {
                        let prev = self.filter.clone();
                        ui.text_input(&mut self.filter).placeholder("Filter by name or publisher...");
                        if self.filter != prev { self.selected = None; }
                    }

                });

                crate::components::actions_bar(ui, self);
                crate::components::progress_bar(ui, self);


                crate::components::selected_details(ui, self);


                match self.current_tab() {
                    Tab::Programs => {
                        let rows = self.filtered_apps();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} apps", rows.len())); ui.text("Select a row, then uninstall or scan leftovers.").muted(); });
                        let mut sel = self.selected;
let sel_before = sel;
                        let cols = [TableColumn::new("Name"), TableColumn::new("Version").w(120), TableColumn::new("Size").w(90), TableColumn::new("Publisher").w(260)];
                        ui.table(&cols, rows.len()).h_fill().selected(&mut sel).show(|row, i| {
                            let Some(app) = rows.get(i) else { return; };
                            row.cell(|ui| {
                                ui.row().gap(8).items_center().children(|ui| {
                                    match self.icons.get(&app.icon_path).cloned().flatten() {
                                        Some(bmp) => { ui.image(&bmp).w(20).h(20); }
                                        None => { ui.text(app.name.chars().next().unwrap_or('?').to_string()).muted(); }
                                    }
                                    if sel_before == Some(i) { ui.text(&app.name).font_semibold(); } else { ui.text(&app.name); }
                                });
                            });
                            row.text(if app.version.is_empty() { "-" } else { &app.version }).muted();
                            row.text(if app.size_kb == 0 { "-".to_string() } else { format!("{} MB", (app.size_kb/1024).max(1)) }).muted();
                            row.text(if app.publisher.is_empty() { "-" } else { &app.publisher }).muted();
                        });
                        self.selected = sel;
                    }
                    Tab::WindowsApps => {
                        let rows = self.filtered_win_apps();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} apps", rows.len())); ui.text("Removable Appx packages only.").muted(); });
                        let mut sel = self.selected;
let sel_before = sel;
                        let cols = [TableColumn::new("Name"), TableColumn::new("Version").w(160)];
                        ui.table(&cols, rows.len()).h_fill().selected(&mut sel).show(|row, i| {
                            let Some(app) = rows.get(i) else { return; };
                            row.cell(|ui| {
                                ui.row().gap(8).items_center().children(|ui| {
                                    match self.icons.get(&app.icon_path).cloned().flatten() {
                                        Some(bmp) => { ui.image(&bmp).w(20).h(20); }
                                        None => { ui.text(app.name.chars().next().unwrap_or('?').to_string()).muted(); }
                                    }
                                    if sel_before == Some(i) { ui.text(&app.name).font_semibold(); } else { ui.text(&app.name); }
                                });
                            });
                            row.text(&app.version).muted();
                        });
                        self.selected = sel;
                    }
                    Tab::Startup => {
                        let rows = self.filtered_startups();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} entries", rows.len())); ui.text("Run keys and Startup folder entries (use Tools > Task Scheduler for tasks).").muted(); });
                        let mut sel = self.selected;
let sel_before = sel;
                        let cols = [TableColumn::new("Name").w(260), TableColumn::new("Location").w(320), TableColumn::new("Command")];
                        ui.table(&cols, rows.len()).h_fill().selected(&mut sel).show(|row, i| {
                            let Some(e) = rows.get(i) else { return; };
                            if sel_before == Some(i) { row.text(&e.name).font_semibold(); } else { row.text(&e.name); } row.text(&e.location).muted(); row.text(&e.command).muted();
                        });
                        self.selected = sel;
                    }
                    Tab::Browsers => {
                        let rows = self.filtered_exts();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} extensions", rows.len())); ui.text("Folder view for manual review/removal.").muted(); });
                        let mut sel = self.selected;
let sel_before = sel;
                        let cols = [TableColumn::new("Browser").w(120), TableColumn::new("Extension/ID").w(360), TableColumn::new("Path")];
                        ui.table(&cols, rows.len()).h_fill().selected(&mut sel).show(|row, i| {
                            let Some(e) = rows.get(i) else { return; };
                            row.text(&e.browser); if sel_before == Some(i) { row.text(&e.id).font_semibold(); } else { row.text(&e.id); } row.text(&e.path).muted();
                        });
                        self.selected = sel;
                    }
                    Tab::Network => {
                        let rows = self.filtered_net();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} connections", rows.len())); ui.text("TCP/UDP sockets with owning process (netstat). Refreshes every 2s.").muted(); });
                        let mut sel = self.selected;
let sel_before = sel;
                        let cols = [TableColumn::new("Proto").w(70), TableColumn::new("Local Address"), TableColumn::new("Remote Address"), TableColumn::new("State").w(130), TableColumn::new("PID").w(70), TableColumn::new("Process").w(200)];
                        ui.table(&cols, rows.len()).h_fill().selected(&mut sel).show(|row, i| {
                            let Some(e) = rows.get(i) else { return; };
                            row.text(&e.proto);
                            if sel_before == Some(i) { row.text(&e.local).font_semibold(); } else { row.text(&e.local); }
                            row.text(&e.remote).muted();
                            row.text(if e.state.is_empty() { "-" } else { &e.state }).muted();
                            row.text(e.pid.to_string()).muted();
                            row.text(&e.process).muted();
                        });
                        self.selected = sel;
                    }
                    Tab::Services => {
                        let rows = self.filtered_services();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} services", rows.len())); ui.text("All Windows services (sc query). Refreshes every 5s.").muted(); });
                        let mut sel = self.selected;
let sel_before = sel;
                        let cols = [TableColumn::new("Service").w(260), TableColumn::new("Display Name"), TableColumn::new("State").w(140)];
                        ui.table(&cols, rows.len()).h_fill().selected(&mut sel).show(|row, i| {
                            let Some(e) = rows.get(i) else { return; };
                            if sel_before == Some(i) { row.text(&e.name).font_semibold(); } else { row.text(&e.name); }
                            row.text(if e.display_name.is_empty() { "-" } else { &e.display_name }).muted();
                            row.text(if e.state.is_empty() { "-" } else { &e.state }).muted();
                        });
                        self.selected = sel;
                    }
                    Tab::Processes => {
                        let rows = self.filtered_processes();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} processes", rows.len())); ui.text("Sorted by memory (tasklist). Refreshes every 2s.").muted(); });
                        let mut sel = self.selected;
let sel_before = sel;
                        let cols = [TableColumn::new("Process"), TableColumn::new("PID").w(80), TableColumn::new("Session").w(160), TableColumn::new("Memory").w(120)];
                        ui.table(&cols, rows.len()).h_fill().selected(&mut sel).show(|row, i| {
                            let Some(e) = rows.get(i) else { return; };
                            if sel_before == Some(i) { row.text(&e.name).font_semibold(); } else { row.text(&e.name); }
                            row.text(e.pid.to_string()).muted();
                            row.text(&e.session).muted();
                            row.text(format!("{} MB", e.memory_kb / 1024)).muted();
                        });
                        self.selected = sel;
                    }
                    Tab::Junk => {
                        let total: u64 = self.junk.iter().map(|j| j.size_kb).sum();
                        let sel: u64 = self.junk.iter().filter(|j| j.checked).map(|j| j.size_kb).sum();
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} items", self.junk.len())); crate::components::badge(ui, format!("{} MB total", total/1024)); crate::components::badge(ui, format!("{} MB selected", sel/1024)); ui.text("Scan temp folders, then review and delete selected.").muted(); });
                        let count = self.junk.len();
                        ui.list(count).row_height(28).h_fill().show(|ui, i| {
                            ui.row().fill().px(8).gap(8).items_center().children(|ui| {
                                if let Some(j) = self.junk.get_mut(i) {
                                    ui.checkbox(&mut j.checked, "");
                                }
                                if let Some(j) = self.junk.get(i) {
                                    ui.text(format!("{} KB", j.size_kb)).muted().w(90);
                                    ui.text(&j.path);
                                }
                            });
                        });
                    }
                    Tab::Evidence => {
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, "Traces"); ui.text("Quick cleanup actions. Review before using.").muted(); });
                        ui.text("• Recent items: clears Recent shortcuts list").muted();
                        ui.text("• Recycle Bin: permanently empties bin").muted();
                        ui.text("• Temp: scan and delete selectively in Junk Cleaner").muted();
                        ui.text("• Browser caches: Chrome/Edge/Brave cache folders (close browser first)").muted();
                        ui.text("• DNS: flushes DNS resolver cache").muted();
                        ui.text("• Clipboard: clears current clipboard").muted();
                    }
                    Tab::History => {
                        let backups = &self.backups;
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, format!("{} log entries", self.logs.len())); crate::components::badge(ui, format!("{} backups", backups.len())); ui.text("Action log + registry backups (.reg in temp).").muted(); });
                        ui.text("Backups:").font_medium();
                        let bcount = backups.len().min(20);
                        ui.list(bcount).row_height(24).h(160).show(|ui, i| {
                            let Some(line) = backups.get(i) else { return; };
                            ui.row().fill().px(8).gap(8).children(|ui| { ui.text(line).muted(); });
                        });
                        ui.separator();
                        ui.text("Log:").font_medium();
                        let count = self.logs.len();
                        ui.list(count).row_height(24).h_fill().show(|ui, i| {
                            let Some(line) = self.logs.get(i) else { return; };
                            ui.row().fill().px(8).gap(8).children(|ui| { ui.text(line).muted(); });
                        });
                    }
                    Tab::Tools => {
                        ui.row().gap(8).items_center().children(|ui| { crate::components::badge(ui, "System"); ui.text("Common Windows maintenance tools.").muted(); });
                        crate::components::tools_rows(ui);
                    }
                }

            });
            });
            crate::components::status_bar(ui, self);
        });
        crate::components::leftovers_modal(ui, self);
        crate::components::confirm_uninstall_modal(ui, self);
        self.live_tab.store(self.tab, Ordering::Relaxed);
        self.maybe_live_refresh();
        if self.status != status_at_start {
            let msg = self.status.clone();
            let lower = msg.to_lowercase();
            let toast = ui.toast(msg);
            if lower.contains("fail")
                || lower.contains("error")
                || lower.starts_with("no ")
                || lower.contains("select a")
                || lower.contains("select an")
                || lower.contains("type a")
                || lower.contains("please wait")
                || lower.contains("refus")
            {
                toast.danger();
            } else {
                toast.success();
            }
        }
    }
}
