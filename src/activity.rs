//! Activity Monitor: Overview graphs, Processes, Resource Waits, Data File I/O,
//! Recent Expensive Queries and Active Expensive Queries, refreshed every 10 seconds.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Stroke};

use crate::app::{App, Pane};
use crate::db::Table;

const REFRESH: Duration = Duration::from_secs(10);
const HISTORY: usize = 60;

pub(crate) struct Monitor {
    pub id: u64,
    pub server: u64,
    pub title: String,
    pub last: Option<Instant>,
    pub busy: bool,
    pub paused: bool,
    pub cpu: Vec<f32>,
    pub waiting: Vec<f32>,
    pub io: Vec<f32>,
    pub batches: Vec<f32>,
    prev_io: Option<(f64, Instant)>,
    prev_batches: Option<(f64, Instant)>,
    prev_waits: HashMap<String, f64>,
    prev_files: HashMap<String, (f64, f64, f64, f64)>,
    pub processes: Table,
    pub waits: Vec<Vec<String>>,
    pub files: Vec<Vec<String>>,
    pub recent: Table,
    pub active: Table,
    pub open: [bool; 6],
    pub selected: Option<String>,
    pub error: Option<String>,
    pub kill: Option<String>,
}

const SQL: &str = "SET NOCOUNT ON;
SELECT TOP (1) x.record.value('(./Record/SchedulerMonitorEvent/SystemHealth/ProcessUtilization)[1]', 'int') AS cpu
FROM (SELECT CONVERT(xml, record) AS record, [timestamp] FROM sys.dm_os_ring_buffers
      WHERE ring_buffer_type = N'RING_BUFFER_SCHEDULER_MONITOR' AND record LIKE N'%<SystemHealth>%') x ORDER BY x.[timestamp] DESC;
SELECT COUNT(*) AS waiting FROM sys.dm_os_waiting_tasks WHERE session_id > 50;
SELECT CAST(SUM(num_of_bytes_read + num_of_bytes_written) AS float) AS bytes FROM sys.dm_io_virtual_file_stats(NULL, NULL);
SELECT CAST(cntr_value AS float) AS batches FROM sys.dm_os_performance_counters WHERE counter_name = N'Batch Requests/sec';
SELECT s.session_id AS [Session ID], CASE s.is_user_process WHEN 1 THEN '1' ELSE '0' END AS [User Process], s.login_name AS [Login],
    DB_NAME(COALESCE(r.database_id, s.database_id)) AS [Database], COALESCE(t.task_state, CASE WHEN s.status = 'sleeping' THEN '' ELSE UPPER(s.status) END) AS [Task State],
    COALESCE(r.command, 'AWAITING COMMAND') AS [Command], s.program_name AS [Application], r.wait_time AS [Wait Time (ms)], r.wait_type AS [Wait Type],
    r.wait_resource AS [Wait Resource], NULLIF(r.blocking_session_id, 0) AS [Blocked By],
    CASE WHEN EXISTS (SELECT 1 FROM sys.dm_exec_requests b WHERE b.blocking_session_id = s.session_id) AND ISNULL(r.blocking_session_id, 0) = 0 THEN '1' ELSE '' END AS [Head Blocker],
    s.memory_usage * 8 AS [Memory Use (KB)], s.host_name AS [Host Name], g.name AS [Workload Group]
