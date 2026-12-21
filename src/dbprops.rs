//! Database Properties, Server Properties and New Database, page for page as in SSMS 22.

use eframe::egui::{self, RichText};

use crate::db::Table;
use crate::explorer::Kind;
use crate::format::{lit, qi};
use crate::props::{self, ExtProps, Prop, PermGrid, bit, tf};
use crate::security::Step as SStep;
use crate::tasks::{Out, TaskForm};

fn t(tables: &[Table], i: usize) -> Table {
    tables.get(i).cloned().unwrap_or_default()
}

const COMPAT: &[(&str, &str)] = &[
    ("SQL Server 2008 (100)", "100"),
    ("SQL Server 2012 (110)", "110"),
    ("SQL Server 2014 (120)", "120"),
    ("SQL Server 2016 (130)", "130"),
    ("SQL Server 2017 (140)", "140"),
    ("SQL Server 2019 (150)", "150"),
    ("SQL Server 2022 (160)", "160"),
    ("SQL Server 2025 (170)", "170"),
];

const RECOVERY: &[(&str, &str)] = &[("Full", "FULL"), ("Bulk-logged", "BULK_LOGGED"), ("Simple", "SIMPLE")];

fn mb(pages: &str) -> f64 {
    pages.parse::<f64>().unwrap_or(0.0) / 128.0
}

// ----- Files (Database Properties > Files, New Database > General) --------------

#[derive(Clone, Debug)]
pub struct DbFile {
    pub name: String,
    pub original_name: Option<String>,
    pub log: bool,
    pub filegroup: String,
    /// MB
    pub size: u32,
    pub original_size: u32,
    /// Growth: MB or percent; 0 = autogrowth off.
    pub growth: u32,
    pub percent: bool,
    /// MB; 0 = unlimited.
    pub max: u32,
    pub original_growth: (u32, bool, u32),
    pub path: String,
    pub file_name: String,
    pub remove: bool,
    pub edit_growth: bool,
}

impl DbFile {
    fn growth_text(&self) -> String {
        if self.growth == 0 {
            return "None".into();
        }
        let by = if self.percent { format!("By {} percent", self.growth) } else { format!("By {} MB", self.growth) };
        let max = if self.max == 0 { "Unlimited".to_string() } else { format!("Limited to {} MB", self.max) };
        format!("{by}, {max}")
    }

    fn spec(&self, sep: &str) -> String {
        let growth = if self.percent { format!("{}%", self.growth) } else { format!("{}KB", self.growth as u64 * 1024) };
        let max = if self.max == 0 { String::new() } else { format!(" , MAXSIZE = {}KB", self.max as u64 * 1024) };
        format!(
            "( NAME = {}, FILENAME = {} , SIZE = {}KB{max} , FILEGROWTH = {growth} )",
            lit(&self.name),
            lit(&format!("{}{sep}{}", self.path.trim_end_matches(['/', '\\']), self.file_name)),
            self.size as u64 * 1024
        )
    }

    fn from_row(f: &Table, r: usize) -> Self {
        let size = mb(f.get(r, "size")).ceil() as u32;
        let percent = bit(f.get(r, "is_percent_growth"));
        let growth = if percent { f.get(r, "growth").parse().unwrap_or(0) } else { mb(f.get(r, "growth")).round() as u32 };
        let max_raw: i64 = f.get(r, "max_size").parse().unwrap_or(-1);
        let max = if max_raw <= 0 || max_raw >= 268_435_456 { 0 } else { (max_raw / 128) as u32 };
        let phys = f.get(r, "physical_name").to_string();
        let (path, file) = match phys.rfind(['/', '\\']) {
            Some(i) => (phys[..i].to_string(), phys[i + 1..].to_string()),
            None => (String::new(), phys.clone()),
        };
        let fg = f.get(r, "filegroup");
        Self {
            name: f.get(r, "name").into(),
            original_name: Some(f.get(r, "name").into()),
            log: f.get(r, "type_desc") == "LOG",
            filegroup: if fg.is_empty() { "Not Applicable".into() } else { fg.into() },
            size,
            original_size: size,
            growth,
            percent,
            max,
            original_growth: (growth, percent, max),
            path,
            file_name: file,
            remove: false,
            edit_growth: false,
        }
    }
}

fn files_grid(ui: &mut egui::Ui, files: &mut [DbFile], filegroups: &[String]) {
    egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).inner_margin(4.0).show(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("files_grid").show(ui, |ui| {
            egui::Grid::new("db_files").num_columns(7).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                for h in ["Logical Name", "File Type", "Filegroup", "Size (MB)", "Autogrowth / Maxsize", "Path", "File Name"] {
                    ui.strong(h);
                }
                ui.end_row();
                for (i, f) in files.iter_mut().enumerate().filter(|(_, f)| !f.remove) {
                    let new = f.original_name.is_none();
                    ui.add_enabled(new, egui::TextEdit::singleline(&mut f.name).desired_width(150.0));
                    if new && i > 0 {
                        egui::ComboBox::from_id_salt(("ftype", i)).width(90.0).selected_text(if f.log { "LOG" } else { "ROWS Data" }).show_ui(ui, |ui| {
                            ui.selectable_value(&mut f.log, false, "ROWS Data");
                            ui.selectable_value(&mut f.log, true, "LOG");
                        });
                    } else {
                        ui.label(if f.log { "LOG" } else { "ROWS Data" });
                    }
                    if f.log {
                        ui.label("Not Applicable");
                    } else if new && i > 0 {
                        egui::ComboBox::from_id_salt(("ffg", i)).width(110.0).selected_text(&f.filegroup).show_ui(ui, |ui| {
                            for g in filegroups {
                                ui.selectable_value(&mut f.filegroup, g.clone(), g);
                            }
                        });
                    } else {
                        ui.label(&f.filegroup);
                    }
                    let min = if new { 1 } else { f.original_size };
                    ui.add(egui::DragValue::new(&mut f.size).range(min..=u32::MAX));
                    ui.horizontal(|ui| {
                        ui.label(f.growth_text());
                        if ui.small_button("...").on_hover_text("Change Autogrowth").clicked() {
                            f.edit_growth = !f.edit_growth;
                        }
                    });
                    ui.add_enabled(new, egui::TextEdit::singleline(&mut f.path).desired_width(220.0).min_size(egui::vec2(220.0, 0.0)));
                    ui.add_enabled(new, egui::TextEdit::singleline(&mut f.file_name).desired_width(160.0).min_size(egui::vec2(160.0, 0.0)));
                    ui.end_row();
                }
            });
        });
    });
    for f in files.iter_mut().filter(|f| f.edit_growth) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(format!("Change Autogrowth for {}", f.name));
            let mut on = f.growth > 0;
            if ui.checkbox(&mut on, "Enable Autogrowth").changed() {
                f.growth = if on { 64 } else { 0 };
            }
            ui.add_enabled_ui(on, |ui| {
                ui.label("File Growth");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut f.percent, true, "In Percent");
                    ui.radio_value(&mut f.percent, false, "In Megabytes");
                    ui.add(egui::DragValue::new(&mut f.growth).range(1..=u32::MAX));
                });
                ui.label("Maximum File Size");
                ui.horizontal(|ui| {
                    let mut limited = f.max > 0;
                    if ui.radio(limited, "Limited to (MB)").clicked() {
                        limited = true;
                        if f.max == 0 {
                            f.max = f.size.max(100);
                        }
                    }
                    ui.add_enabled(limited, egui::DragValue::new(&mut f.max).range(1..=u32::MAX));
                    if ui.radio(!limited, "Unlimited").clicked() {
                        f.max = 0;
                    }
                });
            });
            if ui.button("OK").clicked() {
                f.edit_growth = false;
            }
        });
    }
}

// ----- Database Properties ------------------------------------------------------------

