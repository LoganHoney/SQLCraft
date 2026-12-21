//! Table, View, Stored Procedure and Function Properties, laid out as in
//! SSMS 22: a General property grid, Permissions (Explicit / Effective,
//! Column Permissions, Search), and for tables Change Tracking, Storage,
//! Security Predicates and FileTable, then Extended Properties.
//!
//! Page names and labels follow Microsoft Learn's "Table Properties - SSMS"
//! and "Permissions or Securables Page" articles.

use eframe::egui::{self, RichText};

use crate::db::Table;
use crate::format::{lit, qi};
use crate::props::{self, ExtProps, PermGrid, Prop, Scope, tf};
use crate::security::{ObjKind, RowFilter, Step as SStep};
use crate::tasks::{Open, Out, TaskForm};

/// Runs inside the object's database; `@t` becomes the kind's type codes.
const LOAD: &str = "SET NOCOUNT ON;
DECLARE @id int = (SELECT o.object_id FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id
    WHERE s.name = @s AND o.name = @n AND o.type IN (@t));
SELECT s.name AS schema_name, o.name, o.type_desc, FORMAT(o.create_date, N'M/d/yyyy h:mm:ss tt', N'en-US') AS created,
    CAST(o.is_ms_shipped AS int) AS is_system, SUSER_SNAME() AS login_name,
    CAST(DATABASEPROPERTYEX(DB_NAME(), N'Collation') AS nvarchar(128)) AS collation,
    CAST(OBJECTPROPERTY(@id, N'IsAnsiNullsOn') AS int) AS ansi_nulls, CAST(OBJECTPROPERTY(@id, N'IsQuotedIdentOn') AS int) AS quoted_identifier,
    CAST(OBJECTPROPERTY(@id, N'IsEncrypted') AS int) AS encrypted, CAST(m.is_schema_bound AS int) AS schema_bound,
    CAST(m.is_recompiled AS int) AS recompile, CAST(m.null_on_null_input AS int) AS null_on_null,
    CAST(m.execute_as_principal_id AS int) AS execute_as, ep.name AS execute_as_name,
    CAST(OBJECTPROPERTY(@id, N'ExecIsStartup') AS int) AS startup,
    t.lock_escalation_desc, CAST(t.is_replicated AS int) AS replicated, CAST(t.is_filetable AS int) AS is_filetable
FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id
LEFT JOIN sys.sql_modules m ON m.object_id = o.object_id
LEFT JOIN sys.tables t ON t.object_id = o.object_id
LEFT JOIN sys.database_principals ep ON ep.principal_id = m.execute_as_principal_id
WHERE o.object_id = @id;
@perms
SELECT name FROM sys.columns WHERE object_id = @id ORDER BY column_id;
IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL
    EXEC sp_executesql N'SELECT ps.name + N''.'' + sp.name AS policy, p.predicate_type_desc, p.operation_desc, p.predicate_definition, CAST(sp.is_enabled AS int) AS is_enabled
        FROM sys.security_predicates p JOIN sys.security_policies sp ON sp.object_id = p.object_id
        JOIN sys.schemas ps ON ps.schema_id = sp.schema_id WHERE p.target_object_id = @id ORDER BY policy, p.security_predicate_id', N'@id int', @id = @id;
ELSE
    SELECT CAST(NULL AS nvarchar(300)) AS policy, CAST(NULL AS nvarchar(60)) AS predicate_type_desc, CAST(NULL AS nvarchar(60)) AS operation_desc,
        CAST(NULL AS nvarchar(max)) AS predicate_definition, 0 AS is_enabled WHERE 1 = 0;
SELECT name, CONVERT(nvarchar(4000), value) AS value FROM sys.extended_properties
WHERE class = 1 AND major_id = @id AND minor_id = 0 ORDER BY name;
SELECT (SELECT COUNT(*) FROM sys.change_tracking_databases WHERE database_id = DB_ID()) AS db_on,
    (SELECT COUNT(*) FROM sys.change_tracking_tables WHERE object_id = @id) AS table_on,
    (SELECT CAST(is_track_columns_updated_on AS int) FROM sys.change_tracking_tables WHERE object_id = @id) AS track_columns;
