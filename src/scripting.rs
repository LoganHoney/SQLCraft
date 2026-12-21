//! "Script ... as" and the Generate Scripts wizard: the SQL that reads an
//! object's definition from the catalog, and the script built from it in the
//! layout SSMS writes (headers, `GO` batches, `ALTER TABLE` constraints...).

use crate::app::{ObjType, ScriptKind, ScriptObj};
use crate::db::Table;
use crate::format::{lit, qi};

/// The Advanced Scripting Options that change what a script contains.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub use_database: bool,
    pub headers: bool,
    pub check_exists: bool,
    pub indexes: bool,
    pub triggers: bool,
    pub extended_properties: bool,
    pub primary_keys: bool,
    pub unique_keys: bool,
    pub foreign_keys: bool,
    pub check_constraints: bool,
    pub defaults: bool,
    pub permissions: bool,
    pub collation: bool,
    pub schema_qualify: bool,
    pub data: DataMode,
    pub drop_create: DropCreate,
    pub logins: bool,
    pub ansi_padding: bool,
    pub data_compression: bool,
    /// Server major version the script targets (16 = SQL Server 2022).
    pub target_version: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataMode {
    SchemaOnly,
    DataOnly,
    SchemaAndData,
}

impl DataMode {
    pub const ALL: [DataMode; 3] = [DataMode::DataOnly, DataMode::SchemaOnly, DataMode::SchemaAndData];
    pub fn label(self) -> &'static str {
        match self {
            DataMode::SchemaOnly => "Schema only",
            DataMode::DataOnly => "Data only",
            DataMode::SchemaAndData => "Schema and data",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropCreate {
    Create,
    Drop,
    DropAndCreate,
}

impl DropCreate {
    pub const ALL: [DropCreate; 3] = [DropCreate::Create, DropCreate::Drop, DropCreate::DropAndCreate];
    pub fn label(self) -> &'static str {
        match self {
            DropCreate::Create => "Script CREATE",
            DropCreate::Drop => "Script DROP",
            DropCreate::DropAndCreate => "Script DROP and CREATE",
        }
    }
}

impl Options {
    /// Tools > Options > SQL Server Object Explorer > Scripting defaults, used by "Script ... as".
    pub fn script_as() -> Self {
        Self {
            use_database: true,
            headers: true,
            check_exists: false,
            indexes: false,
            triggers: false,
            extended_properties: true,
            primary_keys: true,
            unique_keys: true,
            foreign_keys: true,
            check_constraints: true,
            defaults: true,
            permissions: false,
            collation: false,
            schema_qualify: true,
            data: DataMode::SchemaOnly,
            drop_create: DropCreate::Create,
            logins: false,
            ansi_padding: true,
            data_compression: false,
            target_version: 16,
        }
    }