FROM sys.dm_exec_sessions s
LEFT JOIN sys.dm_exec_requests r ON r.session_id = s.session_id
LEFT JOIN sys.dm_os_tasks t ON t.task_address = r.task_address
LEFT JOIN sys.dm_resource_governor_workload_groups g ON g.group_id = s.group_id
ORDER BY s.session_id;
SELECT wait_type, CAST(wait_time_ms AS float) AS wait_ms, CAST(waiting_tasks_count AS float) AS tasks FROM sys.dm_os_wait_stats
WHERE wait_time_ms > 0 AND wait_type NOT IN (N'SLEEP_TASK', N'LAZYWRITER_SLEEP', N'SQLTRACE_BUFFER_FLUSH', N'XE_TIMER_EVENT', N'XE_DISPATCHER_WAIT',
    N'REQUEST_FOR_DEADLOCK_SEARCH', N'LOGMGR_QUEUE', N'CHECKPOINT_QUEUE', N'BROKER_TO_FLUSH', N'BROKER_TASK_STOP', N'CLR_AUTO_EVENT', N'DIRTY_PAGE_POLL',
    N'HADR_FILESTREAM_IOMGR_IOCOMPLETION', N'SP_SERVER_DIAGNOSTICS_SLEEP', N'FT_IFTS_SCHEDULER_IDLE_WAIT', N'WAITFOR', N'SOS_WORK_DISPATCHER',
    N'QDS_PERSIST_TASK_MAIN_LOOP_SLEEP', N'QDS_ASYNC_QUEUE', N'SLEEP_SYSTEMTASK', N'ONDEMAND_TASK_QUEUE', N'PVS_PREALLOCATE', N'XE_LIVE_TARGET_TVF');
SELECT DB_NAME(f.database_id) AS db, mf.physical_name AS file_name, CAST(f.num_of_bytes_read AS float) AS rd, CAST(f.num_of_bytes_written AS float) AS wr,
    CAST(f.io_stall AS float) AS stall, CAST(f.num_of_reads + f.num_of_writes AS float) AS ios
FROM sys.dm_io_virtual_file_stats(NULL, NULL) f JOIN sys.master_files mf ON mf.database_id = f.database_id AND mf.file_id = f.file_id;
SELECT TOP (20) SUBSTRING(st.text, qs.statement_start_offset / 2 + 1,
        (CASE WHEN qs.statement_end_offset = -1 THEN DATALENGTH(st.text) ELSE qs.statement_end_offset END - qs.statement_start_offset) / 2 + 1) AS [Query],
    CAST(qs.execution_count * 60.0 / NULLIF(DATEDIFF(SECOND, qs.creation_time, GETDATE()), 0) AS decimal(18, 2)) AS [Executions/min],
    CAST(qs.total_worker_time / 1000.0 / NULLIF(DATEDIFF(SECOND, qs.creation_time, GETDATE()), 0) AS decimal(18, 2)) AS [CPU (ms/sec)],
    CAST(qs.total_physical_reads * 1.0 / NULLIF(DATEDIFF(SECOND, qs.creation_time, GETDATE()), 0) AS decimal(18, 2)) AS [Physical Reads/sec],
    CAST(qs.total_logical_writes * 1.0 / NULLIF(DATEDIFF(SECOND, qs.creation_time, GETDATE()), 0) AS decimal(18, 2)) AS [Logical Writes/sec],
    CAST(qs.total_logical_reads * 1.0 / NULLIF(DATEDIFF(SECOND, qs.creation_time, GETDATE()), 0) AS decimal(18, 2)) AS [Logical Reads/sec],
    CAST(qs.total_elapsed_time / 1000.0 / qs.execution_count AS decimal(18, 2)) AS [Average Duration (ms)],
    (SELECT COUNT(*) FROM sys.dm_exec_query_stats q2 WHERE q2.query_hash = qs.query_hash) AS [Plan Count], DB_NAME(st.dbid) AS [Database]
FROM sys.dm_exec_query_stats qs CROSS APPLY sys.dm_exec_sql_text(qs.sql_handle) st
WHERE qs.last_execution_time > DATEADD(SECOND, -30, GETDATE())
ORDER BY qs.total_worker_time DESC;
SELECT r.session_id AS [Session ID], SUBSTRING(st.text, r.statement_start_offset / 2 + 1,
        (CASE WHEN r.statement_end_offset = -1 THEN DATALENGTH(st.text) ELSE r.statement_end_offset END - r.statement_start_offset) / 2 + 1) AS [Query],
    s.login_name AS [Login], DB_NAME(r.database_id) AS [Database], r.cpu_time AS [CPU (ms)], r.reads AS [Physical Reads], r.writes AS [Logical Writes],
    r.logical_reads AS [Logical Reads], r.total_elapsed_time AS [Elapsed Time (ms)], r.row_count AS [Row Count], r.wait_type AS [Wait Type],
    CAST(r.granted_query_memory * 8 / 1024.0 AS decimal(18, 2)) AS [Allocated Memory (MB)]