SELECT
    (SELECT COUNT(*) FROM sys.partitions WHERE object_id = @id AND index_id IN (0, 1)) AS partitions,
    (SELECT COUNT(*) FROM sys.partitions WHERE object_id = @id AND index_id IN (0, 1) AND data_compression = 2) AS page_parts,
    (SELECT COUNT(*) FROM sys.partitions WHERE object_id = @id AND index_id IN (0, 1) AND data_compression = 1) AS row_parts,
    (SELECT COUNT(*) FROM sys.partitions WHERE object_id = @id AND index_id IN (0, 1) AND data_compression = 0) AS none_parts,
    (SELECT TOP (1) data_compression_desc FROM sys.partitions WHERE object_id = @id AND index_id IN (0, 1) ORDER BY partition_number) AS compression,
    ds.name AS data_space, ds.type AS ds_type, lob.name AS text_fg, fs.name AS fs_space, fs.type AS fs_type,
    CAST(OBJECTPROPERTY(@id, N'TableHasVarDecimalStorageFormat') AS int) AS vardecimal,
    (SELECT SUM(rows) FROM sys.partitions WHERE object_id = @id AND index_id IN (0, 1)) AS row_count,
    (SELECT SUM(CASE WHEN a.type = 1 AND p.index_id < 2 THEN a.data_pages WHEN a.type <> 1 AND p.index_id < 2 THEN a.used_pages ELSE 0 END)
        FROM sys.partitions p JOIN sys.allocation_units a ON a.container_id = CASE a.type WHEN 2 THEN p.partition_id ELSE p.hobt_id END
        WHERE p.object_id = @id) AS data_pages,
    (SELECT SUM(a.used_pages) FROM sys.partitions p JOIN sys.allocation_units a ON a.container_id = CASE a.type WHEN 2 THEN p.partition_id ELSE p.hobt_id END
        WHERE p.object_id = @id) AS used_pages,
    (SELECT TOP (1) c.name FROM sys.index_columns ic JOIN sys.columns c ON c.object_id = ic.object_id AND c.column_id = ic.column_id
        WHERE ic.object_id = @id AND ic.index_id IN (0, 1) AND ic.partition_ordinal = 1) AS partition_column
FROM sys.tables t
LEFT JOIN sys.indexes i ON i.object_id = t.object_id AND i.index_id IN (0, 1)
LEFT JOIN sys.data_spaces ds ON ds.data_space_id = i.data_space_id
LEFT JOIN sys.data_spaces lob ON lob.data_space_id = t.lob_data_space_id
LEFT JOIN sys.data_spaces fs ON fs.data_space_id = t.filestream_data_space_id
WHERE t.object_id = @id;
IF OBJECT_ID(N'sys.filetables') IS NOT NULL
    EXEC sp_executesql N'SELECT CAST(is_enabled AS int) AS is_enabled, directory_name, filename_collation_name FROM sys.filetables WHERE object_id = @id', N'@id int', @id = @id;
ELSE
    SELECT 0 AS is_enabled, CAST(NULL AS nvarchar(255)) AS directory_name, CAST(NULL AS nvarchar(128)) AS filename_collation_name WHERE 1 = 0;";

/// Result sets of `load_sql`, in order.
const INFO: usize = 0;
const PERMS: usize = 1; // principals, entries, built-in permissions: 1, 2, 3
const COLUMNS: usize = 4;
const FILTERS: usize = 5;
const EXT: usize = 6;
const TRACKING: usize = 7;
const STORAGE: usize = 8;
const FILETABLE: usize = 9;

pub fn load_sql(db: &str, schema: &str, name: &str, kind: ObjKind) -> String {
    let sql = LOAD.replace("@t", kind.types()).replace("@perms", &PermGrid::scoped_sql(false));
    format!("EXEC {}.sys.sp_executesql {}, N'@s sysname, @n sysname', @s = {}, @n = {};", qi(db), lit(&sql), lit(schema), lit(name))
}