    /// The Generate Scripts wizard's Advanced Scripting Options defaults.
    pub fn wizard(entire_database: bool) -> Self {
        Self {
            headers: false,
            indexes: entire_database,
            ansi_padding: false,
            ..Self::script_as()
        }
    }
}

const GO: &str = "GO\n";

/// The "Script Date:" stamp, `12/21/2026 2:15:03 PM`.
fn script_date() -> String {
    chrono::Local::now().format("%-m/%-d/%Y %-I:%M:%S %p").to_string()
}

fn header(o: &Options, kind: &str, name: &str) -> String {
    if o.headers { format!("/****** Object:  {kind} {name}    Script Date: {} ******/\n", script_date()) } else { String::new() }
}

fn use_db(o: &Options, db: &str) -> String {
    if o.use_database { format!("USE {}\n{GO}\n", qi(db)) } else { String::new() }
}

fn two(schema: &str, name: &str) -> String {
    format!("{}.{}", qi(schema), qi(name))
}

/// Runs `sql` in database `db` without changing the connection's database.
fn in_db(db: &str, sql: &str) -> String {
    format!("EXEC {}.sys.sp_executesql {}", qi(db), lit(sql))
}

fn obj_id(schema: &str, name: &str) -> String {
    format!("DECLARE @id int = OBJECT_ID({});\n", lit(&two(schema, name)))
}

// ----- What to fetch --------------------------------------------------------------

/// The batch that reads what `render` needs, or None when nothing is needed.
pub fn fetch_sql(obj: &ScriptObj, kind: ScriptKind) -> Option<String> {
    match obj {
        ScriptObj::Object { db, schema, name, what } => {
            let id = obj_id(schema, name);
            let sql = match (what, kind) {
                (ObjType::Table, ScriptKind::Create | ScriptKind::DropAndCreate | ScriptKind::Drop) => format!("{id}{}", table_parts_sql()),
                (_, ScriptKind::SelectTop(_) | ScriptKind::Insert | ScriptKind::Update) => format!("{id}{COLUMNS_SQL}"),
                (_, ScriptKind::Delete) => return None,
                (ObjType::Procedure | ObjType::Function, ScriptKind::Execute) => format!("{id}{PARAMS_SQL}"),
                (_, ScriptKind::Drop) => return None,
                _ => format!("{id}{MODULE_SQL}"),
            };
            Some(in_db(db, &sql))
        }
        ScriptObj::Index { db, schema, table, name } => {
            let sql = format!(
                "{}DECLARE @ix int = (SELECT index_id FROM sys.indexes WHERE object_id = @id AND name = {});\n{}",
                obj_id(schema, table),
                lit(name),
                index_parts_sql("AND i.index_id = @ix")
            );
            Some(in_db(db, &sql))
        }
        ScriptObj::Database { db } => match kind {
            ScriptKind::Drop => None,
            _ => Some(database_sql(db)),
        },
        ScriptObj::Login { name } => match kind {
            ScriptKind::Drop => None,
            _ => Some(login_sql(name)),
        },
        ScriptObj::ServerRole { name } => match kind {
            ScriptKind::Drop => None,
            _ => Some(format!(
                "SELECT r.name, SUSER_NAME(r.owning_principal_id) AS owner FROM sys.server_principals r WHERE r.name = {n};\n\
                 SELECT m.name FROM sys.server_role_members rm JOIN sys.server_principals r ON r.principal_id = rm.role_principal_id \
                 JOIN sys.server_principals m ON m.principal_id = rm.member_principal_id WHERE r.name = {n} ORDER BY m.name;",
                n = lit(name)
            )),
        },
        ScriptObj::User { db, name } => match kind {
            ScriptKind::Drop => None,
            _ => Some(in_db(db, &user_sql(name))),
        },
        ScriptObj::DbRole { db, name } => match kind {
            ScriptKind::Drop => None,
            _ => Some(in_db(
                db,
                &format!(
                    "SELECT r.name, USER_NAME(r.owning_principal_id) AS owner FROM sys.database_principals r WHERE r.name = {n};\n\
                     SELECT m.name FROM sys.database_role_members rm JOIN sys.database_principals r ON r.principal_id = rm.role_principal_id \
                     JOIN sys.database_principals m ON m.principal_id = rm.member_principal_id WHERE r.name = {n} ORDER BY m.name;",
                    n = lit(name)
                ),
            )),
        },
        ScriptObj::Schema { db, name } => match kind {
            ScriptKind::Drop => None,
            _ => Some(in_db(
                db,
                &format!(
                    "SELECT s.name, USER_NAME(s.principal_id) AS owner FROM sys.schemas s WHERE s.name = {n};\n\
                     SELECT ep.name, CAST(ep.value AS nvarchar(max)) AS value FROM sys.extended_properties ep \
                     WHERE ep.class = 3 AND ep.major_id = SCHEMA_ID({n}) ORDER BY ep.name;",
                    n = lit(name)
                ),
            )),
        },
        ScriptObj::Job { name } => match kind {
            ScriptKind::Drop => None,
            _ => Some(job_sql(name)),
        },
        ScriptObj::None => None,
    }
}

const COLUMNS_SQL: &str = "SELECT c.name, t.name AS type_name, c.max_length, c.precision, c.scale, CAST(c.is_identity AS int) AS is_identity, \
     CAST(c.is_computed AS int) AS is_computed, CASE WHEN t.name IN (N'timestamp', N'rowversion') THEN 1 ELSE 0 END AS is_rowversion \
     FROM sys.columns c JOIN sys.types t ON t.user_type_id = c.user_type_id WHERE c.object_id = @id ORDER BY c.column_id;";

const PARAMS_SQL: &str = "SELECT p.name, TYPE_NAME(p.user_type_id) AS type_name, p.max_length, p.precision, p.scale, CAST(p.is_output AS int) AS is_output \
     FROM sys.parameters p WHERE p.object_id = @id AND p.parameter_id > 0 ORDER BY p.parameter_id;\n\
     SELECT o.type FROM sys.objects o WHERE o.object_id = @id;";

const MODULE_SQL: &str = "SELECT m.definition, CAST(m.uses_ansi_nulls AS int) AS ansi_nulls, CAST(m.uses_quoted_identifier AS int) AS quoted, o.type \
     FROM sys.sql_modules m JOIN sys.objects o ON o.object_id = m.object_id WHERE m.object_id = @id;\n\
     SELECT ep.name, CAST(ep.value AS nvarchar(max)) AS value, ep.minor_id, \
     COALESCE(c.name, p.name) AS child, CASE WHEN c.name IS NOT NULL THEN N'COLUMN' WHEN p.name IS NOT NULL THEN N'PARAMETER' END AS child_type \
     FROM sys.extended_properties ep LEFT JOIN sys.columns c ON ep.minor_id > 0 AND c.object_id = ep.major_id AND c.column_id = ep.minor_id \
     LEFT JOIN sys.parameters p ON ep.minor_id > 0 AND c.name IS NULL AND p.object_id = ep.major_id AND p.parameter_id = ep.minor_id \
     WHERE ep.class = 1 AND ep.major_id = @id ORDER BY ep.minor_id, ep.name;\n\
     SELECT tr.name, m.definition, CAST(m.uses_ansi_nulls AS int) AS ansi_nulls, CAST(m.uses_quoted_identifier AS int) AS quoted, CAST(tr.is_disabled AS int) AS is_disabled \
     FROM sys.triggers tr JOIN sys.sql_modules m ON m.object_id = tr.object_id WHERE tr.parent_id = @id ORDER BY tr.name;";

/// Table parts, in result-set order: table, columns, indexes, index columns,
/// defaults, foreign keys, foreign key columns, checks, triggers, extended
/// properties, permissions.
fn table_parts_sql() -> String {
    format!(
        "SELECT t.*, ds.name AS data_space_name, lob.name AS lob_space_name, \
         OBJECT_SCHEMA_NAME(t.history_table_id) AS hist_schema, OBJECT_NAME(t.history_table_id) AS hist_name, \
         (SELECT TOP (1) cs.name FROM sys.periods pr JOIN sys.columns cs ON cs.object_id = pr.object_id AND cs.column_id = pr.start_column_id WHERE pr.object_id = t.object_id) AS period_start, \
         (SELECT TOP (1) ce.name FROM sys.periods pr JOIN sys.columns ce ON ce.object_id = pr.object_id AND ce.column_id = pr.end_column_id WHERE pr.object_id = t.object_id) AS period_end \
         FROM sys.tables t JOIN sys.indexes i ON i.object_id = t.object_id AND i.index_id IN (0, 1) \
         LEFT JOIN sys.data_spaces ds ON ds.data_space_id = i.data_space_id LEFT JOIN sys.data_spaces lob ON lob.data_space_id = t.lob_data_space_id \
         WHERE t.object_id = @id;\n\
         SELECT c.*, t.name AS type_name, SCHEMA_NAME(t.schema_id) AS type_schema, CAST(t.is_user_defined AS int) AS is_udt, \
         CAST(ic.seed_value AS nvarchar(40)) AS seed, CAST(ic.increment_value AS nvarchar(40)) AS incr, CAST(ic.is_not_for_replication AS int) AS id_nfr, \
         cc.definition AS computed, CAST(cc.is_persisted AS int) AS persisted, \
         CASE WHEN t.name IN (N'text', N'ntext', N'image', N'xml', N'geography', N'geometry') OR (c.max_length = -1) THEN 1 ELSE 0 END AS is_lob \
         FROM sys.columns c JOIN sys.types t ON t.user_type_id = c.user_type_id \
         LEFT JOIN sys.identity_columns ic ON ic.object_id = c.object_id AND ic.column_id = c.column_id \
         LEFT JOIN sys.computed_columns cc ON cc.object_id = c.object_id AND cc.column_id = c.column_id \
         WHERE c.object_id = @id ORDER BY c.column_id;\n\
         {}\
         SELECT dc.name, c.name AS column_name, dc.definition FROM sys.default_constraints dc \
         JOIN sys.columns c ON c.object_id = dc.parent_object_id AND c.column_id = dc.parent_column_id WHERE dc.parent_object_id = @id ORDER BY c.column_id;\n\
         SELECT fk.object_id, fk.name, OBJECT_SCHEMA_NAME(fk.referenced_object_id) AS ref_schema, OBJECT_NAME(fk.referenced_object_id) AS ref_table, \
         fk.delete_referential_action_desc AS on_delete, fk.update_referential_action_desc AS on_update, CAST(fk.is_not_for_replication AS int) AS nfr, \
         CAST(fk.is_not_trusted AS int) AS not_trusted, CAST(fk.is_disabled AS int) AS is_disabled FROM sys.foreign_keys fk WHERE fk.parent_object_id = @id ORDER BY fk.name;\n\
         SELECT fkc.constraint_object_id AS fk_id, pc.name AS col, rc.name AS ref_col FROM sys.foreign_key_columns fkc \
         JOIN sys.columns pc ON pc.object_id = fkc.parent_object_id AND pc.column_id = fkc.parent_column_id \
         JOIN sys.columns rc ON rc.object_id = fkc.referenced_object_id AND rc.column_id = fkc.referenced_column_id \
         WHERE fkc.parent_object_id = @id ORDER BY fkc.constraint_object_id, fkc.constraint_column_id;\n\
         SELECT cc.name, cc.definition, CAST(cc.is_not_trusted AS int) AS not_trusted, CAST(cc.is_disabled AS int) AS is_disabled, \
         CAST(cc.is_not_for_replication AS int) AS nfr FROM sys.check_constraints cc WHERE cc.parent_object_id = @id ORDER BY cc.name;\n\
         SELECT tr.name, m.definition, CAST(m.uses_ansi_nulls AS int) AS ansi_nulls, CAST(m.uses_quoted_identifier AS int) AS quoted, CAST(tr.is_disabled AS int) AS is_disabled \
         FROM sys.triggers tr JOIN sys.sql_modules m ON m.object_id = tr.object_id WHERE tr.parent_id = @id ORDER BY tr.name;\n\
         SELECT ep.name, CAST(ep.value AS nvarchar(max)) AS value, ep.minor_id, c.name AS child, \
         CASE WHEN c.name IS NOT NULL THEN N'COLUMN' END AS child_type \
         FROM sys.extended_properties ep LEFT JOIN sys.columns c ON ep.minor_id > 0 AND c.object_id = ep.major_id AND c.column_id = ep.minor_id \
         WHERE ep.class = 1 AND ep.major_id = @id ORDER BY ep.minor_id, ep.name;\n\
         SELECT p.state_desc, p.permission_name, USER_NAME(p.grantee_principal_id) AS grantee, USER_NAME(p.grantor_principal_id) AS grantor, \
         COL_NAME(p.major_id, p.minor_id) AS column_name FROM sys.database_permissions p WHERE p.class = 1 AND p.major_id = @id \
         ORDER BY grantee, p.permission_name;",
        index_parts_sql("")
    )
}

/// Indexes then their columns (two result sets) of `@id`, filtered by `filter`.
fn index_parts_sql(filter: &str) -> String {
    format!(
        "SELECT i.*, CAST(st.no_recompute AS int) AS no_recompute, ds.name AS data_space_name, p.data_compression_desc AS compression, \
         OBJECT_SCHEMA_NAME(i.object_id) AS table_schema, OBJECT_NAME(i.object_id) AS table_name \
         FROM sys.indexes i LEFT JOIN sys.stats st ON st.object_id = i.object_id AND st.stats_id = i.index_id \
         LEFT JOIN sys.data_spaces ds ON ds.data_space_id = i.data_space_id \
         LEFT JOIN sys.partitions p ON p.object_id = i.object_id AND p.index_id = i.index_id AND p.partition_number = 1 \
         WHERE i.object_id = @id AND i.type > 0 {filter} ORDER BY i.index_id;\n\
         SELECT ic.index_id, c.name, CAST(ic.is_descending_key AS int) AS descending, CAST(ic.is_included_column AS int) AS included \
         FROM sys.index_columns ic JOIN sys.columns c ON c.object_id = ic.object_id AND c.column_id = ic.column_id \
         WHERE ic.object_id = @id {} ORDER BY ic.index_id, ic.is_included_column, ic.key_ordinal, ic.index_column_id;\n",
        filter.replace("i.index_id", "ic.index_id")
    )
}

fn database_sql(db: &str) -> String {
    format!(
        "SELECT d.*, SUSER_SNAME(d.owner_sid) AS owner_name FROM sys.databases d WHERE d.name = {n};\n\
         SELECT f.name, f.physical_name, f.type_desc, f.size, f.max_size, f.growth, CAST(f.is_percent_growth AS int) AS is_percent_growth, \
         ISNULL(fg.name, N'') AS filegroup, CAST(ISNULL(fg.is_default, 0) AS int) AS fg_default \
         FROM sys.master_files f LEFT JOIN {d}.sys.filegroups fg ON fg.data_space_id = f.data_space_id \
         WHERE f.database_id = DB_ID({n}) ORDER BY f.type, f.file_id;",
        n = lit(db),
        d = qi(db)
    )
}

fn login_sql(name: &str) -> String {
    format!(
        "SELECT sp.name, sp.type_desc, CAST(sp.is_disabled AS int) AS is_disabled, sp.default_database_name, sp.default_language_name, \
         CAST(sl.is_policy_checked AS int) AS policy, CAST(sl.is_expiration_checked AS int) AS expiration, \
         CONVERT(nvarchar(200), sp.sid, 1) AS sid, \
         (SELECT TOP (1) p.state FROM sys.server_permissions p WHERE p.grantee_principal_id = sp.principal_id AND p.type = 'COSQ') AS connect_state \
         FROM sys.server_principals sp LEFT JOIN sys.sql_logins sl ON sl.principal_id = sp.principal_id WHERE sp.name = {n};\n\
         SELECT r.name FROM sys.server_role_members rm JOIN sys.server_principals r ON r.principal_id = rm.role_principal_id \
         JOIN sys.server_principals m ON m.principal_id = rm.member_principal_id WHERE m.name = {n} ORDER BY r.name;",
        n = lit(name)
    )
}

fn user_sql(name: &str) -> String {
    format!(
        "SELECT u.name, u.type, u.default_schema_name, SUSER_SNAME(u.sid) AS login_name, CAST(u.authentication_type AS int) AS auth_type \
         FROM sys.database_principals u WHERE u.name = {n};\n\
         SELECT r.name FROM sys.database_role_members rm JOIN sys.database_principals r ON r.principal_id = rm.role_principal_id \
         JOIN sys.database_principals m ON m.principal_id = rm.member_principal_id WHERE m.name = {n} ORDER BY r.name;",
        n = lit(name)
    )
}

fn job_sql(name: &str) -> String {
    format!(
        "SELECT j.*, c.name AS category_name, SUSER_SNAME(j.owner_sid) AS owner_name FROM msdb.dbo.sysjobs j \
         LEFT JOIN msdb.dbo.syscategories c ON c.category_id = j.category_id WHERE j.name = {n};\n\
         SELECT s.* FROM msdb.dbo.sysjobsteps s JOIN msdb.dbo.sysjobs j ON j.job_id = s.job_id WHERE j.name = {n} ORDER BY s.step_id;\n\
         SELECT sc.* FROM msdb.dbo.sysschedules sc JOIN msdb.dbo.sysjobschedules js ON js.schedule_id = sc.schedule_id \
         JOIN msdb.dbo.sysjobs j ON j.job_id = js.job_id WHERE j.name = {n} ORDER BY sc.name;\n\
         SELECT server_name = CASE WHEN js.server_id = 0 THEN N'(local)' ELSE s.srvname END FROM msdb.dbo.sysjobservers js \
         JOIN msdb.dbo.sysjobs j ON j.job_id = js.job_id LEFT JOIN master.dbo.sysservers s ON s.srvid = js.server_id WHERE j.name = {n};",
        n = lit(name)
    )
}

// ----- Building the script ------------------------------------------------------

fn t(tables: &[Table], i: usize) -> Table {
    tables.get(i).cloned().unwrap_or_default()
}

pub fn render(obj: &ScriptObj, kind: ScriptKind, tables: &[Table], o: &Options) -> Result<String, String> {
    let date_word = |what: ObjType| match what {
        ObjType::Table => "Table",
        ObjType::View => "View",
        ObjType::Procedure => "StoredProcedure",
        ObjType::Function => "UserDefinedFunction",
    };
    Ok(match obj {
        ScriptObj::Object { db, schema, name, what } => {
            let full = two(schema, name);
            match kind {
                ScriptKind::SelectTop(n) => select_script(db, schema, name, &t(tables, 0), n),
                ScriptKind::Insert => format!("{}{}", use_db(o, db), insert_script(schema, name, &t(tables, 0))),
                ScriptKind::Update => format!("{}{}", use_db(o, db), update_script(schema, name, &t(tables, 0))),
                ScriptKind::Delete => format!("{}DELETE FROM {full}\n      WHERE <Search Conditions,,>\n{GO}", use_db(o, db)),
                ScriptKind::Execute => format!("{}{}", use_db(o, db), execute_script(schema, name, &t(tables, 0), &t(tables, 1))),
                ScriptKind::Drop => {
                    let mut s = use_db(o, db);
                    if *what == ObjType::Table && !tables.is_empty() {
                        s.push_str(&table_drop_constraints(schema, name, tables, o));
                    }
                    s.push_str(&header(o, date_word(*what), &full));
                    s.push_str(&drop_stmt(what.word(), &full, o));
                    s
                }
                ScriptKind::DropAndCreate => {
                    let mut s = use_db(o, db);
                    if *what == ObjType::Table {
                        s.push_str(&table_drop_constraints(schema, name, tables, o));
                    }
                    s.push_str(&header(o, date_word(*what), &full));
                    s.push_str(&drop_stmt(what.word(), &full, o));
                    s.push('\n');
                    let create = if *what == ObjType::Table { table_create(schema, name, tables, o)? } else { module_script(schema, name, *what, tables, ScriptKind::Create, o)? };
                    s.push_str(&create);
                    s
                }
                _ if *what == ObjType::Table => format!("{}{}", use_db(o, db), table_create(schema, name, tables, o)?),
                _ => format!("{}{}", use_db(o, db), module_script(schema, name, *what, tables, kind, o)?),
            }
        }
        ScriptObj::Index { db, schema, table, name } => {
            let ix = t(tables, 0);
            if ix.rows.is_empty() {
                return Err(format!("Index {name} no longer exists. Refresh Object Explorer."));
            }
            let is_constraint = ix.get(0, "is_primary_key") == "True" || ix.get(0, "is_primary_key") == "1" || truthy(ix.get(0, "is_unique_constraint"));
            let drop = if is_constraint {
                format!("ALTER TABLE {} DROP CONSTRAINT {}\n{GO}", two(schema, table), qi(name))
            } else {
                format!("DROP INDEX {} ON {}\n{GO}", qi(name), two(schema, table))
            };
            let mut s = use_db(o, db);
            if matches!(kind, ScriptKind::Drop | ScriptKind::DropAndCreate) {
                s.push_str(&header(o, "Index", &qi(name)));
                s.push_str(&drop);
                s.push('\n');
            }
            if kind != ScriptKind::Drop {
                s.push_str(&index_create(schema, table, &ix, 0, &t(tables, 1), o, true));
            }
            s
        }
        ScriptObj::Database { db } => match kind {
            ScriptKind::Drop => format!("USE [master]\n{GO}\n{}DROP DATABASE {}\n{GO}", header(o, "Database", &qi(db)), qi(db)),
            ScriptKind::DropAndCreate => {
                let create = database_create(db, tables, o)?;
                format!("USE [master]\n{GO}\n{}DROP DATABASE {}\n{GO}\n{}", header(o, "Database", &qi(db)), qi(db), create.trim_start_matches("USE [master]\nGO\n\n"))
            }
            _ => database_create(db, tables, o)?,
        },
        ScriptObj::Login { name } => {
            let drop = format!("{}DROP LOGIN {}\n{GO}", header(o, "Login", &qi(name)), qi(name));
            match kind {
                ScriptKind::Drop => format!("USE [master]\n{GO}\n{drop}"),
                ScriptKind::DropAndCreate => format!("USE [master]\n{GO}\n{drop}\n{}", login_create(name, tables, o)?.trim_start_matches("USE [master]\nGO\n\n")),
                _ => login_create(name, tables, o)?,
            }
        }
        ScriptObj::ServerRole { name } => {
            let drop = format!("{}DROP SERVER ROLE {}\n{GO}", header(o, "ServerRole", &qi(name)), qi(name));
            let create = || {
                let info = t(tables, 0);
                let owner = info.get(0, "owner");
                let mut s = format!("{}CREATE SERVER ROLE {}", header(o, "ServerRole", &qi(name)), qi(name));
                if !owner.is_empty() {
                    s.push_str(&format!(" AUTHORIZATION {}", qi(owner)));
                }
                s.push_str(&format!("\n{GO}"));
                let m = t(tables, 1);
                for r in 0..m.rows.len() {
                    s.push_str(&format!("\nALTER SERVER ROLE {} ADD MEMBER {}\n{GO}", qi(name), qi(m.get(r, "name"))));
                }
                s
            };
            match kind {
                ScriptKind::Drop => format!("USE [master]\n{GO}\n{drop}"),
                ScriptKind::DropAndCreate => format!("USE [master]\n{GO}\n{drop}\n{}", create()),
                _ => format!("USE [master]\n{GO}\n{}", create()),
            }
        }
        ScriptObj::User { db, name } => {
            let drop = format!("{}DROP USER {}\n{GO}", header(o, "User", &qi(name)), qi(name));
            match kind {
                ScriptKind::Drop => format!("{}{drop}", use_db(o, db)),
                ScriptKind::DropAndCreate => format!("{}{drop}\n{}", use_db(o, db), user_create(name, tables, o)),
                _ => format!("{}{}", use_db(o, db), user_create(name, tables, o)),
            }
        }
        ScriptObj::DbRole { db, name } => {
            let drop = format!("{}DROP ROLE {}\n{GO}", header(o, "DatabaseRole", &qi(name)), qi(name));
            let create = || {
                let info = t(tables, 0);
                let owner = info.get(0, "owner");
                let mut s = format!("{}CREATE ROLE {}", header(o, "DatabaseRole", &qi(name)), qi(name));
                if !owner.is_empty() {
                    s.push_str(&format!(" AUTHORIZATION {}", qi(owner)));
                }
                s.push_str(&format!("\n{GO}"));
                let m = t(tables, 1);
                for r in 0..m.rows.len() {
                    s.push_str(&format!("\nALTER ROLE {} ADD MEMBER {}\n{GO}", qi(name), qi(m.get(r, "name"))));
                }
                s
            };
            match kind {
                ScriptKind::Drop => format!("{}{drop}", use_db(o, db)),
                ScriptKind::DropAndCreate => format!("{}{drop}\n{}", use_db(o, db), create()),
                _ => format!("{}{}", use_db(o, db), create()),
            }
        }
        ScriptObj::Schema { db, name } => {
            let drop = format!("{}DROP SCHEMA {}\n{GO}", header(o, "Schema", &qi(name)), qi(name));
            let create = || {
                let info = t(tables, 0);
                let mut s = format!("{}CREATE SCHEMA {}", header(o, "Schema", &qi(name)), qi(name));
                let owner = info.get(0, "owner");
                if !owner.is_empty() {
                    s.push_str(&format!(" AUTHORIZATION {}", qi(owner)));
                }
                s.push_str(&format!("\n{GO}"));
                let ep = t(tables, 1);
                for r in 0..ep.rows.len() {
                    s.push_str(&format!(
                        "\nEXEC sys.sp_addextendedproperty @name={}, @value={} , @level0type=N'SCHEMA',@level0name={}\n{GO}",
                        lit(ep.get(r, "name")),
                        lit(ep.get(r, "value")),
                        lit(name)
                    ));
                }
                s
            };
            match kind {
                ScriptKind::Drop => format!("{}{drop}", use_db(o, db)),
                ScriptKind::DropAndCreate => format!("{}{drop}\n{}", use_db(o, db), create()),
                _ => format!("{}{}", use_db(o, db), create()),
            }
        }
        ScriptObj::Job { name } => match kind {
            ScriptKind::Drop => format!(
                "USE [msdb]\n{GO}\n{}EXEC msdb.dbo.sp_delete_job @job_name={}, @delete_unused_schedule=1\n{GO}",
                header(o, "Job", &qi(name)),
                lit(name)
            ),
            _ => job_create(name, tables, o)?,
        },
        ScriptObj::None => return Err("There is nothing to script for this item.".into()),
    })
}

fn truthy(v: &str) -> bool {
    matches!(v, "1" | "true" | "True")
}

fn drop_stmt(word: &str, full: &str, o: &Options) -> String {
    if o.check_exists && o.target_version >= 13 {
        format!("DROP {word} IF EXISTS {full}\n{GO}")
    } else {
        format!("DROP {word} {full}\n{GO}")
    }
}

/// The SSMS type spelling inside CREATE TABLE: `[nvarchar](60)`, `[decimal](18, 2)`, `[dbo].[Name]`.
pub fn bracket_type(c: &Table, r: usize) -> String {
    let ty = c.get(r, "type_name");
    if truthy(c.get(r, "is_udt")) {
        return format!("{}.{}", qi(c.get(r, "type_schema")), qi(ty));
    }
    let len: i32 = c.get(r, "max_length").parse().unwrap_or(0);
    let (p, s) = (c.get(r, "precision"), c.get(r, "scale"));
    let lower = ty.to_lowercase();
    let suffix = match lower.as_str() {
        "varchar" | "char" | "varbinary" | "binary" => if len == -1 { "(max)".to_string() } else { format!("({len})") },
        "nvarchar" | "nchar" => if len == -1 { "(max)".to_string() } else { format!("({})", len / 2) },
        "decimal" | "numeric" => format!("({p}, {s})"),
        "datetime2" | "time" | "datetimeoffset" => format!("({s})"),
        "float" if p != "53" && !p.is_empty() => format!("({p})"),
        _ => String::new(),
    };
    format!("[{ty}]{suffix}")
}

fn column_line(c: &Table, r: usize, o: &Options) -> String {
    let g = |k: &str| c.get(r, k);
    let name = qi(g("name"));
    if !g("computed").is_empty() {
        let mut s = format!("\t{name}  AS {}", g("computed"));
        if truthy(g("persisted")) {
            s.push_str(" PERSISTED");
            if !truthy(g("is_nullable")) {
                s.push_str(" NOT NULL");
            }
        }
        return s;
    }
    let mut s = format!("\t{name} {}", bracket_type(c, r));
    if o.collation && !g("collation_name").is_empty() {
        s.push_str(&format!(" COLLATE {}", g("collation_name")));
    }
    if truthy(g("is_sparse")) {
        s.push_str(" SPARSE ");
    }
    if truthy(g("is_identity")) {
        s.push_str(&format!(" IDENTITY({},{})", g("seed"), g("incr")));
        if truthy(g("id_nfr")) {
            s.push_str(" NOT FOR REPLICATION");
        }
    }
    match g("generated_always_type") {
        "1" => s.push_str(" GENERATED ALWAYS AS ROW START"),
        "2" => s.push_str(" GENERATED ALWAYS AS ROW END"),
        _ => {}
    }
    if truthy(g("is_hidden")) {
        s.push_str(" HIDDEN");
    }
    if truthy(g("is_rowguidcol")) {
        s.push_str(" ROWGUIDCOL ");
    }
    s.push_str(if truthy(g("is_nullable")) { " NULL" } else { " NOT NULL" });
    s
}

fn on_off(b: bool) -> &'static str {
    if b { "ON" } else { "OFF" }
}