FROM sys.dm_exec_requests r JOIN sys.dm_exec_sessions s ON s.session_id = r.session_id CROSS APPLY sys.dm_exec_sql_text(r.sql_handle) st
WHERE r.session_id <> @@SPID AND s.is_user_process = 1
ORDER BY r.cpu_time DESC;";

impl Monitor {
    fn push(v: &mut Vec<f32>, x: f32) {
        v.push(x);
        if v.len() > HISTORY {
            v.remove(0);
        }
    }

    fn take(&mut self, tables: Vec<Table>) {
        let now = Instant::now();
        let t = |i: usize| tables.get(i).cloned().unwrap_or_default();
        let num = |tb: &Table, c: &str| tb.get(0, c).parse::<f64>().unwrap_or(0.0);
        Self::push(&mut self.cpu, num(&t(0), "cpu") as f32);
        Self::push(&mut self.waiting, num(&t(1), "waiting") as f32);
        let bytes = num(&t(2), "bytes");
        let io = self.prev_io.map(|(b, at)| ((bytes - b) / 1_048_576.0 / now.duration_since(at).as_secs_f64().max(0.1)) as f32).unwrap_or(0.0);
        self.prev_io = Some((bytes, now));
        Self::push(&mut self.io, io.max(0.0));
        let batches = num(&t(3), "batches");
        let br = self.prev_batches.map(|(b, at)| ((batches - b) / now.duration_since(at).as_secs_f64().max(0.1)) as f32).unwrap_or(0.0);
        self.prev_batches = Some((batches, now));
        Self::push(&mut self.batches, br.max(0.0));
        self.processes = t(4);
        // Waits: time spent since the last refresh.
        let w = t(5);
        let secs = REFRESH.as_secs_f64();
        let mut waits = Vec::new();
        let mut next = HashMap::new();
        for r in 0..w.rows.len() {
            let ty = w.get(r, "wait_type").to_string();
            let ms: f64 = w.get(r, "wait_ms").parse().unwrap_or(0.0);
            let tasks: f64 = w.get(r, "tasks").parse().unwrap_or(0.0);
            if let Some(prev) = self.prev_waits.get(&ty)
                && ms > *prev
            {
                let d = ms - prev;
                waits.push(vec![ty.clone(), format!("{:.0}", d / secs), format!("{:.0}", d), format!("{:.1}", d / 1000.0 / secs), format!("{:.0}", ms / 1000.0), format!("{tasks:.0}")]);
            }
            next.insert(ty, ms);
        }
        waits.sort_by(|a, b| b[1].parse::<f64>().unwrap_or(0.0).total_cmp(&a[1].parse::<f64>().unwrap_or(0.0)));
        self.prev_waits = next;
        self.waits = waits;
        let f = t(6);
        let mut files = Vec::new();
        let mut nextf = HashMap::new();
        for r in 0..f.rows.len() {
            let key = f.get(r, "file_name").to_string();
            let vals = (
                f.get(r, "rd").parse().unwrap_or(0.0),
                f.get(r, "wr").parse().unwrap_or(0.0),
                f.get(r, "stall").parse().unwrap_or(0.0),
                f.get(r, "ios").parse().unwrap_or(0.0),
            );
            let (pr, pw, ps, pi) = self.prev_files.get(&key).copied().unwrap_or(vals);
            let ios = vals.3 - pi;
            files.push(vec![
                f.get(r, "db").to_string(),
                key.clone(),
                format!("{:.1}", (vals.0 - pr) / 1_048_576.0 / secs),
                format!("{:.1}", (vals.1 - pw) / 1_048_576.0 / secs),
                format!("{:.0}", if ios > 0.0 { (vals.2 - ps) / ios } else { 0.0 }),
            ]);
            nextf.insert(key, vals);
        }
        self.prev_files = nextf;
        self.files = files;
        self.recent = t(7);
        self.active = t(8);
    }
}