/// "Table", "View", "Stored Procedure", "Function": dialog titles and the Permissions page.
pub fn title_noun(kind: ObjKind) -> &'static str {
    match kind {
        ObjKind::Table => "Table",
        ObjKind::View => "View",
        ObjKind::Procedure => "Stored Procedure",
        ObjKind::Function => "Function",
    }
}

pub struct ObjPropsForm {
    pub db: String,
    pub schema: String,
    pub name: String,
    pub kind: ObjKind,
    pub general: Vec<Prop>,
    pub tracking: Vec<Prop>,
    pub storage: Vec<Prop>,
    pub filetable: Option<Vec<Prop>>,
    pub perms: PermGrid,
    pub filters: Vec<RowFilter>,
    pub props: ExtProps,
    collation: String,
    sel: usize,
}

/// Permissions that mean something for this kind of object.
pub fn applies(kind: ObjKind, table_valued: bool, permission: &str) -> bool {
    const ANY: &[&str] = &["ALTER", "CONTROL", "TAKE OWNERSHIP", "VIEW DEFINITION"];
    const DATA: &[&str] = &["SELECT", "INSERT", "UPDATE", "DELETE", "REFERENCES"];
    if ANY.contains(&permission) {
        return true;
    }
    match kind {
        ObjKind::Table | ObjKind::View => DATA.contains(&permission) || permission == "VIEW CHANGE TRACKING" || permission == "UNMASK",
        ObjKind::Procedure => permission == "EXECUTE",
        ObjKind::Function if table_valued => DATA.contains(&permission),
        ObjKind::Function => permission == "EXECUTE" || permission == "REFERENCES",
    }
}

/// `execute_as_principal_id`: NULL is the caller, -2 the owner.
fn execute_as(id: &str, name: &str) -> String {
    match id {
        "" => "CALLER".into(),
        "-2" => "OWNER".into(),
        _ if !name.is_empty() => name.to_string(),
        _ => String::new(),
    }
}

fn tfs(v: &str) -> String {
    tf(v == "1")
}

/// Pages to megabytes, as SSMS shows Data space and Index space: "30.367 MB".
fn mb(pages: f64) -> String {
    format!("{:.3} MB", pages * 8.0 / 1024.0)
}

impl ObjPropsForm {
    pub fn parse(db: &str, schema: &str, name: &str, kind: ObjKind, server_name: &str, tables: &[Table]) -> Result<Self, String> {
        let t = |i: usize| tables.get(i).cloned().unwrap_or_default();
        let info = t(INFO);
        if info.rows.is_empty() {
            let noun = kind.noun().to_lowercase();
            return Err(format!("This {noun} no longer exists, or you do not have permission to see it."));
        }
        let g = |c: &str| info.get(0, c).to_string();
        let table_valued = g("type_desc").contains("TABLE_VALUED");
        let general = general(kind, db, server_name, &g);
        let columns: Vec<String> = {
            let c = t(COLUMNS);
            (0..c.rows.len()).map(|r| c.get(r, "name").to_string()).collect()
        };
        let scope = Scope::Object { schema: schema.to_string(), name: name.to_string(), noun: title_noun(kind) };
        let perms = PermGrid::parse_scoped(Some(db), scope, name, &[t(PERMS), t(PERMS + 1), t(PERMS + 2)], columns, |p| applies(kind, table_valued, p));
        let f = t(FILTERS);
        let filters = (0..f.rows.len())
            .map(|r| RowFilter {
                policy: f.get(r, "policy").to_string(),
                kind: f.get(r, "predicate_type_desc").to_string(),
                operation: f.get(r, "operation_desc").to_string(),
                predicate: f.get(r, "predicate_definition").to_string(),
                enabled: f.get(r, "is_enabled") == "1",
            })
            .collect();
        let (tracking, storage, filetable) = if kind == ObjKind::Table {
            let ft = t(FILETABLE);
            let filetable = (g("is_filetable") == "1" && !ft.rows.is_empty()).then(|| {
                vec![
                    Prop::ro("", "FileTable name column collation", ft.get(0, "filename_collation_name")),
                    Prop::ro("", "FileTable directory name", ft.get(0, "directory_name")),
                    Prop::flag("", "FileTable namespace enabled", ft.get(0, "is_enabled") == "1", "ALTER TABLE {obj} {v} FILETABLE_NAMESPACE"),
                ]
                .into_iter()
                .map(|mut p| {
                    p.on_off = ("ENABLE", "DISABLE");
                    p
                })
                .collect()
            });
            (tracking(&t(TRACKING)), storage(&t(STORAGE)), filetable)
        } else {
            (Vec::new(), Vec::new(), None)
        };
        Ok(Self {
            db: db.to_string(),
            schema: schema.to_string(),
            name: name.to_string(),
            kind,
            general,
            tracking,
            storage,
            filetable,
            perms,
            filters,
            props: ExtProps::parse(&t(EXT)),
            collation: g("collation"),
            sel: 0,
        })
    }