/// `WITH (PAD_INDEX = OFF, ...) ON [PRIMARY]` for an index or key.
fn index_with(ix: &Table, r: usize, o: &Options, create_index: bool) -> String {
    let g = |k: &str| ix.get(r, k);
    let mut opts = vec![format!("PAD_INDEX = {}", on_off(truthy(g("is_padded")))), format!("STATISTICS_NORECOMPUTE = {}", on_off(truthy(g("no_recompute"))))];
    if create_index {
        opts.push("SORT_IN_TEMPDB = OFF".into());
    }
    if truthy(g("is_unique")) || !create_index {
        opts.push(format!("IGNORE_DUP_KEY = {}", on_off(truthy(g("ignore_dup_key")))));
    }
    if create_index {
        opts.push("DROP_EXISTING = OFF".into());
        opts.push("ONLINE = OFF".into());
    }
    opts.push(format!("ALLOW_ROW_LOCKS = {}", on_off(truthy(g("allow_row_locks")))));
    opts.push(format!("ALLOW_PAGE_LOCKS = {}", on_off(truthy(g("allow_page_locks")))));
    let ff: u32 = g("fill_factor").parse().unwrap_or(0);
    if ff > 0 && ff != 100 {
        opts.push(format!("FILLFACTOR = {ff}"));
    }
    if !g("optimize_for_sequential_key").is_empty() && o.target_version >= 15 {
        opts.push(format!("OPTIMIZE_FOR_SEQUENTIAL_KEY = {}", on_off(truthy(g("optimize_for_sequential_key")))));
    }
    if o.data_compression && matches!(g("compression"), "ROW" | "PAGE") {
        opts.push(format!("DATA_COMPRESSION = {}", g("compression")));
    }
    let space = g("data_space_name");
    let on = if space.is_empty() { String::new() } else { format!(" ON {}", qi(space)) };
    format!("WITH ({}){on}", opts.join(", "))
}