pub fn db_load_sql(db: &str) -> String {
    let n = lit(db);
    let in_db = |sql: &str| format!("EXEC {}.sys.sp_executesql {};\n", qi(db), lit(sql));
    let mut s = format!(
        "SELECT d.*, SUSER_SNAME(d.owner_sid) AS owner_name, CONVERT(varchar(30), d.create_date, 120) AS created FROM sys.databases d WHERE d.name = {n};\n\
         SELECT CONVERT(varchar(30), MAX(CASE WHEN type = 'D' THEN backup_finish_date END), 120) AS last_full, \
         CONVERT(varchar(30), MAX(CASE WHEN type = 'L' THEN backup_finish_date END), 120) AS last_log FROM msdb.dbo.backupset WHERE database_name = {n};\n"
    );
    s.push_str(&in_db(
        "SELECT f.file_id, f.name, f.type_desc, f.physical_name, f.size, f.max_size, f.growth, CAST(f.is_percent_growth AS int) AS is_percent_growth, \
         ISNULL(fg.name, N'Not Applicable') AS filegroup, CAST(FILEPROPERTY(f.name, 'SpaceUsed') AS bigint) AS used \
         FROM sys.database_files f LEFT JOIN sys.filegroups fg ON fg.data_space_id = f.data_space_id ORDER BY f.type, f.file_id",
    ));
    s.push_str(&in_db(
        "SELECT fg.name, fg.type, CAST(fg.is_read_only AS int) AS ro, CAST(fg.is_default AS int) AS is_default, \
         (SELECT COUNT(*) FROM sys.database_files f WHERE f.data_space_id = fg.data_space_id) AS files FROM sys.filegroups fg ORDER BY fg.data_space_id",
    ));
    s.push_str(&in_db(
        "SELECT (SELECT COUNT(*) FROM sys.database_principals WHERE type IN ('S','U','G','E','X') AND principal_id > 4) AS users, \
         (SELECT CAST(SUM(memory_allocated_for_table_kb + memory_allocated_for_indexes_kb) AS bigint) FROM sys.dm_db_xtp_table_memory_stats) AS xtp_alloc, \
         (SELECT CAST(SUM(memory_used_by_table_kb + memory_used_by_indexes_kb) AS bigint) FROM sys.dm_db_xtp_table_memory_stats) AS xtp_used",
    ));
    s.push_str(&in_db("SELECT name, CAST(value AS nvarchar(max)) AS value FROM sys.extended_properties WHERE class = 0 ORDER BY name"));
    s.push_str(&in_db("SELECT * FROM sys.database_query_store_options"));
    s.push_str(&in_db("SELECT name, CAST(value AS nvarchar(100)) AS value FROM sys.database_scoped_configurations"));
    s.push_str(&format!(
        "SELECT CAST(ct.is_auto_cleanup_on AS int) AS auto_cleanup, ct.retention_period, ct.retention_period_units_desc FROM sys.change_tracking_databases ct WHERE ct.database_id = DB_ID({n});\n"
    ));
    s.push_str(&PermGrid::load_sql(Some(db)));
    s.push_str("\nSELECT name FROM sys.fn_helpcollations() ORDER BY name;\n");
    s.push_str("SELECT name FROM sys.server_principals WHERE type IN ('S','U','G') AND name NOT LIKE '##%' ORDER BY name;");
    s
}

#[derive(Clone)]
struct Filegroup {
    name: String,
    files: String,
    read_only: bool,
    original_ro: bool,
    default: bool,
    original_default: bool,
    new: bool,
    kind: String,
}

pub struct DbForm {
    db: String,
    owner: String,
    original_owner: String,
    logins: Vec<String>,
    general: Vec<Prop>,
    files: Vec<DbFile>,
    filegroups: Vec<Filegroup>,
    options_head: Vec<Prop>,
    options: Vec<Prop>,
    ct: Vec<Prop>,
    qs: Vec<Prop>,
    perms: PermGrid,
    ext: ExtProps,
    collation: String,
    sel: usize,
    sep: &'static str,
}