    fn page_names(&self) -> Vec<&'static str> {
        let mut p = vec!["General", "Permissions"];
        if self.kind == ObjKind::Table {
            p.push("Change Tracking");
            if self.filetable.is_some() {
                p.push("FileTable");
            }
            p.extend(["Storage", "Security Predicates"]);
        }
        p.push("Extended Properties");
        p
    }

    fn qualified(&self) -> String {
        format!("{}.{}", qi(&self.schema), qi(&self.name))
    }

    /// Change Tracking: ENABLE / DISABLE, re-enabled when only Track Columns Updated changed.
    fn tracking_steps(&self) -> Vec<SStep> {
        let (Some(on), Some(cols)) = (self.tracking.first(), self.tracking.get(1)) else { return Vec::new() };
        if !on.changed() && !cols.changed() {
            return Vec::new();
        }
        let t = self.qualified();
        let enable = format!("ALTER TABLE {t} ENABLE CHANGE_TRACKING WITH (TRACK_COLUMNS_UPDATED = {})", if cols.value == "True" { "ON" } else { "OFF" });
        let disable = format!("ALTER TABLE {t} DISABLE CHANGE_TRACKING");
        let sql = match (on.original == "True", on.value == "True") {
            (false, true) => vec![enable],
            (true, false) => vec![disable],
            (true, true) => vec![disable, enable],
            (false, false) => Vec::new(),
        };
        sql.into_iter().map(|sql| SStep { db: Some(self.db.clone()), sql }).collect()
    }
}

fn general(kind: ObjKind, db: &str, server: &str, g: &dyn Fn(&str) -> String) -> Vec<Prop> {
    const CONN: &str = "Current connection parameters";
    const DESC: &str = "Description";
    const OPT: &str = "Options";
    let mut v = vec![
        Prop::ro(CONN, "Database", db),
        Prop::ro(CONN, "Server", server),
        Prop::ro(CONN, "User", g("login_name")),
        Prop::ro(DESC, "Created date", g("created")),
        Prop::ro(DESC, "Name", g("name")),
        Prop::ro(DESC, "Schema", g("schema_name")),
        Prop::ro(DESC, "System object", tfs(&g("is_system"))),
        Prop::ro(OPT, "ANSI NULLs", tfs(&g("ansi_nulls"))),
    ];
    match kind {
        ObjKind::Table => {
            let levels = [("AUTO", "AUTO"), ("TABLE", "TABLE"), ("DISABLE", "DISABLE")];
            v.extend([
                Prop::choice(OPT, "Lock Escalation", &levels, &g("lock_escalation_desc"), "ALTER TABLE {obj} SET (LOCK_ESCALATION = {v})"),
                Prop::ro(OPT, "Quoted identifier", tfs(&g("quoted_identifier"))),
                Prop::ro(OPT, "Table is replicated", tfs(&g("replicated"))),
            ]);
        }
        ObjKind::View => v.extend([
            Prop::ro(OPT, "Encrypted", tfs(&g("encrypted"))),
            Prop::ro(OPT, "Quoted identifier", tfs(&g("quoted_identifier"))),
            Prop::ro(OPT, "Schema bound", tfs(&g("schema_bound"))),
        ]),
        ObjKind::Procedure => v.extend([
            Prop::ro(OPT, "Encrypted", tfs(&g("encrypted"))),
            Prop::ro(OPT, "Execute as", execute_as(&g("execute_as"), &g("execute_as_name"))),
            Prop::ro(OPT, "Quoted identifier", tfs(&g("quoted_identifier"))),
            Prop::ro(OPT, "Recompile", tfs(&g("recompile"))),
            Prop::ro(OPT, "Startup procedure", tfs(&g("startup"))),
        ]),
        ObjKind::Function => v.extend([
            Prop::ro(OPT, "Encrypted", tfs(&g("encrypted"))),
            Prop::ro(OPT, "Execute as", execute_as(&g("execute_as"), &g("execute_as_name"))),
            Prop::ro(OPT, "Function type", function_type(&g("type_desc"))),
            Prop::ro(OPT, "Quoted identifier", tfs(&g("quoted_identifier"))),
            Prop::ro(OPT, "Returns NULL on NULL input", tfs(&g("null_on_null"))),
            Prop::ro(OPT, "Schema bound", tfs(&g("schema_bound"))),
        ]),
    }
    v
}