fn index_columns(cols: &Table, index_id: &str, included: bool) -> Vec<(String, bool)> {
    (0..cols.rows.len())
        .filter(|&r| cols.get(r, "index_id") == index_id && truthy(cols.get(r, "included")) == included)
        .map(|r| (cols.get(r, "name").to_string(), truthy(cols.get(r, "descending"))))
        .collect()
}

fn key_list(cols: &[(String, bool)]) -> String {
    cols.iter().map(|(c, d)| format!("\t{} {}", qi(c), if *d { "DESC" } else { "ASC" })).collect::<Vec<_>>().join(",\n")
}

/// `CREATE [UNIQUE] [NON]CLUSTERED INDEX ...` (or the ALTER TABLE ADD CONSTRAINT for keys when `standalone`).
fn index_create(schema: &str, table: &str, ix: &Table, r: usize, cols: &Table, o: &Options, standalone: bool) -> String {
    let g = |k: &str| ix.get(r, k);
    let name = g("name");
    let id = g("index_id");
    let keys = index_columns(cols, id, false);
    let incl = index_columns(cols, id, true);
    let ty = g("type_desc");
    let full = two(schema, table);
    let mut s = String::new();
    if o.ansi_padding {
        s.push_str(&format!("SET ANSI_PADDING ON\n{GO}\n"));
    }
    s.push_str(&header(o, "Index", &qi(name)));
    let pk = truthy(g("is_primary_key"));
    let uq = truthy(g("is_unique_constraint"));
    if (pk || uq) && standalone {
        let kind = if pk { "PRIMARY KEY" } else { "UNIQUE" };
        s.push_str(&format!(
            "ALTER TABLE {full} ADD  CONSTRAINT {} {kind} {ty}\n(\n{}\n){}\n{GO}",
            qi(name),
            key_list(&keys),
            index_with(ix, r, o, false)
        ));
        return s;
    }
    if ty.contains("COLUMNSTORE") {
        let list = keys.iter().chain(incl.iter()).map(|(c, _)| format!("\t{}", qi(c))).collect::<Vec<_>>().join(",\n");
        let cols_part = if ty.starts_with("CLUSTERED") { String::new() } else { format!("\n(\n{list}\n)") };
        let space = g("data_space_name");
        s.push_str(&format!(
            "CREATE {ty} INDEX {} ON {full}{cols_part}WITH (DROP_EXISTING = OFF, COMPRESSION_DELAY = 0){}\n{GO}",
            qi(name),
            if space.is_empty() { String::new() } else { format!(" ON {}", qi(space)) }
        ));
        return s;
    }
    if ty == "XML" || ty == "SPATIAL" {
        let col = keys.first().map(|(c, _)| qi(c)).unwrap_or_default();
        let word = if ty == "XML" { if g("xml_index_type") == "0" { "PRIMARY XML" } else { "XML" } } else { "SPATIAL" };
        s.push_str(&format!("CREATE {word} INDEX {} ON {full}\n(\n\t{col}\n)\n{GO}", qi(name)));
        return s;
    }
    let unique = if truthy(g("is_unique")) { "UNIQUE " } else { "" };
    s.push_str(&format!("CREATE {unique}{ty} INDEX {} ON {full}\n(\n{}\n)", qi(name), key_list(&keys)));
    if !incl.is_empty() {
        s.push_str(&format!("\nINCLUDE({}) ", incl.iter().map(|(c, _)| qi(c)).collect::<Vec<_>>().join(",")));
    }
    let filter = g("filter_definition");
    if !filter.is_empty() {
        s.push_str(&format!("\nWHERE {filter}\n"));
    }
    s.push_str(&index_with(ix, r, o, true));
    s.push_str(&format!("\n{GO}"));
    if truthy(g("is_disabled")) {
        s.push_str(&format!("\nALTER INDEX {} ON {full} DISABLE\n{GO}", qi(name)));
    }
    s
}

fn ext_prop(name: &str, value: &str, levels: &[(&str, &str)]) -> String {
    let lv: Vec<String> = levels
        .iter()
        .enumerate()
        .map(|(i, (ty, n))| format!("@level{i}type=N'{ty}',@level{i}name={}", lit(n)))
        .collect();
    format!("EXEC sys.sp_addextendedproperty @name={}, @value={} , {}\n{GO}", lit(name), lit(value), lv.join(", "))
}

fn ext_props(ep: &Table, schema: &str, kind: &str, name: &str) -> String {
    let mut s = String::new();
    for r in 0..ep.rows.len() {
        let mut levels = vec![("SCHEMA", schema), (kind, name)];
        let child = ep.get(r, "child");
        let child_type = ep.get(r, "child_type");
        if ep.get(r, "minor_id") != "0" {
            if child.is_empty() {
                continue;
            }
            levels.push((child_type, child));
        }
        s.push('\n');
        s.push_str(&ext_prop(ep.get(r, "name"), ep.get(r, "value"), &levels));
    }
    s
}

fn module_header_word(type_code: &str, what: ObjType) -> &'static str {
    match type_code.trim() {
        "V" => "View",
        "P" => "StoredProcedure",
        "TR" => "Trigger",
        "FN" | "IF" | "TF" => "UserDefinedFunction",
        _ => match what {
            ObjType::View => "View",
            ObjType::Procedure => "StoredProcedure",
            ObjType::Function => "UserDefinedFunction",
            ObjType::Table => "Table",
        },
    }
}