impl DbForm {
    pub fn parse(db: &str, tables: &[Table]) -> Result<Self, String> {
        let d = t(tables, 0);
        if d.rows.is_empty() {
            return Err(format!("Database '{db}' no longer exists. Refresh Object Explorer."));
        }
        let g = |k: &str| d.get(0, k).to_string();
        let b = t(tables, 1);
        let f = t(tables, 2);
        let fg = t(tables, 3);
        let misc = t(tables, 4);
        let ext = t(tables, 5);
        let qs = t(tables, 6);
        let scoped = t(tables, 7);
        let ct = t(tables, 8);
        let perms = PermGrid::parse(Some(db), db, &[t(tables, 9), t(tables, 10), t(tables, 11)]);
        let collations: Vec<String> = {
            let c = t(tables, 12);
            (0..c.rows.len()).map(|r| c.get(r, "name").to_string()).collect()
        };
        let logins_t = t(tables, 13);
        let logins = (0..logins_t.rows.len()).map(|r| logins_t.get(r, "name").to_string()).collect();
        let files: Vec<DbFile> = (0..f.rows.len()).map(|r| DbFile::from_row(&f, r)).collect();
        let size: f64 = (0..f.rows.len()).map(|r| mb(f.get(r, "size"))).sum();
        let free: f64 = (0..f.rows.len()).filter(|&r| f.get(r, "type_desc") != "LOG").map(|r| mb(f.get(r, "size")) - mb(f.get(r, "used"))).sum();
        let none = |v: &str| if v.is_empty() { "None".to_string() } else { v.to_string() };
        let kbmb = |v: &str| if v.is_empty() { "0.00 MB".to_string() } else { format!("{:.2} MB", v.parse::<f64>().unwrap_or(0.0) / 1024.0) };
        let general = vec![
            Prop::ro("Backup", "Last Database Backup", none(b.get(0, "last_full"))),
            Prop::ro("Backup", "Last Database Log Backup", none(b.get(0, "last_log"))),
            Prop::ro("Database", "Name", db),
            Prop::ro("Database", "Status", if g("state_desc") == "ONLINE" { "Normal".to_string() } else { g("state_desc") }),
            Prop::ro("Database", "Owner", g("owner_name")),
            Prop::ro("Database", "Date Created", g("created")),
            Prop::ro("Database", "Size", format!("{size:.2} MB")),
            Prop::ro("Database", "Space Available", format!("{free:.2} MB")),
            Prop::ro("Database", "Number of Users", misc.get(0, "users")),
            Prop::ro("Database", "Memory Allocated To Memory Optimized Objects", kbmb(misc.get(0, "xtp_alloc"))),
            Prop::ro("Database", "Memory Used By Memory Optimized Objects", kbmb(misc.get(0, "xtp_used"))),
            Prop::ro("Maintenance", "Collation", g("collation_name")),
        ];
        let mut coll: Vec<(String, String)> = collations.iter().map(|c| (c.clone(), c.clone())).collect();
        if coll.is_empty() {
            coll.push((g("collation_name"), g("collation_name")));
        }
        let coll_ref: Vec<(&str, &str)> = coll.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let options_head = vec![
            Prop::choice("", "Collation", &coll_ref, &g("collation_name"), "ALTER DATABASE {db} COLLATE {v}"),
            Prop::choice("", "Recovery model", RECOVERY, &g("recovery_model_desc"), "ALTER DATABASE {db} SET RECOVERY {v} WITH NO_WAIT"),
            Prop::choice("", "Compatibility level", COMPAT, &g("compatibility_level"), "ALTER DATABASE {db} SET COMPATIBILITY_LEVEL = {v}"),
            Prop::choice("", "Containment type", &[("None", "NONE"), ("Partial", "PARTIAL")], if g("containment") == "1" { "PARTIAL" } else { "NONE" }, "ALTER DATABASE {db} SET CONTAINMENT = {v} WITH NO_WAIT"),
        ];
        let sc = |name: &str| (0..scoped.rows.len()).find(|&r| scoped.get(r, "name").eq_ignore_ascii_case(name)).map(|r| scoped.get(r, "value").to_string()).unwrap_or_default();
        let set = |name| -> &'static str {
            match name {
                "is_auto_close_on" => "ALTER DATABASE {db} SET AUTO_CLOSE {v} WITH NO_WAIT",
                _ => "",
            }
        };
        let _ = set("");
        let on = |k: &str| bit(&g(k));
        let options = vec![
            Prop::flag("Automatic", "Auto Close", on("is_auto_close_on"), "ALTER DATABASE {db} SET AUTO_CLOSE {v} WITH NO_WAIT"),
            Prop::flag("Automatic", "Auto Create Incremental Statistics", on("is_auto_create_stats_incremental_on"), "ALTER DATABASE {db} SET AUTO_CREATE_STATISTICS ON(INCREMENTAL = {v})"),
            Prop::flag("Automatic", "Auto Create Statistics", on("is_auto_create_stats_on"), "ALTER DATABASE {db} SET AUTO_CREATE_STATISTICS {v} WITH NO_WAIT"),
            Prop::flag("Automatic", "Auto Shrink", on("is_auto_shrink_on"), "ALTER DATABASE {db} SET AUTO_SHRINK {v} WITH NO_WAIT"),
            Prop::flag("Automatic", "Auto Update Statistics", on("is_auto_update_stats_on"), "ALTER DATABASE {db} SET AUTO_UPDATE_STATISTICS {v} WITH NO_WAIT"),
            Prop::flag("Automatic", "Auto Update Statistics Asynchronously", on("is_auto_update_stats_async_on"), "ALTER DATABASE {db} SET AUTO_UPDATE_STATISTICS_ASYNC {v} WITH NO_WAIT"),
            Prop::flag("Cursor", "Close Cursor on Commit Enabled", on("is_cursor_close_on_commit_on"), "ALTER DATABASE {db} SET CURSOR_CLOSE_ON_COMMIT {v} WITH NO_WAIT"),
            Prop::choice("Cursor", "Default Cursor", &[("GLOBAL", "GLOBAL"), ("LOCAL", "LOCAL")], if on("is_local_cursor_default") { "LOCAL" } else { "GLOBAL" }, "ALTER DATABASE {db} SET CURSOR_DEFAULT  {v} WITH NO_WAIT"),
            Prop::choice("Database Scoped Configurations", "Legacy Cardinality Estimation", &[("OFF", "OFF"), ("ON", "ON")], if sc("LEGACY_CARDINALITY_ESTIMATION") == "1" { "ON" } else { "OFF" }, "ALTER DATABASE SCOPED CONFIGURATION SET LEGACY_CARDINALITY_ESTIMATION = {v};"),
            Prop::int("Database Scoped Configurations", "Max DOP", &sc("MAXDOP"), 0, 32767, "ALTER DATABASE SCOPED CONFIGURATION SET MAXDOP = {v};"),
            Prop::choice("Database Scoped Configurations", "Parameter Sniffing", &[("ON", "ON"), ("OFF", "OFF")], if sc("PARAMETER_SNIFFING") == "0" { "OFF" } else { "ON" }, "ALTER DATABASE SCOPED CONFIGURATION SET PARAMETER_SNIFFING = {v};"),
            Prop::choice("Database Scoped Configurations", "Query Optimizer Fixes", &[("OFF", "OFF"), ("ON", "ON")], if sc("QUERY_OPTIMIZER_HOTFIXES") == "1" { "ON" } else { "OFF" }, "ALTER DATABASE SCOPED CONFIGURATION SET QUERY_OPTIMIZER_HOTFIXES = {v};"),
            Prop::flag("FILESTREAM", "FILESTREAM Directory Name", false, ""),
            Prop::flag("Ledger", "Is Ledger Database", on("is_ledger_on"), ""),
            Prop::flag("Miscellaneous", "Accelerated Database Recovery", on("is_accelerated_database_recovery_on"), "ALTER DATABASE {db} SET ACCELERATED_DATABASE_RECOVERY = {v}"),
            Prop::flag("Miscellaneous", "ANSI NULL Default", on("is_ansi_null_default_on"), "ALTER DATABASE {db} SET ANSI_NULL_DEFAULT {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "ANSI NULLS Enabled", on("is_ansi_nulls_on"), "ALTER DATABASE {db} SET ANSI_NULLS {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "ANSI Padding Enabled", on("is_ansi_padding_on"), "ALTER DATABASE {db} SET ANSI_PADDING {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "ANSI Warnings Enabled", on("is_ansi_warnings_on"), "ALTER DATABASE {db} SET ANSI_WARNINGS {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "Arithmetic Abort Enabled", on("is_arithabort_on"), "ALTER DATABASE {db} SET ARITHABORT {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "Concatenate Null Yields Null", on("is_concat_null_yields_null_on"), "ALTER DATABASE {db} SET CONCAT_NULL_YIELDS_NULL {v} WITH NO_WAIT"),
            Prop::ro("Miscellaneous", "Cross-database Ownership Chaining Enabled", tf(on("is_db_chaining_on"))),
            Prop::flag("Miscellaneous", "Date Correlation Optimization Enabled", on("is_date_correlation_on"), "ALTER DATABASE {db} SET DATE_CORRELATION_OPTIMIZATION {v} WITH NO_WAIT"),
            Prop::choice("Miscellaneous", "Delayed Durability", &[("Disabled", "DISABLED"), ("Allowed", "ALLOWED"), ("Forced", "FORCED")], &g("delayed_durability_desc"), "ALTER DATABASE {db} SET DELAYED_DURABILITY = {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "Is Read Committed Snapshot On", on("is_read_committed_snapshot_on"), "ALTER DATABASE {db} SET READ_COMMITTED_SNAPSHOT {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "Numeric Round-Abort", on("is_numeric_roundabort_on"), "ALTER DATABASE {db} SET NUMERIC_ROUNDABORT {v} WITH NO_WAIT"),
            Prop::choice("Miscellaneous", "Parameterization", &[("Simple", "SIMPLE"), ("Forced", "FORCED")], if on("is_parameterization_forced") { "FORCED" } else { "SIMPLE" }, "ALTER DATABASE {db} SET PARAMETERIZATION {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "Quoted Identifiers Enabled", on("is_quoted_identifier_on"), "ALTER DATABASE {db} SET QUOTED_IDENTIFIER {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "Recursive Triggers Enabled", on("is_recursive_triggers_on"), "ALTER DATABASE {db} SET RECURSIVE_TRIGGERS {v} WITH NO_WAIT"),
            Prop::flag("Miscellaneous", "Trustworthy", on("is_trustworthy_on"), "ALTER DATABASE {db} SET TRUSTWORTHY {v}"),
            Prop::ro("Miscellaneous", "VarDecimal Storage Format Enabled", "True"),
            Prop::choice("Recovery", "Page Verify", &[("CHECKSUM", "CHECKSUM"), ("TORN_PAGE_DETECTION", "TORN_PAGE_DETECTION"), ("NONE", "NONE")], &g("page_verify_option_desc"), "ALTER DATABASE {db} SET PAGE_VERIFY {v}  WITH NO_WAIT"),
            Prop::int("Recovery", "Target Recovery Time (Seconds)", &g("target_recovery_time_in_seconds"), 0, i32::MAX as i64, "ALTER DATABASE {db} SET TARGET_RECOVERY_TIME = {v} SECONDS WITH NO_WAIT"),
            Prop::flag_as("Service Broker", "Broker Enabled", on("is_broker_enabled"), "ALTER DATABASE {db} SET {v} WITH NO_WAIT", ("ENABLE_BROKER", "DISABLE_BROKER")),
            Prop::flag("Service Broker", "Honor Broker Priority", on("is_honor_broker_priority_on"), "ALTER DATABASE {db} SET HONOR_BROKER_PRIORITY {v}"),
            Prop::ro("Service Broker", "Service Broker Identifier", g("service_broker_guid")),
            Prop::flag_as("State", "Database Read-Only", on("is_read_only"), "ALTER DATABASE {db} SET {v} WITH NO_WAIT", ("READ_ONLY", "READ_WRITE")),
            Prop::ro("State", "Database State", if g("state_desc") == "ONLINE" { "NORMAL".to_string() } else { g("state_desc") }),
            Prop::flag("State", "Encryption Enabled", on("is_encrypted"), "ALTER DATABASE {db} SET ENCRYPTION {v}"),
            Prop::choice("State", "Restrict Access", &[("MULTI_USER", "MULTI_USER"), ("SINGLE_USER", "SINGLE_USER"), ("RESTRICTED_USER", "RESTRICTED_USER")], &g("user_access_desc"), "ALTER DATABASE {db} SET {v}"),
        ]
        .into_iter()
        .filter(|p| !(p.name == "FILESTREAM Directory Name"))
        .collect();
        let ct_on = !ct.rows.is_empty();
        let units = ct.get(0, "retention_period_units_desc");
        let ct_props = vec![
            Prop::flag("", "Change Tracking", ct_on, ""),
            Prop::int("", "Retention Period", if ct_on { ct.get(0, "retention_period") } else { "2" }, 1, i32::MAX as i64, ""),
            Prop::choice("", "Retention Period Units", &[("Minutes", "MINUTES"), ("Hours", "HOURS"), ("Days", "DAYS")], if ct_on { units } else { "DAYS" }, ""),
            Prop::flag("", "Auto Cleanup", !ct_on || bit(ct.get(0, "auto_cleanup")), ""),
        ];
        let q = |k: &str| qs.get(0, k).to_string();
        let mode = |v: String| match v.as_str() {
            "READ_WRITE" => "Read Write".to_string(),
            "READ_ONLY" => "Read Only".to_string(),
            "OFF" => "Off".to_string(),
            other => other.to_string(),
        };
        let qs_props = vec![
            Prop::ro("General", "Operation Mode (Actual)", mode(q("actual_state_desc"))),
            Prop::choice("General", "Operation Mode (Requested)", &[("Off", "OFF"), ("Read Only", "ON (OPERATION_MODE = READ_ONLY)"), ("Read Write", "ON (OPERATION_MODE = READ_WRITE)")], &mode(q("desired_state_desc")), "ALTER DATABASE {db} SET QUERY_STORE = {v}"),
            Prop::int("Monitoring", "Data Flush Interval (Minutes)", &(q("flush_interval_seconds").parse::<i64>().unwrap_or(900) / 60).to_string(), 1, i32::MAX as i64, "ALTER DATABASE {db} SET QUERY_STORE (DATA_FLUSH_INTERVAL_SECONDS = {v*60})"),
            Prop::choice("Monitoring", "Statistics Collection Interval", &[("1 Minute", "1"), ("5 Minutes", "5"), ("10 Minutes", "10"), ("15 Minutes", "15"), ("30 Minutes", "30"), ("1 Hour", "60"), ("1 Day", "1440")], &q("interval_length_minutes"), "ALTER DATABASE {db} SET QUERY_STORE (INTERVAL_LENGTH_MINUTES = {v})"),
            Prop::int("Query Store Retention", "Max Plans Per Query", &q("max_plans_per_query"), 1, i32::MAX as i64, "ALTER DATABASE {db} SET QUERY_STORE (MAX_PLANS_PER_QUERY = {v})"),
            Prop::int("Query Store Retention", "Max Size (MB)", &q("max_storage_size_mb"), 1, i32::MAX as i64, "ALTER DATABASE {db} SET QUERY_STORE (MAX_STORAGE_SIZE_MB = {v})"),
            Prop::choice("Query Store Retention", "Query Store Capture Mode", &[("All", "ALL"), ("Auto", "AUTO"), ("None", "NONE"), ("Custom", "CUSTOM")], &q("query_capture_mode_desc"), "ALTER DATABASE {db} SET QUERY_STORE (QUERY_CAPTURE_MODE = {v})"),
            Prop::choice("Query Store Retention", "Size Based Cleanup Mode", &[("Off", "OFF"), ("Auto", "AUTO")], &q("size_based_cleanup_mode_desc"), "ALTER DATABASE {db} SET QUERY_STORE (SIZE_BASED_CLEANUP_MODE = {v})"),
            Prop::int("Query Store Retention", "Stale Query Threshold (Days)", &q("stale_query_threshold_days"), 0, i32::MAX as i64, "ALTER DATABASE {db} SET QUERY_STORE (CLEANUP_POLICY = (STALE_QUERY_THRESHOLD_DAYS = {v}))"),
            Prop::choice("Wait Statistics Capture Mode", "Wait Statistics Capture Mode", &[("On", "ON"), ("Off", "OFF")], &q("wait_stats_capture_mode_desc"), "ALTER DATABASE {db} SET QUERY_STORE (WAIT_STATS_CAPTURE_MODE = {v})"),
            Prop::ro("Current Disk Usage", "Query Store Used (MB)", q("current_storage_size_mb")),
        ];
        let filegroups = (0..fg.rows.len())
            .map(|r| Filegroup {
                name: fg.get(r, "name").into(),
                files: fg.get(r, "files").into(),
                read_only: bit(fg.get(r, "ro")),
                original_ro: bit(fg.get(r, "ro")),
                default: bit(fg.get(r, "is_default")),
                original_default: bit(fg.get(r, "is_default")),
                new: false,
                kind: fg.get(r, "type").into(),
            })
            .collect();
        let sep = if files.iter().any(|f| f.path.contains('\\')) { "\\" } else { "/" };
        Ok(Self {
            db: db.to_string(),
            owner: g("owner_name"),
            original_owner: g("owner_name"),
            logins,
            general,
            files,
            filegroups,
            options_head,
            options,
            ct: ct_props,
            qs: qs_props,
            perms,
            ext: ExtProps::parse(&ext),
            collation: g("collation_name"),
            sel: 0,
            sep,
        })
    }

    fn fg_names(&self) -> Vec<String> {
        self.filegroups.iter().filter(|g| g.kind == "FG").map(|g| g.name.clone()).collect()
    }
}

impl TaskForm for DbForm {
    fn fetched(&mut self, n: u32, r: Result<Vec<crate::db::Table>, String>, _out: &mut Out) {
        if n == props::EFFECTIVE {
            self.perms.fetched(r);
        }
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["General", "Files", "Filegroups", "Options", "Change Tracking", "Permissions", "Extended Properties", "Query Store"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, page: usize, out: &mut Out) {
        match page {
            0 => props::grid_ui(ui, "db_general", &mut self.general, &mut self.sel),
            1 => {
                egui::Grid::new("db_files_head").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label("Database name:");
                    ui.add_enabled(false, egui::TextEdit::singleline(&mut self.db.clone()).desired_width(360.0));
                    ui.end_row();
                    ui.label("Owner:");
                    owner_combo(ui, "db_owner", &mut self.owner, &self.logins);
                    ui.end_row();
                });
                ui.add_enabled(false, egui::Checkbox::new(&mut true, "Use full-text indexing"));
                ui.add_space(4.0);
                ui.label("Database files:");
                let fgs = self.fg_names();
                files_grid(ui, &mut self.files, &fgs);
                ui.horizontal(|ui| {
                    if ui.button("Add").clicked() {
                        let path = self.files.first().map(|f| f.path.clone()).unwrap_or_default();
                        let n = self.files.len();
                        self.files.push(DbFile {
                            name: format!("{}_{n}", self.db),
                            original_name: None,
                            log: false,
                            filegroup: "PRIMARY".into(),
                            size: 8,
                            original_size: 0,
                            growth: 64,
                            percent: false,
                            max: 0,
                            original_growth: (0, false, 0),
                            path,
                            file_name: format!("{}_{n}.ndf", self.db),
                            remove: false,
                            edit_growth: false,
                        });
                    }
                    if ui.button("Remove").on_hover_text("Removes the last added or secondary file").clicked()
                        && let Some(f) = self.files.iter_mut().rev().find(|f| !f.remove && f.filegroup != "PRIMARY" || f.original_name.is_none() && !f.remove)
                    {
                        f.remove = true;
                    }
                });
            }
            2 => {
                ui.label("Rows");
                egui::Grid::new("db_fgs").num_columns(4).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                    for h in ["Name", "Files", "Read-Only", "Default"] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    let n = self.filegroups.len();
                    for i in 0..n {
                        if self.filegroups[i].kind != "FG" {
                            continue;
                        }
                        let new = self.filegroups[i].new;
                        ui.add_enabled(new, egui::TextEdit::singleline(&mut self.filegroups[i].name).desired_width(200.0));
                        ui.label(&self.filegroups[i].files);
                        ui.checkbox(&mut self.filegroups[i].read_only, "");
                        let mut d = self.filegroups[i].default;
                        if ui.checkbox(&mut d, "").changed() && d {
                            for g in &mut self.filegroups {
                                g.default = false;
                            }
                            self.filegroups[i].default = true;
                        }
                        ui.end_row();
                    }
                });
                if ui.button("Add Filegroup").clicked() {
                    self.filegroups.push(Filegroup {
                        name: format!("FileGroup{}", self.filegroups.len()),
                        files: "0".into(),
                        read_only: false,
                        original_ro: false,
                        default: false,
                        original_default: false,
                        new: true,
                        kind: "FG".into(),
                    });
                }
            }
            3 => {
                props::form_ui(ui, "db_opt_head", &mut self.options_head);
                ui.add_space(6.0);
                ui.label("Other options:");
                props::grid_ui(ui, "db_options", &mut self.options, &mut self.sel);
            }
            4 => props::grid_ui(ui, "db_ct", &mut self.ct, &mut self.sel),
            5 => {
                self.perms.ui(ui, &mut out.fetch);
                if std::mem::take(&mut self.perms.open_parent) {
                    out.open = Some(crate::tasks::Open::ServerPerms);
                }
            }
            6 => self.ext.ui(ui, &self.db, &self.collation),
            _ => props::grid_ui(ui, "db_qs", &mut self.qs, &mut self.sel),
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let db = qi(&self.db);
        let master = |sql: String| SStep { db: None, sql };
        let mut out = Vec::new();
        if self.owner != self.original_owner && !self.owner.is_empty() {
            out.push(master(format!("ALTER AUTHORIZATION ON DATABASE::{db} TO {}", qi(&self.owner))));
        }
        for g in &self.filegroups {
            if g.new && !g.name.trim().is_empty() {
                out.push(master(format!("ALTER DATABASE {db} ADD FILEGROUP {}", qi(g.name.trim()))));
            }
        }
        for f in &self.files {
            match (&f.original_name, f.remove) {
                (Some(n), true) => out.push(master(format!("ALTER DATABASE {db}  REMOVE FILE {}", qi(n)))),
                (None, true) => {}
                (None, false) => {
                    if f.name.trim().is_empty() || f.file_name.trim().is_empty() {
                        return Err("Every new file needs a logical name and a file name.".into());
                    }
                    let target = if f.log { "ADD LOG FILE".to_string() } else { "ADD FILE".to_string() };
                    let to = if f.log { String::new() } else { format!(" TO FILEGROUP {}", qi(&f.filegroup)) };
                    out.push(master(format!("ALTER DATABASE {db} {target} {}{to}", f.spec(self.sep))));
                }
                (Some(n), false) => {
                    let mut parts = Vec::new();
                    if f.size != f.original_size {
                        parts.push(format!("SIZE = {}KB", f.size as u64 * 1024));
                    }
                    if (f.growth, f.percent, f.max) != f.original_growth {
                        parts.push(if f.percent { format!("FILEGROWTH = {}%", f.growth) } else { format!("FILEGROWTH = {}KB", f.growth as u64 * 1024) });
                        parts.push(if f.max == 0 { "MAXSIZE = UNLIMITED".into() } else { format!("MAXSIZE = {}KB", f.max as u64 * 1024) });
                    }
                    if !parts.is_empty() {
                        out.push(master(format!("ALTER DATABASE {db} MODIFY FILE ( NAME = {}, {} )", lit(n), parts.join(", "))));
                    }
                }
            }
        }
        for g in &self.filegroups {
            if !g.new && g.read_only != g.original_ro {
                out.push(master(format!("ALTER DATABASE {db} MODIFY FILEGROUP {} {}", qi(&g.name), if g.read_only { "READONLY" } else { "READWRITE" })));
            }
            if g.default && !g.original_default {
                out.push(SStep {
                    db: Some(self.db.clone()),
                    sql: format!(
                        "IF NOT EXISTS (SELECT name FROM sys.filegroups WHERE is_default=1 AND name = {}) ALTER DATABASE {db} MODIFY FILEGROUP {} DEFAULT",
                        lit(&g.name),
                        qi(&g.name)
                    ),
                });
            }
        }
        out.extend(props::changes(&self.options_head, Some(&self.db)));
        out.extend(props::changes(&self.options, Some(&self.db)));
        // Change Tracking is one statement built from its four rows.
        if self.ct.iter().any(|p| p.changed()) {
            let enabled = self.ct[0].value == "True";
            let was = self.ct[0].original == "True";
            let opts = format!("(CHANGE_RETENTION = {} {}, AUTO_CLEANUP = {})", self.ct[1].value, self.ct[2].sql_value(), self.ct[3].sql_value());
            let sql = match (was, enabled) {
                (_, false) => format!("ALTER DATABASE {db} SET CHANGE_TRACKING = OFF"),
                (false, true) => format!("ALTER DATABASE {db} SET CHANGE_TRACKING = ON {opts}"),
                (true, true) => format!("ALTER DATABASE {db} SET CHANGE_TRACKING {opts}"),
            };
            out.push(master(sql));
        }
        out.extend(self.perms.steps());
        out.extend(self.ext.steps(&self.db));
        let mut qs = props::changes(&self.qs, Some(&self.db));
        // Turning the store on comes before its settings.
        qs.sort_by_key(|s| !s.sql.contains("SET QUERY_STORE = "));
        out.extend(qs);
        Ok(out)
    }

    fn done(&self) -> String {
        format!("Database '{}' was changed.", self.db)
    }

    fn refresh(&self) -> Vec<Kind> {
        vec![Kind::DatabasesFolder]
    }
}

fn owner_combo(ui: &mut egui::Ui, id: &str, owner: &mut String, logins: &[String]) {
    let shown = if owner.is_empty() { "<default>".to_string() } else { owner.clone() };
    egui::ComboBox::from_id_salt(id).width(360.0).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(owner, String::new(), "<default>");
        for l in logins {
            ui.selectable_value(owner, l.clone(), l);
        }
    });
}