/// `SQL_INLINE_TABLE_VALUED_FUNCTION` -> "Inline table-valued".
fn function_type(t: &str) -> String {
    match t {
        "SQL_SCALAR_FUNCTION" | "CLR_SCALAR_FUNCTION" => "Scalar".into(),
        "SQL_INLINE_TABLE_VALUED_FUNCTION" => "Inline table-valued".into(),
        "SQL_TABLE_VALUED_FUNCTION" | "CLR_TABLE_VALUED_FUNCTION" => "Table-valued".into(),
        "AGGREGATE_FUNCTION" => "Aggregate".into(),
        other => other.to_string(),
    }
}

fn tracking(t: &Table) -> Vec<Prop> {
    let db_on = t.get(0, "db_on") == "1";
    let on = t.get(0, "table_on") == "1";
    let cols = t.get(0, "track_columns") == "1";
    if db_on {
        vec![Prop::flag("", "Change Tracking", on, ""), Prop::flag("", "Track Columns Updated", cols, "")]
    } else {
        // Change tracking has to be on for the database first.
        vec![Prop::ro("", "Change Tracking", tf(on)), Prop::ro("", "Track Columns Updated", tf(cols))]
    }
}

fn storage(t: &Table) -> Vec<Prop> {
    let g = |c: &str| t.get(0, c).to_string();
    let partitioned = g("ds_type") == "PS";
    let num = |c: &str| g(c).parse::<f64>().unwrap_or(0.0);
    let (data, used) = (num("data_pages"), num("used_pages"));
    let mut v = Vec::new();
    if partitioned {
        v.extend([
            Prop::ro("Compression", "Partitions using page compression", g("page_parts")),
            Prop::ro("Compression", "Partitions not compressed", g("none_parts")),
            Prop::ro("Compression", "Partitions using row compression", g("row_parts")),
        ]);
    } else {
        v.push(Prop::ro("Compression", "Compression type", g("compression")));
    }
    let fs_fg = if g("fs_type") == "PS" { String::new() } else { g("fs_space") };
    v.extend([
        Prop::ro("Filegroup", "Text filegroup", g("text_fg")),
        Prop::ro("Filegroup", "Filegroup", if partitioned { String::new() } else { g("data_space") }),
        Prop::ro("Filegroup", "Table is partitioned", tf(partitioned)),
        Prop::ro("Filegroup", "Filestream filegroup", fs_fg),
        Prop::ro("General", "Vardecimal storage format is enabled", tfs(&g("vardecimal"))),
        Prop::ro("General", "Index space", mb((used - data).max(0.0))),
        Prop::ro("General", "Row count", g("row_count")),
        Prop::ro("General", "Data space", mb(data)),
    ]);
    if partitioned {
        v.extend([
            Prop::ro("Partitioning", "Partition column", g("partition_column")),
            Prop::ro("Partitioning", "Partition scheme", g("data_space")),
            Prop::ro("Partitioning", "Number of partitions", g("partitions")),
            Prop::ro("Partitioning", "FILESTREAM partition scheme", if g("fs_type") == "PS" { g("fs_space") } else { String::new() }),
        ]);
    }
    v
}