fn module_script(schema: &str, name: &str, what: ObjType, tables: &[Table], kind: ScriptKind, o: &Options) -> Result<String, String> {
    let m = t(tables, 0);
    if m.rows.is_empty() {
        return Err(format!("{schema}.{name} is encrypted or you lack VIEW DEFINITION permission, so it cannot be scripted."));
    }
    let def = m.get(0, "definition");
    if def.is_empty() {
        return Err(format!("{schema}.{name} is encrypted, so its text cannot be scripted."));
    }
    let def = def.trim_end().replace("\r\n", "\n");
    let body = match kind {
        ScriptKind::Alter | ScriptKind::Modify => crate::explorer::retitle(&def, "ALTER"),
        ScriptKind::CreateOrAlter => crate::explorer::as_alter(&def),
        _ => def,
    };
    let mut s = header(o, module_header_word(m.get(0, "type"), what), &two(schema, name));
    s.push_str(&format!(
        "SET ANSI_NULLS {}\n{GO}\nSET QUOTED_IDENTIFIER {}\n{GO}\n{body}\n{GO}",
        on_off(truthy(m.get(0, "ansi_nulls"))),
        on_off(truthy(m.get(0, "quoted")))
    ));
    if o.extended_properties && kind == ScriptKind::Create {
        let word = match what {
            ObjType::View => "VIEW",
            ObjType::Procedure => "PROCEDURE",
            ObjType::Function => "FUNCTION",
            ObjType::Table => "TABLE",
        };
        s.push_str(&ext_props(&t(tables, 1), schema, word, name));
    }
    if o.triggers && what == ObjType::View {
        s.push_str(&triggers_script(schema, name, &t(tables, 2), o));
    }
    Ok(s)
}

fn triggers_script(schema: &str, table: &str, tr: &Table, o: &Options) -> String {
    let mut s = String::new();
    for r in 0..tr.rows.len() {
        let def = tr.get(r, "definition").trim_end().replace("\r\n", "\n");
        s.push_str(&format!(
            "\n{}SET ANSI_NULLS {}\n{GO}\nSET QUOTED_IDENTIFIER {}\n{GO}\n{def}\n{GO}\n",
            header(o, "Trigger", &two(schema, tr.get(r, "name"))),
            on_off(truthy(tr.get(r, "ansi_nulls"))),
            on_off(truthy(tr.get(r, "quoted")))
        ));
        let state = if truthy(tr.get(r, "is_disabled")) { "DISABLE" } else { "ENABLE" };
        s.push_str(&format!("ALTER TABLE {} {state} TRIGGER {}\n{GO}", two(schema, table), qi(tr.get(r, "name"))));
    }
    s
}

/// The constraints a table DROP removes first, like SSMS's DROP To.
fn table_drop_constraints(schema: &str, name: &str, tables: &[Table], o: &Options) -> String {
    let full = two(schema, name);
    let mut s = String::new();
    let checks = t(tables, 7);
    for r in 0..checks.rows.len() {
        s.push_str(&format!("ALTER TABLE {full} DROP CONSTRAINT {}\n{GO}\n", qi(checks.get(r, "name"))));
    }
    let fks = t(tables, 5);
    for r in 0..fks.rows.len() {
        s.push_str(&format!("ALTER TABLE {full} DROP CONSTRAINT {}\n{GO}\n", qi(fks.get(r, "name"))));
    }
    let defaults = t(tables, 4);
    for r in 0..defaults.rows.len() {
        s.push_str(&format!("ALTER TABLE {full} DROP CONSTRAINT {}\n{GO}\n", qi(defaults.get(r, "name"))));
    }
    let _ = o;
    s
}

fn table_create(schema: &str, name: &str, tables: &[Table], o: &Options) -> Result<String, String> {
    let info = t(tables, 0);
    let cols = t(tables, 1);
    if info.rows.is_empty() || cols.rows.is_empty() {
        return Err(format!("Table {schema}.{name} no longer exists. Refresh Object Explorer."));
    }
    let ix = t(tables, 2);
    let ixc = t(tables, 3);
    let full = two(schema, name);
    let mut s = header(o, "Table", &full);
    s.push_str(&format!("SET ANSI_NULLS ON\n{GO}\nSET QUOTED_IDENTIFIER ON\n{GO}\n"));
    let mut lines: Vec<String> = (0..cols.rows.len()).map(|r| column_line(&cols, r, o)).collect();
    for r in 0..ix.rows.len() {
        let pk = truthy(ix.get(r, "is_primary_key"));
        let uq = truthy(ix.get(r, "is_unique_constraint"));
        if (pk && o.primary_keys) || (uq && o.unique_keys) {
            let keys = index_columns(&ixc, ix.get(r, "index_id"), false);
            let kind = if pk { "PRIMARY KEY" } else { "UNIQUE" };
            lines.push(format!(
                " CONSTRAINT {} {kind} {} \n(\n{}\n){}",
                qi(ix.get(r, "name")),
                ix.get(r, "type_desc"),
                key_list(&keys),
                index_with(&ix, r, o, false)
            ));
        }
    }
    let (ps, pe) = (info.get(0, "period_start"), info.get(0, "period_end"));
    if !ps.is_empty() && !pe.is_empty() {
        lines.push(format!("\tPERIOD FOR SYSTEM_TIME ({}, {})", qi(ps), qi(pe)));
    }
    s.push_str(&format!("CREATE TABLE {full}(\n{}\n)", lines.join(",\n")));
    if truthy(info.get(0, "is_memory_optimized")) {
        s.push_str(&format!("WITH ( MEMORY_OPTIMIZED = ON , DURABILITY = {} )", info.get(0, "durability_desc")));
    } else {
        let space = info.get(0, "data_space_name");
        if !space.is_empty() {
            s.push_str(&format!(" ON {}", qi(space)));
        }
        let lob = info.get(0, "lob_space_name");
        let has_lob = (0..cols.rows.len()).any(|r| truthy(cols.get(r, "is_lob")));
        if has_lob && !lob.is_empty() {
            s.push_str(&format!(" TEXTIMAGE_ON {}", qi(lob)));
        }
    }
    if info.get(0, "temporal_type") == "2" && !info.get(0, "hist_name").is_empty() {
        s.push_str(&format!(
            "\nWITH\n(\nSYSTEM_VERSIONING = ON (HISTORY_TABLE = {})\n)",
            two(info.get(0, "hist_schema"), info.get(0, "hist_name"))
        ));
    }
    s.push_str(&format!("\n{GO}"));
    if o.indexes {
        for r in 0..ix.rows.len() {
            if truthy(ix.get(r, "is_primary_key")) || truthy(ix.get(r, "is_unique_constraint")) {
                continue;
            }
            s.push('\n');
            s.push_str(&index_create(schema, name, &ix, r, &ixc, o, false));
        }
    }
    if o.defaults {
        let d = t(tables, 4);
        for r in 0..d.rows.len() {
            s.push_str(&format!(
                "\nALTER TABLE {full} ADD  CONSTRAINT {}  DEFAULT {} FOR {}\n{GO}",
                qi(d.get(r, "name")),
                d.get(r, "definition"),
                qi(d.get(r, "column_name"))
            ));
        }
    }
    if o.foreign_keys {
        s.push_str(&foreign_keys_script(&full, tables));
    }
    if o.check_constraints {
        let ck = t(tables, 7);
        for r in 0..ck.rows.len() {
            let check = if truthy(ck.get(r, "not_trusted")) { "NOCHECK" } else { "CHECK" };
            let cname = qi(ck.get(r, "name"));
            let nfr = if truthy(ck.get(r, "nfr")) { " NOT FOR REPLICATION" } else { "" };
            s.push_str(&format!("\nALTER TABLE {full}  WITH {check} ADD  CONSTRAINT {cname} CHECK{nfr}  ({})\n{GO}\n", ck.get(r, "definition")));
            let state = if truthy(ck.get(r, "is_disabled")) { "NOCHECK" } else { "CHECK" };
            s.push_str(&format!("ALTER TABLE {full} {state} CONSTRAINT {cname}\n{GO}"));
        }
    }
    if o.triggers {
        s.push_str(&triggers_script(schema, name, &t(tables, 8), o));
    }
    if o.extended_properties {
        s.push_str(&ext_props(&t(tables, 9), schema, "TABLE", name));
    }
    if o.permissions {
        let p = t(tables, 10);
        for r in 0..p.rows.len() {
            let col = p.get(r, "column_name");
            let col = if col.is_empty() { String::new() } else { format!(" ({})", qi(col)) };
            let (verb, with) = match p.get(r, "state_desc") {
                "GRANT_WITH_GRANT_OPTION" => ("GRANT", " WITH GRANT OPTION"),
                "DENY" => ("DENY", ""),
                _ => ("GRANT", ""),
            };
            s.push_str(&format!(
                "\n{verb} {} ON {full}{col} TO {}{with}  AS {}\n{GO}",
                p.get(r, "permission_name"),
                qi(p.get(r, "grantee")),
                qi(p.get(r, "grantor"))
            ));
        }
    }
    s.push('\n');
    Ok(s)
}