impl App {
    pub(crate) fn open_activity(&mut self, server: u64) {
        if let Some(m) = self.monitors.iter().find(|m| m.server == server) {
            let id = m.id;
            self.show_document(Pane::Activity(id));
            return;
        }
        let id = self.id();
        let name = self.server(server).map(|s| s.session.info.server.trim().to_string()).unwrap_or_default();
        self.monitors.push(Monitor {
            id,
            server,
            title: format!("Activity Monitor - {name}"),
            last: None,
            busy: false,
            paused: false,
            cpu: Vec::new(),
            waiting: Vec::new(),
            io: Vec::new(),
            batches: Vec::new(),
            prev_io: None,
            prev_batches: None,
            prev_waits: HashMap::new(),
            prev_files: HashMap::new(),
            processes: Table::default(),
            waits: Vec::new(),
            files: Vec::new(),
            recent: Table::default(),
            active: Table::default(),
            open: [true, false, false, false, false, false],
            selected: None,
            error: None,
            kill: None,
        });
        self.show_document(Pane::Activity(id));
    }

    pub(crate) fn activity_fetched(&mut self, id: u64, result: Result<Vec<Table>, String>) {
        let Some(m) = self.monitors.iter_mut().find(|m| m.id == id) else { return };
        m.busy = false;
        match result {
            Ok(t) => {
                m.error = None;
                m.take(t);
            }
            Err(e) => m.error = Some(e),
        }
    }

    pub(crate) fn activity_pane(&mut self, ui: &mut egui::Ui, id: u64) {
        let mut refresh = None;
        let mut kill = None;
        {
            let Some(m) = self.monitors.iter_mut().find(|m| m.id == id) else { return };
            let due = m.last.is_none_or(|l| l.elapsed() >= REFRESH);
            if due && !m.busy && !m.paused {
                m.busy = true;
                m.last = Some(Instant::now());
                refresh = Some(m.server);
            }
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            ui.horizontal(|ui| {
                let label = if m.paused { "▶ Resume" } else { "⏸ Pause" };
                ui.toggle_value(&mut m.paused, label);
                if ui.button("Refresh").clicked() && !m.busy {
                    m.busy = true;
                    m.last = Some(Instant::now());
                    refresh = Some(m.server);
                }
                ui.weak("Refresh interval: 10 seconds");
                if m.busy {
                    ui.spinner();
                }
            });
            if let Some(e) = &m.error {
                ui.label(RichText::new(e).color(crate::props::RED));
            }
            let dark = ui.visuals().dark_mode;
            egui::ScrollArea::vertical().id_salt(("activity", id)).auto_shrink([false, false]).show(ui, |ui| {
                let titles = ["Overview", "Processes", "Resource Waits", "Data File I/O", "Recent Expensive Queries", "Active Expensive Queries"];
                for (i, title) in titles.iter().enumerate() {
                    let hdr = egui::CollapsingHeader::new(RichText::new(*title).strong()).id_salt(("act", id, i)).open(Some(m.open[i])).show(ui, |ui| match i {
                        0 => {
                            ui.horizontal(|ui| {
                                let w = ((ui.available_width() - 30.0) / 4.0).max(160.0);
                                chart(ui, w, "% Processor Time (%)", &m.cpu, Some(100.0), dark);
                                chart(ui, w, "Waiting Tasks", &m.waiting, None, dark);
                                chart(ui, w, "Database I/O (MB/sec)", &m.io, None, dark);
                                chart(ui, w, "Batch Requests/sec", &m.batches, None, dark);
                            });
                        }
                        1 => {
                            let sel = m.selected.clone();
                            if let Some(k) = table_ui(ui, ("proc", id), &m.processes, sel.as_deref(), true) {
                                match k {
                                    RowEvent::Select(s) => m.selected = Some(s),
                                    RowEvent::Kill(s) => m.kill = Some(s),
                                }
                            }
                        }
                        2 => rows_ui(ui, ("waits", id), &["Wait Category", "Wait Time (ms/sec)", "Recent Wait Time (ms)", "Average Waiter Count", "Cumulative Wait Time (sec)", "Waiting Tasks"], &m.waits),
                        3 => rows_ui(ui, ("files", id), &["Database", "File Name", "MB/sec Read", "MB/sec Written", "Response Time (ms)"], &m.files),
                        4 => {
                            table_ui(ui, ("recent", id), &m.recent, None, false);
                        }
                        _ => {
                            table_ui(ui, ("active", id), &m.active, None, false);
                        }
                    });
                    if hdr.header_response.clicked() {
                        m.open[i] = !m.open[i];
                    }
                }
            });
            if let Some(s) = m.kill.clone() {
                egui::Window::new("Kill Process").collapsible(false).resizable(false).show(ui.ctx(), |ui| {
                    ui.label(format!("Are you sure you want to kill process {s}?"));
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            kill = Some((m.server, s.clone()));
                            m.kill = None;
                        }
                        if ui.button("No").clicked() {
                            m.kill = None;
                        }
                    });
                });
            }
        }
        if let Some(server) = refresh {
            self.fetch(server, SQL.into(), crate::app::Pending::Activity { id });
        }
        if let Some((server, spid)) = kill
            && let Ok(n) = spid.parse::<u32>()
        {
            self.fetch(server, format!("KILL {n}"), crate::app::Pending::Ran { server, node: None, done: format!("Process {n} was killed.") });
        }
    }
}