impl TaskForm for ObjPropsForm {
    fn pages(&self) -> Vec<&'static str> {
        self.page_names()
    }

    fn ui(&mut self, ui: &mut egui::Ui, page: usize, out: &mut Out) {
        let name = self.page_names().get(page).copied().unwrap_or("General");
        match name {
            "General" => props::grid_ui(ui, "obj_general", &mut self.general, &mut self.sel),
            "Permissions" => {
                self.perms.ui(ui, &mut out.fetch);
                if std::mem::take(&mut self.perms.open_parent) {
                    out.open = Some(Open::SchemaPerms { db: self.db.clone(), schema: self.schema.clone() });
                }
            }
            "Change Tracking" => {
                if self.tracking.first().is_some_and(|p| p.edit == props::Edit::ReadOnly) {
                    ui.weak("Change tracking is off for this database. Turn it on in Database Properties > Change Tracking first.");
                    ui.add_space(4.0);
                }
                let mut sel = 0;
                props::grid_ui(ui, "obj_tracking", &mut self.tracking, &mut sel);
            }
            "FileTable" => {
                if let Some(f) = self.filetable.as_mut() {
                    let mut sel = 0;
                    props::grid_ui(ui, "obj_filetable", f, &mut sel);
                }
            }
            "Storage" => {
                let mut sel = 0;
                props::grid_ui(ui, "obj_storage", &mut self.storage, &mut sel);
            }
            "Security Predicates" => predicates_ui(ui, &self.filters),
            _ => self.props.ui(ui, &self.db, &self.collation),
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let obj = self.qualified();
        let mut steps: Vec<SStep> = Vec::new();
        let mut grid: Vec<Prop> = self.general.clone();
        grid.extend(self.filetable.iter().flatten().cloned());
        for mut s in props::changes(&grid, Some(&self.db)) {
            s.sql = s.sql.replace("{obj}", &obj);
            steps.push(s);
        }
        steps.extend(self.tracking_steps());
        steps.extend(self.perms.steps());
        let target = format!(
            ", @level0type=N'SCHEMA', @level0name={}, @level1type=N'{}', @level1name={}",
            lit(&self.schema),
            self.kind.level1(),
            lit(&self.name)
        );
        steps.extend(self.props.steps_on(&self.db, &target));
        Ok(steps)
    }

    fn fetched(&mut self, n: u32, r: Result<Vec<Table>, String>, _out: &mut Out) {
        if n == props::EFFECTIVE {
            self.perms.fetched(r);
        }
    }
}