/// `ALTER TABLE ... ADD CONSTRAINT ... FOREIGN KEY` for every foreign key of the table.
pub fn foreign_keys_script(full: &str, tables: &[Table]) -> String {
    let mut s = String::new();
    let fks = t(tables, 5);
    let fkc = t(tables, 6);
    for r in 0..fks.rows.len() {
        let id = fks.get(r, "object_id");
        let pairs: Vec<(String, String)> = (0..fkc.rows.len())
            .filter(|&i| fkc.get(i, "fk_id") == id)
            .map(|i| (qi(fkc.get(i, "col")), qi(fkc.get(i, "ref_col"))))
            .collect();
        let check = if truthy(fks.get(r, "not_trusted")) { "NOCHECK" } else { "CHECK" };
        let fname = qi(fks.get(r, "name"));
        s.push_str(&format!(
            "\nALTER TABLE {full}  WITH {check} ADD  CONSTRAINT {fname} FOREIGN KEY({})\nREFERENCES {} ({})",
            pairs.iter().map(|p| p.0.clone()).collect::<Vec<_>>().join(", "),
            two(fks.get(r, "ref_schema"), fks.get(r, "ref_table")),
            pairs.iter().map(|p| p.1.clone()).collect::<Vec<_>>().join(", ")
        ));
        for (label, col) in [("ON DELETE", "on_delete"), ("ON UPDATE", "on_update")] {
            match fks.get(r, col) {
                "CASCADE" => s.push_str(&format!("\n{label} CASCADE")),
                "SET_NULL" => s.push_str(&format!("\n{label} SET NULL")),
                "SET_DEFAULT" => s.push_str(&format!("\n{label} SET DEFAULT")),
                _ => {}
            }
        }
        if truthy(fks.get(r, "nfr")) {
            s.push_str("\nNOT FOR REPLICATION ");
        }
        s.push_str(&format!("\n{GO}\n"));
        let state = if truthy(fks.get(r, "is_disabled")) { "NOCHECK" } else { "CHECK" };
        s.push_str(&format!("ALTER TABLE {full} {state} CONSTRAINT {fname}\n{GO}"));
    }
    s
}

fn usable_columns(c: &Table, skip_generated: bool) -> Vec<(String, String)> {
    (0..c.rows.len())
        .filter(|&r| !skip_generated || !(truthy(c.get(r, "is_identity")) || truthy(c.get(r, "is_computed")) || truthy(c.get(r, "is_rowversion"))))
        .map(|r| {
            (
                c.get(r, "name").to_string(),
                crate::explorer::column_type(c.get(r, "type_name"), c.get(r, "max_length"), c.get(r, "precision"), c.get(r, "scale")),
            )
        })
        .collect()
}

pub fn select_script(db: &str, schema: &str, name: &str, cols: &Table, top: u32) -> String {
    let names: Vec<String> = usable_columns(cols, false).into_iter().map(|c| qi(&c.0)).collect();
    let list = if names.is_empty() { "*".to_string() } else { names.join("\n      ,") };
    let from = format!("{}.{}.{}", qi(db), qi(schema), qi(name));
    if top == 0 {
        format!("SELECT {list}\n  FROM {from}\n{GO}")
    } else {
        format!("/****** Script for SelectTopNRows command from SQLCraft  ******/\nSELECT TOP ({top}) {list}\n  FROM {from}")
    }
}

fn insert_script(schema: &str, name: &str, cols: &Table) -> String {
    let c = usable_columns(cols, true);
    let names: Vec<String> = c.iter().map(|(n, _)| qi(n)).collect();
    let values: Vec<String> = c.iter().map(|(n, t)| format!("<{n}, {t},>")).collect();
    format!(
        "INSERT INTO {}\n           ({})\n     VALUES\n           ({})\n{GO}",
        two(schema, name),
        names.join("\n           ,"),
        values.join("\n           ,")
    )
}

fn update_script(schema: &str, name: &str, cols: &Table) -> String {
    let c = usable_columns(cols, true);
    let sets: Vec<String> = c.iter().map(|(n, t)| format!("{} = <{n}, {t},>", qi(n))).collect();
    format!("UPDATE {}\n   SET {}\n WHERE <Search Conditions,,>\n{GO}", two(schema, name), sets.join("\n      ,"))
}

fn execute_script(schema: &str, name: &str, params: &Table, info: &Table) -> String {
    let is_function = matches!(info.get(0, "type").trim(), "FN" | "FS" | "IF" | "TF");
    let decl: Vec<String> = (0..params.rows.len())
        .map(|r| {
            let ty = crate::explorer::column_type(params.get(r, "type_name"), params.get(r, "max_length"), params.get(r, "precision"), params.get(r, "scale"));
            format!("DECLARE {} {ty}", params.get(r, "name"))
        })
        .collect();
    let args: Vec<String> = (0..params.rows.len())
        .map(|r| {
            let out = if truthy(params.get(r, "is_output")) { " OUTPUT" } else { "" };
            format!("{}{out}", params.get(r, "name"))
        })
        .collect();
    let mut s = String::new();
    if is_function {
        s.push_str(&decl.join("\n"));
        s.push_str(&format!("\n\n-- TODO: Set parameter values here.\n\nSELECT {}({})\n{GO}", two(schema, name), args.join(", ")));
        return s;
    }
    s.push_str("DECLARE @RC int\n");
    for d in &decl {
        s.push_str(d);
        s.push('\n');
    }
    s.push_str(&format!("\n-- TODO: Set parameter values here.\n\nEXECUTE @RC = {} ", two(schema, name)));
    if !args.is_empty() {
        s.push_str(&format!("\n   {}", args.join("\n  ,")));
    }
    s.push_str(&format!("\n{GO}"));
    s
}

fn kb(pages: &str) -> String {
    let p: i64 = pages.parse().unwrap_or(0);
    format!("{}KB", p * 8)
}

fn database_create(db: &str, tables: &[Table], o: &Options) -> Result<String, String> {
    let d = t(tables, 0);
    if d.rows.is_empty() {
        return Err(format!("Database {db} no longer exists. Refresh Object Explorer."));
    }
    let files = t(tables, 1);
    let g = |k: &str| d.get(0, k);
    let file_spec = |r: usize| {
        let max = files.get(r, "max_size");
        let maxs = if max == "-1" || max == "268435456" { "UNLIMITED".to_string() } else { kb(max) };
        let growth = if truthy(files.get(r, "is_percent_growth")) { format!("{}%", files.get(r, "growth")) } else { kb(files.get(r, "growth")) };
        format!(
            "( NAME = {}, FILENAME = {} , SIZE = {} , MAXSIZE = {maxs} , FILEGROWTH = {growth} )",
            lit(files.get(r, "name")),
            lit(files.get(r, "physical_name")),
            kb(files.get(r, "size"))
        )
    };
    let mut s = format!("USE [master]\n{GO}\n{}CREATE DATABASE {}\n", header(o, "Database", &qi(db)), qi(db));
    s.push_str(&format!(" CONTAINMENT = {}\n", if g("containment") == "1" { "PARTIAL" } else { "NONE" }));
    let rows: Vec<usize> = (0..files.rows.len()).filter(|&r| files.get(r, "type_desc") == "ROWS").collect();
    let logs: Vec<usize> = (0..files.rows.len()).filter(|&r| files.get(r, "type_desc") == "LOG").collect();
    let mut groups: Vec<String> = Vec::new();
    for &r in &rows {
        let fg = files.get(r, "filegroup").to_string();
        if !groups.contains(&fg) {
            groups.push(fg);
        }
    }
    let mut parts = Vec::new();
    for fg in &groups {
        let specs: Vec<String> = rows.iter().filter(|&&r| files.get(r, "filegroup") == fg).map(|&r| file_spec(r)).collect();
        let head = if fg == "PRIMARY" { " ON  PRIMARY \n".to_string() } else { format!(" FILEGROUP {} \n", qi(fg)) };
        parts.push(format!("{head}{}", specs.join(",\n")));
    }
    s.push_str(&parts.join(", \n"));
    let log_specs: Vec<String> = logs.iter().map(|&r| file_spec(r)).collect();
    s.push_str(&format!("\n LOG ON \n{}\n", log_specs.join(",\n")));
    let mut with = Vec::new();
    if g("catalog_collation_type_desc") == "DATABASE_DEFAULT" {
        with.push("CATALOG_COLLATION = DATABASE_DEFAULT".to_string());
    }
    if !g("is_ledger_on").is_empty() {
        with.push(format!("LEDGER = {}", on_off(truthy(g("is_ledger_on")))));
    }
    if !with.is_empty() {
        s.push_str(&format!(" WITH {}\n", with.join(", ")));
    }
    s.push_str(GO);
    let set = |opt: &str| format!("\nALTER DATABASE {} SET {opt} \n{GO}", qi(db));
    s.push_str(&format!("\nALTER DATABASE {} SET COMPATIBILITY_LEVEL = {}\n{GO}", qi(db), g("compatibility_level")));
    s.push_str(&format!(
        "\nIF (1 = FULLTEXTSERVICEPROPERTY('IsFullTextInstalled'))\nbegin\nEXEC {}.[dbo].[sp_fulltext_database] @action = 'enable'\nend\n{GO}",
        qi(db)
    ));
    let flags = [
        ("ANSI_NULL_DEFAULT", "is_ansi_null_default_on"),
        ("ANSI_NULLS", "is_ansi_nulls_on"),
        ("ANSI_PADDING", "is_ansi_padding_on"),
        ("ANSI_WARNINGS", "is_ansi_warnings_on"),
        ("ARITHABORT", "is_arithabort_on"),
        ("AUTO_CLOSE", "is_auto_close_on"),
        ("AUTO_SHRINK", "is_auto_shrink_on"),
        ("AUTO_UPDATE_STATISTICS", "is_auto_update_stats_on"),
        ("CURSOR_CLOSE_ON_COMMIT", "is_cursor_close_on_commit_on"),
    ];
    for (opt, col) in flags {
        s.push_str(&set(&format!("{opt} {}", on_off(truthy(g(col))))));
    }
    s.push_str(&set(&format!("CURSOR_DEFAULT  {}", if truthy(g("is_local_cursor_default")) { "LOCAL" } else { "GLOBAL" })));
    for (opt, col) in [
        ("CONCAT_NULL_YIELDS_NULL", "is_concat_null_yields_null_on"),
        ("NUMERIC_ROUNDABORT", "is_numeric_roundabort_on"),
        ("QUOTED_IDENTIFIER", "is_quoted_identifier_on"),
        ("RECURSIVE_TRIGGERS", "is_recursive_triggers_on"),
    ] {
        s.push_str(&set(&format!("{opt} {}", on_off(truthy(g(col))))));
    }
    s.push_str(&set(if truthy(g("is_broker_enabled")) { " ENABLE_BROKER" } else { " DISABLE_BROKER" }));
    s.push_str(&set(&format!("AUTO_UPDATE_STATISTICS_ASYNC {}", on_off(truthy(g("is_auto_update_stats_async_on"))))));
    s.push_str(&set(&format!("DATE_CORRELATION_OPTIMIZATION {}", on_off(truthy(g("is_date_correlation_on"))))));
    s.push_str(&set(&format!("TRUSTWORTHY {}", on_off(truthy(g("is_trustworthy_on"))))));
    s.push_str(&set(&format!("ALLOW_SNAPSHOT_ISOLATION {}", on_off(truthy(g("snapshot_isolation_state")) || g("snapshot_isolation_state") == "1"))));
    s.push_str(&set(&format!("PARAMETERIZATION {}", if truthy(g("is_parameterization_forced")) { "FORCED" } else { "SIMPLE" })));
    s.push_str(&set(&format!("READ_COMMITTED_SNAPSHOT {}", on_off(truthy(g("is_read_committed_snapshot_on"))))));
    s.push_str(&set(&format!("HONOR_BROKER_PRIORITY {}", on_off(truthy(g("is_honor_broker_priority_on"))))));
    s.push_str(&set(&format!("RECOVERY {}", g("recovery_model_desc"))));
    s.push_str(&set(&format!(" {}", g("user_access_desc"))));
    s.push_str(&set(&format!("PAGE_VERIFY {}  ", g("page_verify_option_desc"))));
    s.push_str(&set(&format!("DB_CHAINING {}", on_off(truthy(g("is_db_chaining_on"))))));
    s.push_str(&set(&format!("FILESTREAM( NON_TRANSACTED_ACCESS = {} )", if g("non_transacted_access_desc").is_empty() { "OFF" } else { g("non_transacted_access_desc") })));
    s.push_str(&set(&format!("TARGET_RECOVERY_TIME = {} SECONDS", if g("target_recovery_time_in_seconds").is_empty() { "60" } else { g("target_recovery_time_in_seconds") })));
    s.push_str(&set(&format!("DELAYED_DURABILITY = {}", if g("delayed_durability_desc").is_empty() { "DISABLED" } else { g("delayed_durability_desc") })));
    if !g("is_accelerated_database_recovery_on").is_empty() {
        s.push_str(&set(&format!("ACCELERATED_DATABASE_RECOVERY = {}", on_off(truthy(g("is_accelerated_database_recovery_on"))))));
    }
    if !g("is_query_store_on").is_empty() {
        s.push_str(&set(&format!("QUERY_STORE = {}", on_off(truthy(g("is_query_store_on"))))));
    }
    s.push_str(&set(if truthy(g("is_read_only")) { " READ_ONLY" } else { " READ_WRITE" }));
    Ok(s)
}