// ----- New Database ---------------------------------------------------------------

pub fn new_db_load_sql() -> String {
    "SELECT d.*, CAST(SERVERPROPERTY('InstanceDefaultDataPath') AS nvarchar(4000)) AS data_path, CAST(SERVERPROPERTY('InstanceDefaultLogPath') AS nvarchar(4000)) AS log_path, \
     CAST(SERVERPROPERTY('Collation') AS nvarchar(200)) AS server_collation FROM sys.databases d WHERE d.name = N'model';\n\
     SELECT f.name, f.type_desc, f.size, f.max_size, f.growth, CAST(f.is_percent_growth AS int) AS is_percent_growth FROM sys.master_files f WHERE f.database_id = DB_ID(N'model') ORDER BY f.type, f.file_id;\n\
     SELECT name FROM sys.fn_helpcollations() ORDER BY name;\n\
     SELECT name FROM sys.server_principals WHERE type IN ('S','U','G') AND name NOT LIKE '##%' ORDER BY name;"
        .into()
}

pub struct NewDbForm {
    name: String,
    owner: String,
    logins: Vec<String>,
    files: Vec<DbFile>,
    collation: Prop,
    head: Vec<Prop>,
    options: Vec<Prop>,
    filegroups: Vec<String>,
    data_path: String,
    sep: &'static str,
    sel: usize,
    new_fg: String,
}