enum RowEvent {
    Select(String),
    Kill(String),
}

fn chart(ui: &mut egui::Ui, w: f32, title: &str, data: &[f32], max: Option<f32>, dark: bool) {
    ui.vertical(|ui| {
        let last = data.last().copied().unwrap_or(0.0);
        ui.label(format!("{title}: {last:.0}"));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 110.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 0.0, if dark { Color32::from_rgb(30, 30, 30) } else { Color32::WHITE });
        let grid = if dark { Color32::from_rgb(60, 60, 60) } else { Color32::from_rgb(220, 220, 220) };
        for k in 1..4 {
            let y = rect.top() + rect.height() * k as f32 / 4.0;
            p.hline(rect.x_range(), y, Stroke::new(1.0, grid));
        }
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, grid), egui::StrokeKind::Inside);
        let top = max.unwrap_or_else(|| data.iter().copied().fold(1.0, f32::max) * 1.2);
        if data.len() > 1 {
            let step = rect.width() / (HISTORY - 1) as f32;
            let x0 = rect.right() - step * (data.len() - 1) as f32;
            let pts: Vec<egui::Pos2> = data.iter().enumerate().map(|(i, v)| egui::pos2(x0 + step * i as f32, rect.bottom() - (v / top).clamp(0.0, 1.0) * rect.height())).collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.5, Color32::from_rgb(0, 160, 0))));
        }
    });
}

fn rows_ui(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug + Copy, heads: &[&str], rows: &[Vec<String>]) {
    egui::ScrollArea::both().id_salt(id).max_height(260.0).show(ui, |ui| {
        egui::Grid::new((id, 1)).num_columns(heads.len()).striped(true).spacing([16.0, 2.0]).show(ui, |ui| {
            for h in heads {
                ui.strong(*h);
            }
            ui.end_row();
            for r in rows {
                for c in r {
                    ui.label(c);
                }
                ui.end_row();
            }
        });
    });
}

fn table_ui(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug + Copy, t: &Table, selected: Option<&str>, processes: bool) -> Option<RowEvent> {
    let mut ev = None;
    egui::ScrollArea::both().id_salt(id).max_height(300.0).show(ui, |ui| {
        egui::Grid::new((id, 1)).num_columns(t.columns.len()).striped(true).spacing([14.0, 2.0]).show(ui, |ui| {
            for c in &t.columns {
                ui.strong(c);
            }
            ui.end_row();
            for (r, row) in t.rows.iter().enumerate() {
                let key = t.get(r, "Session ID").to_string();
                for (j, v) in row.iter().enumerate() {
                    let text = v.clone().unwrap_or_default();
                    let text: String = text.chars().take(120).collect::<String>().replace('\n', " ");
                    if j == 0 && processes {
                        let resp = ui.selectable_label(selected == Some(key.as_str()), text);
                        if resp.clicked() {
                            ev = Some(RowEvent::Select(key.clone()));
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Kill Process").clicked() {
                                ev = Some(RowEvent::Kill(key.clone()));
                                ui.close();
                            }
                        });
                    } else {
                        ui.label(text);
                    }
                }
                ui.end_row();
            }
        });
    });
    ev
}