/// A random password for scripted logins, which SSMS also creates disabled.
fn random_password() -> String {
    let mut bytes = [0u8; 24];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut bytes);
    }
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes.iter().map(|b| SET[(*b as usize) % SET.len()] as char).collect()
}

fn login_create(name: &str, tables: &[Table], o: &Options) -> Result<String, String> {
    let l = t(tables, 0);
    if l.rows.is_empty() {
        return Err(format!("Login {name} no longer exists. Refresh Object Explorer."));
    }
    let g = |k: &str| l.get(0, k);
    let windows = g("type_desc").starts_with("WINDOWS");
    let mut s = format!("USE [master]\n{GO}\n");
    let mut opts = Vec::new();
    let mut out_disabled = truthy(g("is_disabled"));
    if !windows {
        s.push_str("/* For security reasons the login is created disabled and with a random password. */\n");
        opts.push(format!("PASSWORD=N'{}'", random_password()));
        out_disabled = true;
    }
    opts.push(format!("DEFAULT_DATABASE={}", qi(g("default_database_name"))));
    if !g("default_language_name").is_empty() {
        opts.push(format!("DEFAULT_LANGUAGE={}", qi(g("default_language_name"))));
    }
    if !windows {
        opts.push(format!("CHECK_EXPIRATION={}", on_off(truthy(g("expiration")))));
        opts.push(format!("CHECK_POLICY={}", on_off(truthy(g("policy")))));
    }
    s.push_str(&header(o, "Login", &qi(name)));
    let from = if windows { " FROM WINDOWS" } else { "" };
    s.push_str(&format!("CREATE LOGIN {}{from} WITH {}\n{GO}", qi(name), opts.join(", ")));
    if out_disabled {
        s.push_str(&format!("\nALTER LOGIN {} DISABLE\n{GO}", qi(name)));
    }
    if g("connect_state") == "D" {
        s.push_str(&format!("\nDENY CONNECT SQL TO {}\n{GO}", qi(name)));
    }
    let roles = t(tables, 1);
    for r in 0..roles.rows.len() {
        s.push_str(&format!("\nALTER SERVER ROLE {} ADD MEMBER {}\n{GO}", qi(roles.get(r, "name")), qi(name)));
    }
    s.push('\n');
    Ok(s)
}

fn user_create(name: &str, tables: &[Table], o: &Options) -> String {
    let u = t(tables, 0);
    let g = |k: &str| u.get(0, k);
    let mut s = header(o, "User", &qi(name));
    let schema = g("default_schema_name");
    let with = if schema.is_empty() { String::new() } else { format!(" WITH DEFAULT_SCHEMA={}", qi(schema)) };
    let login = g("login_name");
    let stmt = match g("type").trim() {
        "U" | "G" => format!("CREATE USER {} FOR LOGIN {}{with}", qi(name), qi(if login.is_empty() { name } else { login })),
        "C" => format!("CREATE USER {} FOR CERTIFICATE <certificate>", qi(name)),
        "K" => format!("CREATE USER {} FOR ASYMMETRIC KEY <key>", qi(name)),
        "E" | "X" => format!("CREATE USER {} FROM EXTERNAL PROVIDER{with}", qi(name)),
        _ if login.is_empty() && g("auth_type") == "0" => format!("CREATE USER {} WITHOUT LOGIN{with}", qi(name)),
        _ if login.is_empty() => format!("CREATE USER {} WITH PASSWORD=N'{}'{}", qi(name), random_password(), with.replace(" WITH ", ", ")),
        _ => format!("CREATE USER {} FOR LOGIN {}{with}", qi(name), qi(login)),
    };
    s.push_str(&format!("{stmt}\n{GO}"));
    let roles = t(tables, 1);
    for r in 0..roles.rows.len() {
        s.push_str(&format!("\nALTER ROLE {} ADD MEMBER {}\n{GO}", qi(roles.get(r, "name")), qi(name)));
    }
    s.push('\n');
    s
}

fn job_create(name: &str, tables: &[Table], o: &Options) -> Result<String, String> {
    let j = t(tables, 0);
    if j.rows.is_empty() {
        return Err(format!("Job {name} no longer exists. Refresh Object Explorer."));
    }
    let g = |k: &str| j.get(0, k);
    let mut s = format!("USE [msdb]\n{GO}\n{}", header(o, "Job", &qi(name)));
    s.push_str("BEGIN TRANSACTION\nDECLARE @ReturnCode INT\nSELECT @ReturnCode = 0\n");
    let category = if g("category_name").is_empty() { "[Uncategorized (Local)]" } else { g("category_name") };
    s.push_str(&format!(
        "/****** Object:  JobCategory {}    Script Date: {} ******/\n\
         IF NOT EXISTS (SELECT name FROM msdb.dbo.syscategories WHERE name={} AND category_class=1)\nBEGIN\n\
         EXEC @ReturnCode = msdb.dbo.sp_add_category @class=N'JOB', @type=N'LOCAL', @name={}\n\
         IF (@@ERROR <> 0 OR @ReturnCode <> 0) GOTO QuitWithRollback\n\nEND\n\n",
        qi(category),
        script_date(),
        lit(category),
        lit(category)
    ));
    s.push_str(&format!(
        "DECLARE @jobId BINARY(16)\nEXEC @ReturnCode =  msdb.dbo.sp_add_job @job_name={}, \n\t\t@enabled={}, \n\t\t@notify_level_eventlog={}, \n\t\t@notify_level_email={}, \n\t\t@notify_level_netsend={}, \n\t\t@notify_level_page={}, \n\t\t@delete_level={}, \n\t\t@description={}, \n\t\t@category_name={}, \n\t\t@owner_login_name={}, @job_id = @jobId OUTPUT\nIF (@@ERROR <> 0 OR @ReturnCode <> 0) GOTO QuitWithRollback\n",
        lit(name),
        g("enabled"),
        g("notify_level_eventlog"),
        g("notify_level_email"),
        g("notify_level_netsend"),
        g("notify_level_page"),
        g("delete_level"),
        lit(g("description")),
        lit(category),
        lit(g("owner_name"))
    ));
    let steps = t(tables, 1);
    for r in 0..steps.rows.len() {
        let sg = |k: &str| steps.get(r, k);
        s.push_str(&format!(
            "/****** Object:  Step {}    Script Date: {} ******/\nEXEC @ReturnCode = msdb.dbo.sp_add_jobstep @job_id=@jobId, @step_name={}, \n\t\t@step_id={}, \n\t\t@cmdexec_success_code={}, \n\t\t@on_success_action={}, \n\t\t@on_success_step_id={}, \n\t\t@on_fail_action={}, \n\t\t@on_fail_step_id={}, \n\t\t@retry_attempts={}, \n\t\t@retry_interval={}, \n\t\t@os_run_priority={}, @subsystem={}, \n\t\t@database_name={}, \n\t\t@command={}, \n\t\t@flags={}\nIF (@@ERROR <> 0 OR @ReturnCode <> 0) GOTO QuitWithRollback\n",
            qi(sg("step_name")),
            script_date(),
            lit(sg("step_name")),
            sg("step_id"),
            sg("cmdexec_success_code"),
            sg("on_success_action"),
            sg("on_success_step_id"),
            sg("on_fail_action"),
            sg("on_fail_step_id"),
            sg("retry_attempts"),
            sg("retry_interval"),
            sg("os_run_priority"),
            lit(sg("subsystem")),
            lit(if sg("database_name").is_empty() { "master" } else { sg("database_name") }),
            lit(sg("command")),
            sg("flags")
        ));
    }
    s.push_str(&format!(
        "EXEC @ReturnCode = msdb.dbo.sp_update_job @job_id = @jobId, @start_step_id = {}\nIF (@@ERROR <> 0 OR @ReturnCode <> 0) GOTO QuitWithRollback\n",
        g("start_step_id")
    ));
    let sch = t(tables, 2);
    for r in 0..sch.rows.len() {
        let sg = |k: &str| sch.get(r, k);
        s.push_str(&format!(
            "EXEC @ReturnCode = msdb.dbo.sp_add_jobschedule @job_id=@jobId, @name={}, \n\t\t@enabled={}, \n\t\t@freq_type={}, \n\t\t@freq_interval={}, \n\t\t@freq_subday_type={}, \n\t\t@freq_subday_interval={}, \n\t\t@freq_relative_interval={}, \n\t\t@freq_recurrence_factor={}, \n\t\t@active_start_date={}, \n\t\t@active_end_date={}, \n\t\t@active_start_time={}, \n\t\t@active_end_time={}\nIF (@@ERROR <> 0 OR @ReturnCode <> 0) GOTO QuitWithRollback\n",
            lit(sg("name")),
            sg("enabled"),
            sg("freq_type"),
            sg("freq_interval"),
            sg("freq_subday_type"),
            sg("freq_subday_interval"),
            sg("freq_relative_interval"),
            sg("freq_recurrence_factor"),
            sg("active_start_date"),
            sg("active_end_date"),
            sg("active_start_time"),
            sg("active_end_time")
        ));
    }
    s.push_str(
        "EXEC @ReturnCode = msdb.dbo.sp_add_jobserver @job_id = @jobId, @server_name = N'(local)'\nIF (@@ERROR <> 0 OR @ReturnCode <> 0) GOTO QuitWithRollback\n\
         COMMIT TRANSACTION\nGOTO EndSave\nQuitWithRollback:\n    IF (@@TRANCOUNT > 0) ROLLBACK TRANSACTION\nEndSave:\nGO\n\n",
    );
    Ok(s)
}