/// Security Predicates: the row-level security policies on the table.
fn predicates_ui(ui: &mut egui::Ui, filters: &[RowFilter]) {
    egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
        egui::ScrollArea::both().id_salt("obj_predicates").auto_shrink([false, true]).max_height(ui.available_height() - 10.0).show(ui, |ui| {
            egui::Grid::new("obj_predicates_grid").num_columns(5).striped(true).spacing([14.0, 3.0]).show(ui, |ui| {
                for h in ["Security Policy", "Predicate Type", "Operation", "Predicate", "Enabled"] {
                    ui.strong(h);
                }
                ui.end_row();
                for f in filters {
                    ui.label(&f.policy);
                    ui.label(&f.kind);
                    ui.label(if f.operation.is_empty() { "ALL" } else { f.operation.as_str() });
                    ui.label(RichText::new(&f.predicate).monospace());
                    ui.label(tf(f.enabled));
                    ui.end_row();
                }
            });
        });
    });
    if filters.is_empty() {
        ui.weak("No security policy has a predicate on this table.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(cols: &[&str], rows: &[&[&str]]) -> Table {
        Table {
            columns: cols.iter().map(|c| c.to_string()).collect(),
            rows: rows.iter().map(|r| r.iter().map(|v| (!v.is_empty()).then(|| v.to_string())).collect()).collect(),
        }
    }

    const BUILTIN: &[&str] = &["ALTER", "DELETE", "EXECUTE", "RECEIVE", "SELECT", "UPDATE", "VIEW DEFINITION"];

    fn tables(info: &[(&str, &str)], tracking: &[&str], storage: &[(&str, &str)]) -> Vec<Table> {
        let row = |kv: &[(&str, &str)]| -> Table {
            let cols: Vec<&str> = kv.iter().map(|(c, _)| *c).collect();
            let vals: Vec<&str> = kv.iter().map(|(_, v)| *v).collect();
            t(&cols, &[&vals])
        };
        let builtin: Vec<&[&str]> = BUILTIN.iter().map(std::slice::from_ref).collect();
        vec![
            row(info),
            t(&["name", "type_desc"], &[&["app_read", "DATABASE_ROLE"], &["clerk", "SQL_USER"], &["public", "DATABASE_ROLE"]]),
            t(
                &["principal", "permission_name", "state", "grantor", "column_name"],
                &[&["app_read", "SELECT", "G", "dbo", ""], &["clerk", "SELECT", "G", "dbo", "Total"]],
            ),
            t(&["permission_name"], &builtin),
            t(&["name"], &[&["Id"], &["Total"]]),
            t(&["policy", "predicate_type_desc", "operation_desc", "predicate_definition", "is_enabled"], &[]),
            t(&["name", "value"], &[&["MS_Description", "Orders"]]),
            t(&["db_on", "table_on", "track_columns"], &[tracking]),
            row(storage),
            t(&["is_enabled", "directory_name", "filename_collation_name"], &[]),
        ]
    }

    fn orders(tracking: &[&str]) -> ObjPropsForm {
        let info = [("schema_name", "dbo"), ("name", "Orders"), ("type_desc", "USER_TABLE"), ("lock_escalation_desc", "TABLE"), ("ansi_nulls", "1")];
        let storage = [("ds_type", "FG"), ("data_space", "PRIMARY"), ("compression", "NONE"), ("data_pages", "256"), ("used_pages", "384"), ("row_count", "1200")];
        ObjPropsForm::parse("Shop", "dbo", "Orders", ObjKind::Table, "srv", &tables(&info, tracking, &storage)).unwrap()
    }

    fn sql(f: &ObjPropsForm) -> Vec<String> {
        f.steps().unwrap().into_iter().map(|s| s.sql).collect()
    }

    fn get<'a>(props: &'a [Prop], name: &str) -> &'a str {
        props.iter().find(|p| p.name == name).map(|p| p.value.as_str()).unwrap_or("?")
    }

    #[test]
    fn table_pages_and_grids() {
        let f = orders(&["1", "0", ""]);
        assert_eq!(f.pages(), ["General", "Permissions", "Change Tracking", "Storage", "Security Predicates", "Extended Properties"]);
        assert_eq!(get(&f.general, "Server"), "srv");
        assert_eq!(get(&f.general, "ANSI NULLs"), "True");
        assert_eq!(get(&f.general, "Lock Escalation"), "TABLE");
        assert_eq!(get(&f.storage, "Data space"), "2.000 MB");
        assert_eq!(get(&f.storage, "Index space"), "1.000 MB");
        assert_eq!(get(&f.storage, "Table is partitioned"), "False");
        // Only principals with a permission are listed; the column grant counts.
        assert_eq!(f.perms.listed, ["app_read", "clerk"]);
        assert!(!f.perms.builtin.contains(&"EXECUTE".to_string()));
        assert!(sql(&f).is_empty());
    }

    #[test]
    fn table_changes_script_like_ssms() {
        let mut f = orders(&["1", "0", ""]);
        f.general.iter_mut().find(|p| p.name == "Lock Escalation").unwrap().value = "AUTO".into();
        f.tracking[0].value = "True".into();
        f.tracking[1].value = "True".into();
        f.perms.entries[0].state = props::St::Deny;
        f.perms.entries[1].state = props::St::None;
        f.props.rows[0].2 = "Open orders".into();
        assert_eq!(
            sql(&f),
            [
                "ALTER TABLE [dbo].[Orders] SET (LOCK_ESCALATION = AUTO)",
                "ALTER TABLE [dbo].[Orders] ENABLE CHANGE_TRACKING WITH (TRACK_COLUMNS_UPDATED = ON)",
                "DENY SELECT ON [dbo].[Orders] TO [app_read]",
                "REVOKE SELECT ON [dbo].[Orders] ([Total]) TO [clerk]",
                "EXEC sys.sp_updateextendedproperty @name=N'MS_Description', @value=N'Open orders', @level0type=N'SCHEMA', @level0name=N'dbo', @level1type=N'TABLE', @level1name=N'Orders'",
            ]
        );
    }

    #[test]
    fn tracking_needs_the_database() {
        let f = orders(&["0", "0", ""]);
        assert_eq!(f.tracking[0].edit, props::Edit::ReadOnly);
        let mut f = orders(&["1", "1", "0"]);
        f.tracking[1].value = "True".into();
        assert_eq!(
            sql(&f),
            ["ALTER TABLE [dbo].[Orders] DISABLE CHANGE_TRACKING", "ALTER TABLE [dbo].[Orders] ENABLE CHANGE_TRACKING WITH (TRACK_COLUMNS_UPDATED = ON)"]
        );
    }

    #[test]
    fn view_and_procedure() {
        let info = [("schema_name", "dbo"), ("name", "vOrders"), ("type_desc", "VIEW"), ("schema_bound", "1")];
        let f = ObjPropsForm::parse("Shop", "dbo", "vOrders", ObjKind::View, "srv", &tables(&info, &[], &[])).unwrap();
        assert_eq!(f.pages(), ["General", "Permissions", "Extended Properties"]);
        assert_eq!(get(&f.general, "Schema bound"), "True");
        assert!(f.storage.is_empty());
        let info = [("schema_name", "app"), ("name", "GetOrders"), ("type_desc", "SQL_STORED_PROCEDURE"), ("execute_as", "-2")];
        let f = ObjPropsForm::parse("Shop", "app", "GetOrders", ObjKind::Procedure, "srv", &tables(&info, &[], &[])).unwrap();
        assert_eq!(get(&f.general, "Execute as"), "OWNER");
        assert!(f.perms.builtin.contains(&"EXECUTE".to_string()));
        assert!(!f.perms.builtin.contains(&"SELECT".to_string()));
        let mut gone = tables(&info, &[], &[]);
        gone[0].rows.clear();
        let e = ObjPropsForm::parse("Shop", "app", "GetOrders", ObjKind::Procedure, "srv", &gone).err().unwrap();
        assert!(e.starts_with("This procedure no longer exists"), "{e}");
    }

    /// The Permissions page keeps its size from frame to frame (v0.2.5 fixed a dialog that grew without end).
    #[test]
    fn permissions_page_keeps_its_size() {
        let mut f = orders(&["1", "0", ""]);
        let ctx = egui::Context::default();
        let mut sizes = Vec::new();
        for _ in 0..30 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0))), ..Default::default() };
            let mut full = ctx.run_ui(input, |ui| {
                let mut out = Out::default();
                let r = ui.allocate_ui(egui::vec2(760.0, 520.0), |ui| f.ui(ui, 1, &mut out));
                sizes.push(r.response.rect.size());
            });
            full.textures_delta.clear();
        }
        assert_eq!(sizes[1], sizes[29]);
        assert!(sizes[29].y <= 600.0, "{:?}", sizes[29]);
    }

    #[test]
    fn load_sql_quotes_names() {
        let sql = load_sql("My ]DB", "dbo", "it's", ObjKind::Function);
        assert!(sql.starts_with("EXEC [My ]]DB].sys.sp_executesql N'SET NOCOUNT ON;"), "{sql}");
        assert!(sql.ends_with("@s = N'dbo', @n = N'it''s';"), "{sql}");
        assert!(sql.contains("o.type IN (''FN'',''IF'',''TF'',''FS'',''FT'',''AF'')"), "{sql}");
        assert!(!sql.contains("@t") && !sql.contains("@perms"), "{sql}");
    }
}