impl NewDbForm {
    pub fn parse(tables: &[Table]) -> Self {
        let m = t(tables, 0);
        let g = |k: &str| m.get(0, k).to_string();
        let model_files = t(tables, 1);
        let data_path = g("data_path").trim_end_matches(['/', '\\']).to_string();
        let log_path = g("log_path").trim_end_matches(['/', '\\']).to_string();
        let sep = if data_path.contains('\\') { "\\" } else { "/" };
        let mut files = Vec::new();
        for r in 0..model_files.rows.len() {
            let mut f = DbFile::from_row(&model_files, r);
            f.original_name = None;
            f.original_size = 0;
            f.filegroup = if f.log { "Not Applicable".into() } else { "PRIMARY".into() };
            f.path = if f.log { log_path.clone() } else { data_path.clone() };
            files.push(f);
        }
        if files.is_empty() {
            for log in [false, true] {
                files.push(DbFile {
                    name: String::new(),
                    original_name: None,
                    log,
                    filegroup: if log { "Not Applicable".into() } else { "PRIMARY".into() },
                    size: 8,
                    original_size: 0,
                    growth: 64,
                    percent: false,
                    max: 0,
                    original_growth: (0, false, 0),
                    path: if log { log_path.clone() } else { data_path.clone() },
                    file_name: String::new(),
                    remove: false,
                    edit_growth: false,
                });
            }
        }
        let coll_t = t(tables, 2);
        let mut coll: Vec<(String, String)> = vec![("<server default>".into(), String::new())];
        coll.extend((0..coll_t.rows.len()).map(|r| (coll_t.get(r, "name").to_string(), coll_t.get(r, "name").to_string())));
        let coll_ref: Vec<(&str, &str)> = coll.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let on = |k: &str| bit(&g(k));
        let logins_t = t(tables, 3);
        let mut form = Self {
            name: String::new(),
            owner: String::new(),
            logins: (0..logins_t.rows.len()).map(|r| logins_t.get(r, "name").to_string()).collect(),
            files,
            collation: Prop::choice("", "Collation", &coll_ref, "<server default>", " COLLATE {v}"),
            head: vec![
                Prop::choice("", "Recovery model", RECOVERY, &g("recovery_model_desc"), "ALTER DATABASE {db} SET RECOVERY {v}"),
                Prop::choice("", "Compatibility level", COMPAT, &g("compatibility_level"), "ALTER DATABASE {db} SET COMPATIBILITY_LEVEL = {v}"),
                Prop::choice("", "Containment type", &[("None", "NONE"), ("Partial", "PARTIAL")], "NONE", ""),
            ],
            options: vec![
                Prop::flag("Automatic", "Auto Close", on("is_auto_close_on"), "ALTER DATABASE {db} SET AUTO_CLOSE {v}"),
                Prop::flag("Automatic", "Auto Create Statistics", on("is_auto_create_stats_on"), "ALTER DATABASE {db} SET AUTO_CREATE_STATISTICS {v}"),
                Prop::flag("Automatic", "Auto Shrink", on("is_auto_shrink_on"), "ALTER DATABASE {db} SET AUTO_SHRINK {v}"),
                Prop::flag("Automatic", "Auto Update Statistics", on("is_auto_update_stats_on"), "ALTER DATABASE {db} SET AUTO_UPDATE_STATISTICS {v}"),
                Prop::flag("Automatic", "Auto Update Statistics Asynchronously", on("is_auto_update_stats_async_on"), "ALTER DATABASE {db} SET AUTO_UPDATE_STATISTICS_ASYNC {v}"),
                Prop::flag("Miscellaneous", "ANSI NULL Default", on("is_ansi_null_default_on"), "ALTER DATABASE {db} SET ANSI_NULL_DEFAULT {v}"),
                Prop::flag("Miscellaneous", "ANSI NULLS Enabled", on("is_ansi_nulls_on"), "ALTER DATABASE {db} SET ANSI_NULLS {v}"),
                Prop::flag("Miscellaneous", "ANSI Padding Enabled", on("is_ansi_padding_on"), "ALTER DATABASE {db} SET ANSI_PADDING {v}"),
                Prop::flag("Miscellaneous", "ANSI Warnings Enabled", on("is_ansi_warnings_on"), "ALTER DATABASE {db} SET ANSI_WARNINGS {v}"),
                Prop::flag("Miscellaneous", "Arithmetic Abort Enabled", on("is_arithabort_on"), "ALTER DATABASE {db} SET ARITHABORT {v}"),
                Prop::flag("Miscellaneous", "Concatenate Null Yields Null", on("is_concat_null_yields_null_on"), "ALTER DATABASE {db} SET CONCAT_NULL_YIELDS_NULL {v}"),
                Prop::flag("Miscellaneous", "Is Read Committed Snapshot On", on("is_read_committed_snapshot_on"), "ALTER DATABASE {db} SET READ_COMMITTED_SNAPSHOT {v}"),
                Prop::flag("Miscellaneous", "Quoted Identifiers Enabled", on("is_quoted_identifier_on"), "ALTER DATABASE {db} SET QUOTED_IDENTIFIER {v}"),
                Prop::flag("Miscellaneous", "Recursive Triggers Enabled", on("is_recursive_triggers_on"), "ALTER DATABASE {db} SET RECURSIVE_TRIGGERS {v}"),
                Prop::choice("Recovery", "Page Verify", &[("CHECKSUM", "CHECKSUM"), ("TORN_PAGE_DETECTION", "TORN_PAGE_DETECTION"), ("NONE", "NONE")], &g("page_verify_option_desc"), "ALTER DATABASE {db} SET PAGE_VERIFY {v}  "),
                Prop::int("Recovery", "Target Recovery Time (Seconds)", &g("target_recovery_time_in_seconds"), 0, i32::MAX as i64, "ALTER DATABASE {db} SET TARGET_RECOVERY_TIME = {v} SECONDS"),
                Prop::flag_as("State", "Database Read-Only", false, "ALTER DATABASE {db} SET {v}", ("READ_ONLY", "READ_WRITE")),
                Prop::choice("State", "Restrict Access", &[("MULTI_USER", "MULTI_USER"), ("SINGLE_USER", "SINGLE_USER"), ("RESTRICTED_USER", "RESTRICTED_USER")], "MULTI_USER", "ALTER DATABASE {db} SET {v}"),
            ],
            filegroups: vec!["PRIMARY".into()],
            data_path,
            sep,
            sel: 0,
            new_fg: String::new(),
        };
        form.name_files();
        form
    }