// ----- Data (Generate Scripts: "Schema and data") ----------------------------------

/// A SELECT that turns each row of a table into an `INSERT` statement on the server,
/// so every type is written as a literal the way SSMS writes it.
pub fn data_select_sql(schema: &str, name: &str, cols: &Table) -> Option<String> {
    let mut names = Vec::new();
    let mut values = Vec::new();
    for r in 0..cols.rows.len() {
        let c = cols.get(r, "name");
        let ty = cols.get(r, "type_name").to_lowercase();
        if truthy(cols.get(r, "is_computed")) || ty == "timestamp" || ty == "rowversion" || cols.get(r, "generated_always_type").parse::<i32>().unwrap_or(0) > 0 {
            continue;
        }
        let q = qi(c);
        let expr = match ty.as_str() {
            "bit" | "tinyint" | "smallint" | "int" | "bigint" | "decimal" | "numeric" | "money" | "smallmoney" | "float" | "real" => {
                format!("CONVERT(nvarchar(100), {q}{})", if ty == "float" || ty == "real" { ", 3" } else { "" })
            }
            "datetime" | "smalldatetime" | "date" | "datetime2" | "time" | "datetimeoffset" => {
                let cast = match ty.as_str() {
                    "datetime" => "DateTime",
                    "smalldatetime" => "SmallDateTime",
                    "date" => "Date",
                    "datetime2" => "DateTime2",
                    "time" => "Time",
                    _ => "DateTimeOffset",
                };
                format!("N'CAST(N''' + CONVERT(nvarchar(50), {q}, 126) + N''' AS {cast})'")
            }
            "binary" | "varbinary" | "image" | "geography" | "geometry" => format!("CONVERT(nvarchar(max), CAST({q} AS varbinary(max)), 1)"),
            "uniqueidentifier" => format!("N'N''' + CONVERT(nvarchar(36), {q}) + N''''"),
            "hierarchyid" => format!("N'CAST(N''' + {q}.ToString() + N''' AS hierarchyid)'"),
            "varchar" | "char" | "text" => format!("N'''' + REPLACE(CAST({q} AS nvarchar(max)), N'''', N'''''') + N''''"),
            _ => format!("N'N''' + REPLACE(CAST({q} AS nvarchar(max)), N'''', N'''''') + N''''"),
        };
        names.push(q.clone());
        values.push(format!("CASE WHEN {q} IS NULL THEN N'NULL' ELSE {expr} END"));
    }
    if names.is_empty() {
        return None;
    }
    let prefix = lit(&format!("INSERT {} ({}) VALUES (", two(schema, name), names.join(", ")));
    Some(format!(
        "SELECT {prefix} + {} + N')' AS stmt FROM {} WITH (NOLOCK)",
        values.join(" + N', ' + "),
        two(schema, name)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(cols: &[&str], rows: &[&[&str]]) -> Table {
        Table {
            columns: cols.iter().map(|s| s.to_string()).collect(),
            rows: rows.iter().map(|r| r.iter().map(|v| if *v == "<null>" { None } else { Some(v.to_string()) }).collect()).collect(),
        }
    }

    fn opts() -> Options {
        Options { headers: false, ..Options::script_as() }
    }

    #[test]
    fn create_table_like_ssms() {
        let info = table(&["data_space_name", "lob_space_name", "is_memory_optimized", "temporal_type"], &[&["PRIMARY", "PRIMARY", "0", "0"]]);
        let cols = table(
            &["name", "type_name", "max_length", "precision", "scale", "is_nullable", "is_identity", "seed", "incr", "id_nfr", "is_rowguidcol", "computed", "is_udt", "is_lob"],
            &[
                &["AddressID", "int", "4", "10", "0", "0", "1", "1", "1", "1", "0", "", "0", "0"],
                &["Line", "nvarchar", "120", "0", "0", "1", "0", "", "", "", "0", "", "0", "0"],
                &["rowguid", "uniqueidentifier", "16", "0", "0", "0", "0", "", "", "", "1", "", "0", "0"],
                &["Total", "money", "8", "19", "4", "0", "0", "", "", "", "0", "([a]+[b])", "0", "0"],
            ],
        );
        let ix = table(
            &["index_id", "name", "type_desc", "is_unique", "is_primary_key", "is_unique_constraint", "is_padded", "no_recompute", "ignore_dup_key", "allow_row_locks", "allow_page_locks", "fill_factor", "optimize_for_sequential_key", "data_space_name"],
            &[&["1", "PK_Address", "CLUSTERED", "1", "1", "0", "0", "0", "0", "1", "1", "0", "0", "PRIMARY"]],
        );
        let ixc = table(&["index_id", "name", "descending", "included"], &[&["1", "AddressID", "0", "0"]]);
        let defaults = table(&["name", "column_name", "definition"], &[&["DF_rowguid", "rowguid", "(newid())"]]);
        let empty = Table::default();
        let s = table_create("Person", "Address", &[info, cols, ix, ixc, defaults, empty.clone(), empty.clone(), empty.clone(), empty.clone(), empty.clone(), empty], &opts()).unwrap();
        assert!(s.contains("CREATE TABLE [Person].[Address](\n\t[AddressID] [int] IDENTITY(1,1) NOT FOR REPLICATION NOT NULL,"), "{s}");
        assert!(s.contains("\t[Line] [nvarchar](60) NULL,"), "{s}");
        assert!(s.contains("[rowguid] [uniqueidentifier] ROWGUIDCOL  NOT NULL"), "{s}");
        assert!(s.contains("[Total]  AS ([a]+[b]),"), "{s}");
        assert!(s.contains(" CONSTRAINT [PK_Address] PRIMARY KEY CLUSTERED \n(\n\t[AddressID] ASC\n)WITH (PAD_INDEX = OFF, STATISTICS_NORECOMPUTE = OFF, IGNORE_DUP_KEY = OFF, ALLOW_ROW_LOCKS = ON, ALLOW_PAGE_LOCKS = ON, OPTIMIZE_FOR_SEQUENTIAL_KEY = OFF) ON [PRIMARY]\n) ON [PRIMARY]\nGO"), "{s}");
        assert!(s.contains("ALTER TABLE [Person].[Address] ADD  CONSTRAINT [DF_rowguid]  DEFAULT (newid()) FOR [rowguid]\nGO"), "{s}");
    }

    #[test]
    fn select_and_execute() {
        let cols = table(&["name", "type_name", "max_length", "precision", "scale"], &[&["A", "int", "4", "10", "0"], &["B", "nvarchar", "20", "0", "0"]]);
        assert_eq!(select_script("db", "dbo", "T", &cols, 1000), "/****** Script for SelectTopNRows command from SQLCraft  ******/\nSELECT TOP (1000) [A]\n      ,[B]\n  FROM [db].[dbo].[T]");
        let params = table(&["name", "type_name", "max_length", "precision", "scale", "is_output"], &[&["@Id", "int", "4", "10", "0", "0"], &["@Out", "nvarchar", "100", "0", "0", "1"]]);
        let info = table(&["type"], &[&["P "]]);
        let s = execute_script("dbo", "p", &params, &info);
        assert!(s.starts_with("DECLARE @RC int\nDECLARE @Id int\nDECLARE @Out nvarchar(50)\n\n-- TODO: Set parameter values here.\n\nEXECUTE @RC = [dbo].[p] \n   @Id\n  ,@Out OUTPUT\nGO"), "{s}");
    }

    #[test]
    fn data_select_quotes_types() {
        let cols = table(&["name", "type_name", "is_computed"], &[&["Id", "int", "0"], &["N", "nvarchar", "0"], &["D", "datetime", "0"], &["C", "int", "1"]]);
        let s = data_select_sql("dbo", "T", &cols).unwrap();
        assert!(s.starts_with("SELECT N'INSERT [dbo].[T] ([Id], [N], [D]) VALUES (' + "), "{s}");
        assert!(s.contains("AS DateTime)'"), "{s}");
        assert!(!s.contains("[C]"), "{s}");
    }
}