    /// SSMS names the files after the database as you type: `db`, `db_log`, `db_1`...
    /// With no name yet the names stay blank.
    fn name_files(&mut self) {
        if self.name.is_empty() {
            for f in &mut self.files {
                f.name.clear();
                f.file_name.clear();
            }
            return;
        }
        let mut rows = 0;
        for f in &mut self.files {
            if f.log {
                f.name = format!("{}_log", self.name);
                f.file_name = format!("{}_log.ldf", self.name);
            } else {
                f.name = if rows == 0 { self.name.clone() } else { format!("{}_{rows}", self.name) };
                f.file_name = if rows == 0 { format!("{}.mdf", self.name) } else { format!("{}_{rows}.ndf", self.name) };
                rows += 1;
            }
        }
    }
}

impl TaskForm for NewDbForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General", "Options", "Filegroups"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, page: usize, _out: &mut Out) {
        match page {
            0 => {
                egui::Grid::new("newdb_head").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label("Database name:");
                    if ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(360.0)).changed() {
                        self.name_files();
                    }
                    ui.end_row();
                    ui.label("Owner:");
                    owner_combo(ui, "newdb_owner", &mut self.owner, &self.logins);
                    ui.end_row();
                });
                ui.add_enabled(false, egui::Checkbox::new(&mut true, "Use full-text indexing"));
                ui.add_space(4.0);
                ui.label("Database files:");
                files_grid(ui, &mut self.files, &self.filegroups);
                ui.horizontal(|ui| {
                    if ui.button("Add").clicked() {
                        let n = self.files.iter().filter(|f| !f.log).count();
                        self.files.push(DbFile {
                            name: format!("{}_{n}", self.name),
                            original_name: None,
                            log: false,
                            filegroup: "PRIMARY".into(),
                            size: 8,
                            original_size: 0,
                            growth: 64,
                            percent: false,
                            max: 0,
                            original_growth: (0, false, 0),
                            path: self.data_path.clone(),
                            file_name: format!("{}_{n}.ndf", self.name),
                            remove: false,
                            edit_growth: false,
                        });
                    }
                    if ui.add_enabled(self.files.len() > 2, egui::Button::new("Remove")).clicked() {
                        self.files.pop();
                    }
                });
            }
            1 => {
                let mut one = [self.collation.clone()];
                props::form_ui(ui, "newdb_coll", &mut one);
                self.collation = one[0].clone();
                props::form_ui(ui, "newdb_head2", &mut self.head);
                ui.add_space(6.0);
                ui.label("Other options:");
                props::grid_ui(ui, "newdb_opts", &mut self.options, &mut self.sel);
            }
            _ => {
                ui.label("Rows");
                egui::Grid::new("newdb_fgs").num_columns(2).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                    ui.strong("Name");
                    ui.strong("Files");
                    ui.end_row();
                    for g in &self.filegroups {
                        ui.label(g);
                        ui.label(self.files.iter().filter(|f| !f.log && f.filegroup == *g).count().to_string());
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_fg).desired_width(200.0).hint_text("Filegroup name"));
                    if ui.add_enabled(!self.new_fg.trim().is_empty(), egui::Button::new("Add Filegroup")).clicked() {
                        self.filegroups.push(self.new_fg.trim().to_string());
                        self.new_fg.clear();
                    }
                });
            }
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Enter a database name.".into());
        }
        let db = qi(name);
        let containment = self.head.get(2).map(|p| p.sql_value()).unwrap_or_else(|| "NONE".into());
        let mut groups: Vec<String> = Vec::new();
        for f in self.files.iter().filter(|f| !f.log) {
            if !groups.contains(&f.filegroup) {
                groups.push(f.filegroup.clone());
            }
        }
        let mut parts = Vec::new();
        for g in &groups {
            let specs: Vec<String> = self.files.iter().filter(|f| !f.log && f.filegroup == *g).map(|f| f.spec(self.sep)).collect();
            let head = if g == "PRIMARY" { " ON  PRIMARY \n".to_string() } else { format!(" FILEGROUP {} \n", qi(g)) };
            parts.push(format!("{head}{}", specs.join(",\n")));
        }
        let logs: Vec<String> = self.files.iter().filter(|f| f.log).map(|f| f.spec(self.sep)).collect();
        let collate = if self.collation.sql_value().is_empty() { String::new() } else { format!("\n COLLATE {}", self.collation.sql_value()) };
        let mut out = vec![SStep {
            db: None,
            sql: format!("CREATE DATABASE {db}\n CONTAINMENT = {containment}\n{}\n LOG ON \n{}{collate}\n WITH LEDGER = OFF", parts.join(", \n"), logs.join(",\n")),
        }];
        // Options differ from model only where the user changed them; SSMS writes them all, we write the changes.
        let mut head = self.head.clone();
        let mut opts = self.options.clone();
        for p in head.iter_mut().chain(opts.iter_mut()) {
            if p.sql.is_empty() {
                p.original = p.value.clone();
            }
        }
        out.extend(props::changes(&head, Some(name)));
        out.extend(props::changes(&opts, Some(name)));
        if !self.owner.is_empty() {
            out.push(SStep { db: None, sql: format!("ALTER AUTHORIZATION ON DATABASE::{db} TO {}", qi(&self.owner)) });
        }
        out.push(SStep {
            db: Some(name.to_string()),
            sql: format!("IF NOT EXISTS (SELECT name FROM sys.filegroups WHERE is_default=1 AND name = N'PRIMARY') ALTER DATABASE {db} MODIFY FILEGROUP [PRIMARY] DEFAULT"),
        });
        Ok(out)
    }

    fn done(&self) -> String {
        format!("Database '{}' was created.", self.name.trim())
    }

    fn refresh(&self) -> Vec<Kind> {
        vec![Kind::DatabasesFolder]
    }
}

// ----- Server Properties ------------------------------------------------------------------

pub fn server_load_sql() -> String {
    format!(
        "SELECT name, CAST(value AS bigint) AS value, CAST(value_in_use AS bigint) AS value_in_use FROM sys.configurations;\n\
         SELECT CAST(SERVERPROPERTY('ServerName') AS nvarchar(256)) AS name, CAST(SERVERPROPERTY('Edition') AS nvarchar(256)) AS edition, \
         CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(64)) AS version, CAST(SERVERPROPERTY('ProductLevel') AS nvarchar(64)) AS level, \
         CAST(SERVERPROPERTY('Collation') AS nvarchar(256)) AS collation, CAST(SERVERPROPERTY('IsClustered') AS int) AS is_clustered, \
         CAST(SERVERPROPERTY('IsHadrEnabled') AS int) AS hadr, CAST(SERVERPROPERTY('IsXTPSupported') AS int) AS xtp, \
         CAST(SERVERPROPERTY('IsIntegratedSecurityOnly') AS int) AS windows_only, CAST(SERVERPROPERTY('InstanceDefaultDataPath') AS nvarchar(4000)) AS data_path, \
         CAST(SERVERPROPERTY('InstanceDefaultLogPath') AS nvarchar(4000)) AS log_path, CAST(SERVERPROPERTY('InstanceDefaultBackupPath') AS nvarchar(4000)) AS backup_path, \
         @@LANGUAGE AS language, si.cpu_count, si.physical_memory_kb / 1024 AS memory_mb, \
         h.host_platform, h.host_distribution, h.host_release \
         FROM sys.dm_os_sys_info si CROSS JOIN sys.dm_os_host_info h;\n\
         SELECT CAST(SERVERPROPERTY('ResourceVersion') AS nvarchar(64)) AS root;\n\
         {}",
        PermGrid::load_sql(None)
    )
}

pub struct ServerForm {
    general: Vec<Prop>,
    memory: Vec<Prop>,
    processors: Vec<Prop>,
    security: Vec<Prop>,
    connections: Vec<Prop>,
    db_settings: Vec<Prop>,
    advanced: Vec<Prop>,
    perms: PermGrid,
    sel: usize,
}

impl ServerForm {
    pub fn parse(server_name: &str, tables: &[Table]) -> Result<Self, String> {
        let c = t(tables, 0);
        let i = t(tables, 1);
        let cfg = |name: &str| (0..c.rows.len()).find(|&r| c.get(r, "name") == name).map(|r| c.get(r, "value").to_string()).unwrap_or_default();
        let g = |k: &str| i.get(0, k).to_string();
        let yn = |k: &str| tf(bit(&g(k)));
        let general = vec![
            Prop::ro("Product", "Name", g("name")),
            Prop::ro("Product", "Product", format!("Microsoft SQL Server {}", g("edition"))),
            Prop::ro("Product", "Operating System", format!("{} {}", g("host_distribution"), g("host_release")).trim().to_string()),
            Prop::ro("Product", "Platform", g("host_platform")),
            Prop::ro("Product", "Version", g("version")),
            Prop::ro("Product", "Language", g("language")),
            Prop::ro("Product", "Memory", format!("{} MB", g("memory_mb"))),
            Prop::ro("Product", "Processors", g("cpu_count")),
            Prop::ro("Product", "Root Directory", g("data_path")),
            Prop::ro("Product", "Server Collation", g("collation")),
            Prop::ro("Product", "Is Clustered", yn("is_clustered")),
            Prop::ro("Product", "Is HADR Enabled", yn("hadr")),
            Prop::ro("Product", "Is XTP Supported", yn("xtp")),
        ];
        let cfg_sql = |name: &'static str| -> &'static str {
            match name {
                "min server memory (MB)" => "EXEC sys.sp_configure N'min server memory (MB)', N'{v}'",
                "max server memory (MB)" => "EXEC sys.sp_configure N'max server memory (MB)', N'{v}'",
                "index create memory (KB)" => "EXEC sys.sp_configure N'index create memory (KB)', N'{v}'",
                "min memory per query (KB)" => "EXEC sys.sp_configure N'min memory per query (KB)', N'{v}'",
                "max worker threads" => "EXEC sys.sp_configure N'max worker threads', N'{v}'",
                "priority boost" => "EXEC sys.sp_configure N'priority boost', N'{v}'",
                "lightweight pooling" => "EXEC sys.sp_configure N'lightweight pooling', N'{v}'",
                "common criteria compliance enabled" => "EXEC sys.sp_configure N'common criteria compliance enabled', N'{v}'",
                "c2 audit mode" => "EXEC sys.sp_configure N'c2 audit mode', N'{v}'",
                "cross db ownership chaining" => "EXEC sys.sp_configure N'cross db ownership chaining', N'{v}'",
                "user connections" => "EXEC sys.sp_configure N'user connections', N'{v}'",
                "query governor cost limit" => "EXEC sys.sp_configure N'query governor cost limit', N'{v}'",
                "user options" => "EXEC sys.sp_configure N'user options', N'{v}'",
                "remote access" => "EXEC sys.sp_configure N'remote access', N'{v}'",
                "remote query timeout (s)" => "EXEC sys.sp_configure N'remote query timeout (s)', N'{v}'",
                "remote proc trans" => "EXEC sys.sp_configure N'remote proc trans', N'{v}'",
                "fill factor (%)" => "EXEC sys.sp_configure N'fill factor (%)', N'{v}'",
                "media retention" => "EXEC sys.sp_configure N'media retention', N'{v}'",
                "backup compression default" => "EXEC sys.sp_configure N'backup compression default', N'{v}'",
                "backup checksum default" => "EXEC sys.sp_configure N'backup checksum default', N'{v}'",
                "recovery interval (min)" => "EXEC sys.sp_configure N'recovery interval (min)', N'{v}'",
                "contained database authentication" => "EXEC sys.sp_configure N'contained database authentication', N'{v}'",
                "filestream access level" => "EXEC sys.sp_configure N'filestream access level', N'{v}'",
                "nested triggers" => "EXEC sys.sp_configure N'nested triggers', N'{v}'",
                "blocked process threshold (s)" => "EXEC sys.sp_configure N'blocked process threshold (s)', N'{v}'",
                "cursor threshold" => "EXEC sys.sp_configure N'cursor threshold', N'{v}'",
                "default full-text language" => "EXEC sys.sp_configure N'default full-text language', N'{v}'",
                "default language" => "EXEC sys.sp_configure N'default language', N'{v}'",
                "max text repl size (B)" => "EXEC sys.sp_configure N'max text repl size (B)', N'{v}'",
                "optimize for ad hoc workloads" => "EXEC sys.sp_configure N'optimize for ad hoc workloads', N'{v}'",
                "scan for startup procs" => "EXEC sys.sp_configure N'scan for startup procs', N'{v}'",
                "two digit year cutoff" => "EXEC sys.sp_configure N'two digit year cutoff', N'{v}'",
                "network packet size (B)" => "EXEC sys.sp_configure N'network packet size (B)', N'{v}'",
                "remote login timeout (s)" => "EXEC sys.sp_configure N'remote login timeout (s)', N'{v}'",
                "cost threshold for parallelism" => "EXEC sys.sp_configure N'cost threshold for parallelism', N'{v}'",
                "locks" => "EXEC sys.sp_configure N'locks', N'{v}'",
                "max degree of parallelism" => "EXEC sys.sp_configure N'max degree of parallelism', N'{v}'",
                "query wait (s)" => "EXEC sys.sp_configure N'query wait (s)', N'{v}'",
                _ => "",
            }
        };
        let num = |cat: &'static str, label: &'static str, name: &'static str, min: i64, max: i64| Prop::int(cat, label, &cfg(name), min, max, cfg_sql(name));
        let flag = |cat: &'static str, label: &'static str, name: &'static str| Prop::flag_as(cat, label, cfg(name) == "1", cfg_sql(name), ("1", "0"));
        let memory = vec![
            num("Server memory options", "Minimum server memory (in MB)", "min server memory (MB)", 0, i32::MAX as i64),
            num("Server memory options", "Maximum server memory (in MB)", "max server memory (MB)", 128, i32::MAX as i64),
            num("Other memory options", "Index creation memory (in KB, 0 = dynamic memory)", "index create memory (KB)", 0, i32::MAX as i64),
            num("Other memory options", "Minimum memory per query (in KB)", "min memory per query (KB)", 512, i32::MAX as i64),
        ];
        let processors = vec![
            Prop::ro("Processor affinity", "Automatically set processor affinity mask for all processors", "True"),
            Prop::ro("Processor affinity", "Automatically set I/O affinity mask for all processors", "True"),
            num("Threads", "Maximum worker threads", "max worker threads", 0, 65535),
            flag("Threads", "Boost SQL Server priority", "priority boost"),
            flag("Threads", "Use Windows fibers (lightweight pooling)", "lightweight pooling"),
        ];
        let windows_only = bit(&g("windows_only"));
        let security = vec![
            Prop::choice(
                "Server authentication",
                "Server authentication",
                &[("Windows Authentication mode", "1"), ("SQL Server and Windows Authentication mode", "2")],
                if windows_only { "1" } else { "2" },
                "EXEC xp_instance_regwrite N'HKEY_LOCAL_MACHINE', N'Software\\Microsoft\\MSSQLServer\\MSSQLServer', N'LoginMode', REG_DWORD, {v}",
            ),
            flag("Options", "Enable Common Criteria compliance", "common criteria compliance enabled"),
            flag("Options", "Enable C2 audit tracing", "c2 audit mode"),
            flag("Options", "Cross database ownership chaining", "cross db ownership chaining"),
        ];
        let connections = vec![
            num("Connections", "Maximum number of concurrent connections (0 = unlimited)", "user connections", 0, 32767),
            num("Connections", "Use query governor to prevent long-running queries", "query governor cost limit", 0, i32::MAX as i64),
            Prop::flags(
                "Default connection options",
                "Default connection options",
                &cfg("user options"),
                vec![
                    ("implicit transactions", 2),
                    ("cursor close on commit", 4),
                    ("ansi warnings", 8),
                    ("ansi padding", 16),
                    ("ANSI NULLS", 32),
                    ("arithmetic abort", 64),
                    ("arithmetic ignore", 128),
                    ("quoted identifier", 256),
                    ("no count", 512),
                    ("ANSI NULL Default On", 1024),
                    ("ANSI NULL Default Off", 2048),
                    ("concat null yields null", 4096),
                    ("numeric round abort", 8192),
                    ("xact abort", 16384),
                ],
                cfg_sql("user options"),
            ),
            flag("Remote server connections", "Allow remote connections to this server", "remote access"),
            num("Remote server connections", "Remote query timeout (in seconds, 0 = no timeout)", "remote query timeout (s)", 0, i32::MAX as i64),
            flag("Remote server connections", "Require distributed transactions for server-to-server communication", "remote proc trans"),
        ];
        let db_settings = vec![
            num("", "Default index fill factor", "fill factor (%)", 0, 100),
            num("Backup and restore", "Default backup media retention (in days)", "media retention", 0, 365),
            flag("Backup and restore", "Compress backup", "backup compression default"),
            flag("Backup and restore", "Backup checksum", "backup checksum default"),
            num("Recovery", "Recovery interval (minutes)", "recovery interval (min)", 0, 32767),
            Prop::ro("Database default locations", "Data", g("data_path")),
            Prop::ro("Database default locations", "Log", g("log_path")),
            Prop::ro("Database default locations", "Backup", g("backup_path")),
        ];
        let advanced = vec![
            flag("Containment", "Enable Contained Databases", "contained database authentication"),
            Prop::choice(
                "FILESTREAM",
                "FILESTREAM Access Level",
                &[("Disabled", "0"), ("Transact-SQL access enabled", "1"), ("Full access enabled", "2")],
                &cfg("filestream access level"),
                cfg_sql("filestream access level"),
            ),
            flag("Miscellaneous", "Allow Triggers to Fire Others", "nested triggers"),
            num("Miscellaneous", "Blocked Process Threshold", "blocked process threshold (s)", 0, 86400),
            num("Miscellaneous", "Cursor Threshold", "cursor threshold", -1, i32::MAX as i64),
            num("Miscellaneous", "Default Full-Text Language", "default full-text language", 0, i32::MAX as i64),
            num("Miscellaneous", "Default Language", "default language", 0, 9999),
            num("Miscellaneous", "Max Text Replication Size", "max text repl size (B)", -1, i32::MAX as i64),
            flag("Miscellaneous", "Optimize for Ad hoc Workloads", "optimize for ad hoc workloads"),
            flag("Miscellaneous", "Scan for Startup Procs", "scan for startup procs"),
            num("Miscellaneous", "Two Digit Year Cutoff", "two digit year cutoff", 1753, 9999),
            num("Network", "Network Packet Size", "network packet size (B)", 512, 32767),
            num("Network", "Remote Login Timeout", "remote login timeout (s)", 0, i32::MAX as i64),
            num("Parallelism", "Cost Threshold for Parallelism", "cost threshold for parallelism", 0, 32767),
            num("Parallelism", "Locks", "locks", 0, i32::MAX as i64),
            num("Parallelism", "Max Degree of Parallelism", "max degree of parallelism", 0, 32767),
            num("Parallelism", "Query Wait", "query wait (s)", -1, i32::MAX as i64),
        ];
        let perms = PermGrid::parse(None, server_name, &[t(tables, 3), t(tables, 4), t(tables, 5)]);
        Ok(Self { general, memory, processors, security, connections, db_settings, advanced, perms, sel: 0 })
    }
}

impl TaskForm for ServerForm {
    fn fetched(&mut self, n: u32, r: Result<Vec<crate::db::Table>, String>, _out: &mut Out) {
        if n == props::EFFECTIVE {
            self.perms.fetched(r);
        }
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["General", "Memory", "Processors", "Security", "Connections", "Database Settings", "Advanced", "Permissions"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, page: usize, out: &mut Out) {
        match page {
            0 => props::grid_ui(ui, "srv_general", &mut self.general, &mut self.sel),
            1 => props::form_ui(ui, "srv_memory", &mut self.memory),
            2 => props::form_ui(ui, "srv_proc", &mut self.processors),
            3 => {
                ui.strong("Server authentication");
                if let Some(p) = self.security.first_mut() {
                    let mut v = p.value.clone();
                    ui.radio_value(&mut v, "Windows Authentication mode".to_string(), "Windows Authentication mode");
                    ui.radio_value(&mut v, "SQL Server and Windows Authentication mode".to_string(), "SQL Server and Windows Authentication mode");
                    p.value = v;
                    if p.changed() {
                        ui.label(RichText::new("Changes take effect after SQL Server restarts.").italics());
                    }
                }
                ui.add_space(6.0);
                ui.strong("Login auditing");
                ui.add_enabled_ui(false, |ui| {
                    let _ = ui.radio(false, "None");
                    let _ = ui.radio(true, "Failed logins only");
                    let _ = ui.radio(false, "Successful logins only");
                    let _ = ui.radio(false, "Both failed and successful logins");
                });
                let mut rest: Vec<Prop> = self.security[1..].to_vec();
                props::form_ui(ui, "srv_sec", &mut rest);
                for (i, p) in rest.into_iter().enumerate() {
                    self.security[i + 1] = p;
                }
            }
            4 => props::form_ui(ui, "srv_conn", &mut self.connections),
            5 => props::form_ui(ui, "srv_dbset", &mut self.db_settings),
            6 => props::grid_ui(ui, "srv_adv", &mut self.advanced, &mut self.sel),
            _ => self.perms.ui(ui, &mut out.fetch),
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let mut all: Vec<Prop> = Vec::new();
        for v in [&self.memory, &self.processors, &self.security, &self.connections, &self.db_settings, &self.advanced] {
            all.extend(v.iter().cloned());
        }
        let mut out = props::changes(&all, None);
        out.extend(self.perms.steps());
        Ok(out)
    }

    fn done(&self) -> String {
        "Server properties were saved.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sp_configure_is_wrapped_like_ssms() {
        let mut p = Prop::int("", "Max", "2147483647", 0, i32::MAX as i64, "EXEC sys.sp_configure N'max server memory (MB)', N'{v}'");
        p.value = "4096".into();
        let s = props::changes(&[p], None);
        let text = crate::security::script_text(&s);
        assert_eq!(
            text,
            "USE [master]\nGO\nEXEC sys.sp_configure N'show advanced options', N'1'  RECONFIGURE WITH OVERRIDE\nGO\nEXEC sys.sp_configure N'max server memory (MB)', N'4096'\nGO\nRECONFIGURE WITH OVERRIDE\nGO\nEXEC sys.sp_configure N'show advanced options', N'0'  RECONFIGURE WITH OVERRIDE\nGO\n"
        );
    }

    #[test]
    fn database_option_runs_in_master() {
        let mut p = Prop::flag("Automatic", "Auto Close", false, "ALTER DATABASE {db} SET AUTO_CLOSE {v} WITH NO_WAIT");
        p.value = "True".into();
        let s = props::changes(&[p], Some("AW"));
        assert_eq!(s[0].db, None);
        assert_eq!(s[0].sql, "ALTER DATABASE [AW] SET AUTO_CLOSE ON WITH NO_WAIT");
        let mut q = Prop::int("x", "Max DOP", "0", 0, 10, "ALTER DATABASE SCOPED CONFIGURATION SET MAXDOP = {v};");
        q.value = "4".into();
        let s = props::changes(&[q], Some("AW"));
        assert_eq!(s[0].db.as_deref(), Some("AW"));
    }
}
