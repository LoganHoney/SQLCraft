//! Security dialogs (login, user and role properties): the SQL that
//! loads each one, what the user can change, and the T-SQL that applies it.
//! Statements are built from the difference between what was loaded and
//! what is on screen, so OK only touches what changed.

use crate::db::Table;
use crate::format::{lit, qi};

// ----- Permissions ----------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum PermState {
    /// No explicit permission (or revoke it).
    None,
    #[default]
    Grant,
    WithGrant,
    Deny,
}

impl PermState {
    pub const ALL: [PermState; 4] = [PermState::Grant, PermState::WithGrant, PermState::Deny, PermState::None];

    pub fn label(self) -> &'static str {
        match self {
            PermState::None => "Revoke",
            PermState::Grant => "Grant",
            PermState::WithGrant => "With Grant",
            PermState::Deny => "Deny",
        }
    }

    /// From `sys.*_permissions.state`: G, W or D.
    fn from_code(s: &str) -> Self {
        match s {
            "G" => PermState::Grant,
            "W" => PermState::WithGrant,
            "D" => PermState::Deny,
            _ => PermState::None,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Securable {
    Server,
    Database,
    Schema(String),
    Object { schema: String, name: String },
}

impl Securable {
    pub fn class(&self) -> &'static str {
        match self {
            Securable::Server => "SERVER",
            Securable::Database => "DATABASE",
            Securable::Schema(_) => "SCHEMA",
            Securable::Object { .. } => "OBJECT",
        }
    }

    pub fn label(&self, db: &str) -> String {
        match self {
            Securable::Server => "Server".into(),
            Securable::Database => format!("Database {db}"),
            Securable::Schema(s) => format!("Schema {s}"),
            Securable::Object { schema, name } => format!("{schema}.{name}"),
        }
    }

    /// The `ON ...` clause; server and database permissions have none.
    fn on(&self) -> String {
        match self {
            Securable::Server | Securable::Database => String::new(),
            Securable::Schema(s) => format!(" ON SCHEMA::{}", qi(s)),
            Securable::Object { schema, name } => format!(" ON OBJECT::{}.{}", qi(schema), qi(name)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Perm {
    pub on: Securable,
    pub permission: String,
    pub original: PermState,
    pub state: PermState,
}

fn perm_sql(p: &Perm, grantee: &str) -> Vec<String> {
    if p.state == p.original {
        return Vec::new();
    }
    let (on, who, perm) = (p.on.on(), qi(grantee), &p.permission);
    let mut v = Vec::new();
    if p.original != PermState::None {
        let cascade = if p.original == PermState::WithGrant { " CASCADE" } else { "" };
        v.push(format!("REVOKE {perm}{on} FROM {who}{cascade}"));
    }
    match p.state {
        PermState::Grant => v.push(format!("GRANT {perm}{on} TO {who}")),
        PermState::WithGrant => v.push(format!("GRANT {perm}{on} TO {who} WITH GRANT OPTION")),
        PermState::Deny => v.push(format!("DENY {perm}{on} TO {who}")),
        PermState::None => {}
    }
    v
}

/// What the Permissions page can offer to add.
#[derive(Default, Clone)]
pub struct Choices {
    pub server: bool,
    pub schemas: Vec<String>,
    pub objects: Vec<(String, String)>,
    /// (class, permission) from `sys.fn_builtin_permissions`.
    pub builtin: Vec<(String, String)>,
}

impl Choices {
    pub fn classes(&self) -> &'static [&'static str] {
        if self.server { &["Server"] } else { &["Database", "Schema", "Object"] }
    }

    /// The securables of one class, as shown in the picker.
    pub fn targets(&self, class: usize) -> Vec<Securable> {
        match (self.server, class) {
            (true, _) => vec![Securable::Server],
            (false, 0) => vec![Securable::Database],
            (false, 1) => self.schemas.iter().cloned().map(Securable::Schema).collect(),
            _ => self.objects.iter().map(|(s, n)| Securable::Object { schema: s.clone(), name: n.clone() }).collect(),
        }
    }

    pub fn permissions(&self, class: &str) -> Vec<&str> {
        self.builtin.iter().filter(|(c, _)| c == class).map(|(_, p)| p.as_str()).collect()
    }
}

/// The "add a permission" row on the Permissions page.
#[derive(Default)]
pub struct AddPerm {
    pub class: usize,
    pub target: usize,
    pub permission: usize,
    pub state: PermState,
}

/// Adds a permission unless that securable already has it listed.
pub fn add_perm(perms: &mut Vec<Perm>, on: Securable, permission: &str, state: PermState) {
    if let Some(p) = perms.iter_mut().find(|p| p.on == on && p.permission == permission) {
        p.state = state;
    } else {
        perms.push(Perm { on, permission: permission.to_string(), original: PermState::None, state });
    }
}

// ----- Steps and scripts ------------------------------------------------------

/// One statement, run in a database (or at server level when `db` is None).
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub db: Option<String>,
    pub sql: String,
}

fn server(sql: String) -> Step {
    Step { db: None, sql }
}

fn in_db(db: &str, sql: String) -> Step {
    Step { db: Some(db.to_string()), sql }
}

/// The script shown by the Script button: `USE` blocks and `GO`, like SSMS.
pub fn script_text(steps: &[Step]) -> String {
    let mut s = String::new();
    let mut current: Option<Option<&str>> = None;
    for st in steps {
        let db = st.db.as_deref();
        if current != Some(db) {
            if current.is_some() {
                s.push('\n');
            }
            s.push_str(&format!("USE {}\nGO\n", qi(db.unwrap_or("master"))));
            current = Some(db);
        }
        s.push_str(&st.sql);
        s.push_str("\nGO\n");
    }
    s
}

/// One batch for OK. Each statement goes through its database's
/// sp_executesql (master for server-level ones, where server permissions
/// must be granted), so the Object Explorer connection keeps its database.
pub fn exec_batch(steps: &[Step]) -> String {
    let mut s = String::from("SET XACT_ABORT ON;\n");
    for st in steps {
        let db = st.db.as_deref().unwrap_or("master");
        s.push_str(&format!("EXEC {}.sys.sp_executesql {};\n", qi(db), lit(&st.sql)));
    }
    s
}

// ----- What a dialog is for ---------------------------------------------------

/// `None` names mean "New ...".
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Login(Option<String>),
    ServerRole(Option<String>),
    User { db: String, name: Option<String> },
    DbRole { db: String, name: Option<String> },
    Object { db: String, schema: String, name: String, kind: ObjKind },
    Schema { db: String, name: Option<String> },
}

impl Target {
    pub fn title(&self) -> String {
        match self {
            Target::Login(None) => "Login - New".into(),
            Target::Login(Some(n)) => format!("Login Properties - {n}"),
            Target::ServerRole(None) => "New Server Role".into(),
            Target::ServerRole(Some(n)) => format!("Server Role Properties - {n}"),
            Target::User { name: None, .. } => "Database User - New".into(),
            Target::User { name: Some(n), .. } => format!("Database User - {n}"),
            Target::DbRole { name: None, .. } => "Database Role - New".into(),
            Target::DbRole { name: Some(n), .. } => format!("Database Role Properties - {n}"),
            Target::Object { schema, name, kind, .. } => format!("{} Properties - {schema}.{name}", kind.noun()),
            Target::Schema { name: None, .. } => "Schema - New".into(),
            Target::Schema { name: Some(n), .. } => format!("Schema Properties - {n}"),
        }
    }
}

pub enum Form {
    Login(LoginForm),
    User(UserForm),
    Role(RoleForm),
    Object(ObjectForm),
    Schema(SchemaForm),
}

impl Form {
    pub fn pages(&self) -> &'static [&'static str] {
        match self {
            Form::Login(_) => &["General", "Server Roles", "User Mapping", "Securables", "Status"],
            Form::User(_) => &["General", "Owned Schemas", "Membership", "Securables"],
            Form::Role(r) if r.fixed => &["General"],
            Form::Role(_) => &["General", "Securables"],
            Form::Object(f) if f.kind == ObjKind::Table => &["General", "Permissions", "Security Predicates", "Extended Properties"],
            Form::Object(_) => &["General", "Permissions", "Extended Properties"],
            Form::Schema(_) => &["General", "Extended Properties"],
        }
    }

    pub fn steps(&self) -> Result<Vec<Step>, String> {
        match self {
            Form::Login(f) => f.steps(),
            Form::User(f) => f.steps(),
            Form::Role(f) => f.steps(),
            Form::Object(f) => f.steps(),
            Form::Schema(f) => f.steps(),
        }
    }

    /// The statements for the Script button, with any password masked so it
    /// never lands in a query window (or the auto-recover file).
    pub fn script_steps(&self) -> Result<Vec<Step>, String> {
        match self {
            Form::Login(f) => f.build(true),
            _ => self.steps(),
        }
    }

    /// True when OK would send a password to the server.
    pub fn sends_password(&self) -> bool {
        matches!(self, Form::Login(f) if !f.windows && !f.password.is_empty())
    }
}

/// Stands in for a password in scripts.
pub const MASK: &str = "********";

/// Everything the Security dialog shows: one modal at a time.
pub struct SecDialog {
    pub id: u64,
    pub server: u64,
    pub target: Target,
    pub page: usize,
    pub form: Option<Form>,
    pub loading: bool,
    pub applying: bool,
    pub error: Option<String>,
    pub add: AddPerm,
    /// Database Access: the database whose roles are listed.
    pub mapping_row: usize,
    /// Role members: the principal picked for "Add".
    pub new_member: String,
}

impl SecDialog {
    pub fn new(id: u64, server: u64, target: Target) -> Self {
        Self {
            id,
            server,
            target,
            page: 0,
            form: None,
            loading: true,
            applying: false,
            error: None,
            add: AddPerm::default(),
            mapping_row: 0,
            new_member: String::new(),
        }
    }
}

/// A checkbox that remembers how it was loaded.
#[derive(Clone, Debug)]
pub struct Member {
    pub name: String,
    pub original: bool,
    pub member: bool,
}

fn table(tables: &[Table], i: usize) -> Result<&Table, String> {
    tables.get(i).ok_or_else(|| "The server returned less information than expected. Refresh and try again.".to_string())
}

fn names(t: &Table) -> Vec<String> {
    (0..t.rows.len()).map(|r| t.get(r, "name").to_string()).collect()
}

fn members(t: &Table) -> Vec<Member> {
    (0..t.rows.len())
        .map(|r| {
            let on = t.get(r, "is_member") == "1";
            Member { name: t.get(r, "name").to_string(), original: on, member: on }
        })
        .collect()
}

fn db_perms(t: &Table) -> Vec<Perm> {
    (0..t.rows.len())
        .filter_map(|r| {
            let g = |c: &str| t.get(r, c).to_string();
            let on = match g("class_desc").as_str() {
                "DATABASE" => Securable::Database,
                "SCHEMA" => Securable::Schema(g("schema_name")),
                "OBJECT_OR_COLUMN" => Securable::Object { schema: g("object_schema"), name: g("object_name") },
                _ => return None,
            };
            let state = PermState::from_code(&g("state"));
            Some(Perm { on, permission: g("permission_name"), original: state, state })
        })
        .collect()
}

fn server_perms(t: &Table) -> Vec<Perm> {
    (0..t.rows.len())
        .map(|r| {
            let state = PermState::from_code(t.get(r, "state"));
            Perm { on: Securable::Server, permission: t.get(r, "permission_name").to_string(), original: state, state }
        })
        .collect()
}

fn builtin(t: &Table) -> Vec<(String, String)> {
    (0..t.rows.len()).map(|r| (t.get(r, "class_desc").to_string(), t.get(r, "permission_name").to_string())).collect()
}

fn objects(t: &Table) -> Vec<(String, String)> {
    (0..t.rows.len()).map(|r| (t.get(r, "schema_name").to_string(), t.get(r, "name").to_string())).collect()
}

fn role_changes(roles: &[Member], member: &str, server_role: bool) -> Vec<String> {
    let kind = if server_role { "SERVER ROLE" } else { "ROLE" };
    roles
        .iter()
        .filter(|r| r.member != r.original)
        .map(|r| format!("ALTER {kind} {} {} MEMBER {}", qi(&r.name), if r.member { "ADD" } else { "DROP" }, qi(member)))
        .collect()
}

const BUILTIN_DB: &str = "SELECT class_desc, permission_name FROM sys.fn_builtin_permissions(DEFAULT) \
     WHERE class_desc IN (N'DATABASE', N'SCHEMA', N'OBJECT') ORDER BY class_desc, permission_name;";

fn objects_sql(d: &str) -> String {
    format!(
        "SELECT s.name AS schema_name, o.name FROM {d}.sys.objects o JOIN {d}.sys.schemas s ON s.schema_id = o.schema_id \
         WHERE o.is_ms_shipped = 0 AND o.type IN ('U','V','P','FN','IF','TF','SN','SO') ORDER BY s.name, o.name;"
    )
}

fn db_perms_sql(d: &str, who: &str) -> String {
    format!(
        "SELECT p.class_desc, sc.name AS schema_name, o.name AS object_name, os.name AS object_schema, p.permission_name, p.state \
         FROM {d}.sys.database_permissions p JOIN {d}.sys.database_principals g ON g.principal_id = p.grantee_principal_id \
         LEFT JOIN {d}.sys.schemas sc ON p.class = 3 AND sc.schema_id = p.major_id \
         LEFT JOIN {d}.sys.objects o ON p.class = 1 AND o.object_id = p.major_id \
         LEFT JOIN {d}.sys.schemas os ON os.schema_id = o.schema_id \
         WHERE g.name = {who} AND p.class IN (0, 1, 3) AND p.minor_id = 0 \
         ORDER BY p.class, sc.name, os.name, o.name, p.permission_name;"
    )
}

/// The batch that loads a dialog; `parse` reads its result sets in order.
pub fn load_sql(target: &Target) -> String {
    match target {
        Target::Login(name) => login_load_sql(name.as_deref().unwrap_or("")),
        Target::User { db, name } => user_load_sql(db, name.as_deref().unwrap_or("")),
        Target::DbRole { db, name } => db_role_load_sql(db, name.as_deref().unwrap_or("")),
        Target::ServerRole(name) => server_role_load_sql(name.as_deref().unwrap_or("")),
        Target::Object { db, schema, name, kind } => object_load_sql(db, schema, name, *kind),
        Target::Schema { db, name } => schema_load_sql(db, name.as_deref().unwrap_or("")),
    }
}

pub fn parse(target: &Target, tables: &[Table]) -> Result<Form, String> {
    match target {
        Target::Login(name) => parse_login(name.as_deref(), tables).map(Form::Login),
        Target::User { db, name } => parse_user(db, name.as_deref(), tables).map(Form::User),
        Target::DbRole { db, name } => parse_role(Some(db), name.as_deref(), tables).map(Form::Role),
        Target::ServerRole(name) => parse_role(None, name.as_deref(), tables).map(Form::Role),
        Target::Object { db, schema, name, kind } => parse_object(db, schema, name, *kind, tables).map(Form::Object),
        Target::Schema { db, name } => parse_schema(db, name.as_deref(), tables).map(Form::Schema),
    }
}

// ----- Logins -----------------------------------------------------------------

pub struct Mapping {
    pub db: String,
    /// The user this login already has in the database.
    pub original_user: Option<String>,
    pub mapped: bool,
    pub user: String,
    pub original_schema: String,
    pub default_schema: String,
    pub roles: Vec<Member>,
}

impl Mapping {
    /// The database owner maps as `dbo`, which cannot be dropped or put in roles.
    pub fn is_dbo(&self) -> bool {
        self.original_user.as_deref() == Some("dbo")
    }
}

pub struct LoginForm {
    pub is_new: bool,
    pub name: String,
    pub windows: bool,
    pub type_desc: String,
    pub password: String,
    pub confirm: String,
    pub check_policy: bool,
    pub check_expiration: bool,
    pub must_change: bool,
    pub default_db: String,
    pub default_lang: String,
    pub enabled: bool,
    pub connect: bool,
    pub locked: bool,
    pub orig: LoginOrig,
    pub server_roles: Vec<Member>,
    pub mappings: Vec<Mapping>,
    pub perms: Vec<Perm>,
    pub databases: Vec<String>,
    pub languages: Vec<String>,
    pub choices: Choices,
}

#[derive(Clone, Default)]
pub struct LoginOrig {
    pub check_policy: bool,
    pub check_expiration: bool,
    pub default_db: String,
    pub default_lang: String,
    pub enabled: bool,
    /// Explicit CONNECT SQL state: G, W, D or empty.
    pub connect: String,
    pub locked: bool,
}

fn login_load_sql(name: &str) -> String {
    let n = lit(name);
    format!(
        "SET NOCOUNT ON;\n\
         SELECT sp.name, sp.type_desc, CAST(sp.is_disabled AS int) AS is_disabled, sp.default_database_name, sp.default_language_name, \
         CAST(ISNULL(sl.is_policy_checked, 0) AS int) AS is_policy_checked, CAST(ISNULL(sl.is_expiration_checked, 0) AS int) AS is_expiration_checked, \
         CAST(ISNULL(LOGINPROPERTY(sp.name, 'IsLocked'), 0) AS int) AS is_locked, \
         (SELECT TOP (1) p.state FROM sys.server_permissions p WHERE p.grantee_principal_id = sp.principal_id AND p.type = 'COSQ') AS connect_state \
         FROM sys.server_principals sp LEFT JOIN sys.sql_logins sl ON sl.principal_id = sp.principal_id WHERE sp.name = {n};\n\
         SELECT r.name, CAST(CASE WHEN EXISTS (SELECT 1 FROM sys.server_role_members m JOIN sys.server_principals p ON p.principal_id = m.member_principal_id \
           WHERE m.role_principal_id = r.principal_id AND p.name = {n}) THEN 1 ELSE 0 END AS int) AS is_member \
         FROM sys.server_principals r WHERE r.type = 'R' ORDER BY r.name;\n\
         SELECT name FROM sys.databases WHERE state = 0 AND HAS_DBACCESS(name) = 1 ORDER BY name;\n\
         SELECT name FROM sys.syslanguages ORDER BY name;\n\
         IF OBJECT_ID('tempdb..#sqlcraft_map') IS NOT NULL DROP TABLE #sqlcraft_map;\n\
         CREATE TABLE #sqlcraft_map (db sysname, user_name sysname NULL, default_schema sysname NULL, role sysname NULL, is_member int NULL);\n\
         DECLARE @sid varbinary(85) = SUSER_SID({n}), @db sysname, @proc nvarchar(300);\n\
         DECLARE sqlcraft_dbs CURSOR LOCAL FAST_FORWARD FOR SELECT name FROM sys.databases WHERE state = 0 AND HAS_DBACCESS(name) = 1 ORDER BY name;\n\
         OPEN sqlcraft_dbs; FETCH NEXT FROM sqlcraft_dbs INTO @db;\n\
         WHILE @@FETCH_STATUS = 0 BEGIN\n\
           SET @proc = QUOTENAME(@db) + N'.sys.sp_executesql';\n\
           BEGIN TRY\n\
             INSERT #sqlcraft_map EXEC @proc N'SELECT DB_NAME(), u.name, u.default_schema_name, r.name, \
               CASE WHEN rm.member_principal_id IS NULL THEN 0 ELSE 1 END \
               FROM sys.database_principals r \
               LEFT JOIN sys.database_principals u ON @sid IS NOT NULL AND u.sid = @sid AND u.type IN (''S'',''U'',''G'',''E'',''X'') \
               LEFT JOIN sys.database_role_members rm ON rm.role_principal_id = r.principal_id AND rm.member_principal_id = u.principal_id \
               WHERE r.type = ''R'' AND r.name <> N''public''', N'@sid varbinary(85)', @sid;\n\
           END TRY BEGIN CATCH END CATCH;\n\
           FETCH NEXT FROM sqlcraft_dbs INTO @db;\n\
         END;\n\
         CLOSE sqlcraft_dbs; DEALLOCATE sqlcraft_dbs;\n\
         SELECT db, user_name, default_schema, role, is_member FROM #sqlcraft_map ORDER BY db, role;\n\
         DROP TABLE #sqlcraft_map;\n\
         SELECT p.permission_name, p.state FROM sys.server_permissions p JOIN sys.server_principals g ON g.principal_id = p.grantee_principal_id \
         WHERE g.name = {n} AND p.class = 100 AND p.type <> 'COSQ' ORDER BY p.permission_name;\n\
         SELECT class_desc, permission_name FROM sys.fn_builtin_permissions(N'SERVER') WHERE permission_name <> N'CONNECT SQL' ORDER BY permission_name;"
    )
}

fn parse_login(name: Option<&str>, tables: &[Table]) -> Result<LoginForm, String> {
    let info = table(tables, 0)?;
    let is_new = name.is_none();
    if !is_new && info.rows.is_empty() {
        return Err("This login no longer exists, or you do not have permission to see it.".into());
    }
    let g = |c: &str| if is_new { String::new() } else { info.get(0, c).to_string() };
    let databases = names(table(tables, 2)?);
    let languages = names(table(tables, 3)?);
    let map = table(tables, 4)?;
    let mut mappings: Vec<Mapping> = Vec::new();
    for r in 0..map.rows.len() {
        let db = map.get(r, "db").to_string();
        if mappings.last().is_none_or(|m| m.db != db) {
            let user = map.get(r, "user_name").to_string();
            let schema = map.get(r, "default_schema").to_string();
            let original_user = (!user.is_empty()).then(|| user.clone());
            mappings.push(Mapping {
                db: db.clone(),
                mapped: original_user.is_some(),
                original_user,
                user,
                original_schema: schema.clone(),
                default_schema: schema,
                roles: Vec::new(),
            });
        }
        let on = map.get(r, "is_member") == "1";
        let role = map.get(r, "role").to_string();
        if let Some(m) = mappings.last_mut() {
            m.roles.push(Member { name: role, original: on, member: on });
        }
    }
    let orig = LoginOrig {
        check_policy: is_new || g("is_policy_checked") == "1",
        check_expiration: g("is_expiration_checked") == "1",
        default_db: if is_new { "master".into() } else { g("default_database_name") },
        default_lang: g("default_language_name"),
        enabled: is_new || g("is_disabled") != "1",
        connect: g("connect_state"),
        locked: g("is_locked") == "1",
    };
    let type_desc = g("type_desc");
    Ok(LoginForm {
        is_new,
        name: name.unwrap_or("").to_string(),
        windows: type_desc.starts_with("WINDOWS"),
        type_desc,
        password: String::new(),
        confirm: String::new(),
        check_policy: orig.check_policy,
        check_expiration: orig.check_expiration,
        must_change: false,
        default_db: orig.default_db.clone(),
        default_lang: orig.default_lang.clone(),
        enabled: orig.enabled,
        connect: orig.connect != "D",
        locked: orig.locked,
        server_roles: members(table(tables, 1)?),
        mappings,
        perms: server_perms(table(tables, 5)?),
        choices: Choices { server: true, builtin: builtin(table(tables, 6)?), ..Default::default() },
        databases,
        languages,
        orig,
    })
}

impl LoginForm {
    pub fn steps(&self) -> Result<Vec<Step>, String> {
        self.build(false)
    }

    fn build(&self, mask: bool) -> Result<Vec<Step>, String> {
        let password = if mask { lit(MASK) } else { lit(&self.password) };
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Enter a login name.".into());
        }
        let n = qi(name);
        let sql_login = !self.windows;
        if sql_login && self.password != self.confirm {
            return Err("The password and confirmation password do not match.".into());
        }
        if sql_login && self.is_new && self.password.is_empty() {
            return Err("Enter a password for the new SQL Server login.".into());
        }
        if self.must_change && !(self.check_policy && self.check_expiration) {
            return Err("\"Ask for a new password at next sign-in\" needs a strong password and an expiring password.".into());
        }
        let on_off = |b: bool| if b { "ON" } else { "OFF" };
        let mut steps = Vec::new();
        if self.is_new {
            let mut opts = Vec::new();
            if sql_login {
                opts.push(format!("PASSWORD = {password}{}", if self.must_change { " MUST_CHANGE" } else { "" }));
            }
            if !self.default_db.is_empty() {
                opts.push(format!("DEFAULT_DATABASE = {}", qi(&self.default_db)));
            }
            if !self.default_lang.is_empty() {
                opts.push(format!("DEFAULT_LANGUAGE = {}", qi(&self.default_lang)));
            }
            if sql_login {
                opts.push(format!("CHECK_EXPIRATION = {}", on_off(self.check_expiration)));
                opts.push(format!("CHECK_POLICY = {}", on_off(self.check_policy)));
            }
            let from = if self.windows { " FROM WINDOWS" } else { "" };
            let with = if opts.is_empty() { String::new() } else { format!(" WITH {}", opts.join(", ")) };
            steps.push(server(format!("CREATE LOGIN {n}{from}{with}")));
            if !self.enabled {
                steps.push(server(format!("ALTER LOGIN {n} DISABLE")));
            }
            if !self.connect {
                steps.push(server(format!("DENY CONNECT SQL TO {n}")));
            }
        } else {
            let o = &self.orig;
            let unlock = o.locked && !self.locked;
            if unlock && self.password.is_empty() && sql_login {
                // Turning the policy off and on again clears the lockout without a new password.
                steps.push(server(format!("ALTER LOGIN {n} WITH CHECK_POLICY = OFF")));
                if self.check_policy {
                    steps.push(server(format!("ALTER LOGIN {n} WITH CHECK_POLICY = ON")));
                }
            }
            let mut opts = Vec::new();
            if sql_login && !self.password.is_empty() {
                let extra = match (self.must_change, unlock) {
                    (true, true) => " MUST_CHANGE UNLOCK",
                    (true, false) => " MUST_CHANGE",
                    (false, true) => " UNLOCK",
                    (false, false) => "",
                };
                opts.push(format!("PASSWORD = {password}{extra}"));
            }
            if self.default_db != o.default_db && !self.default_db.is_empty() {
                opts.push(format!("DEFAULT_DATABASE = {}", qi(&self.default_db)));
            }
            if self.default_lang != o.default_lang && !self.default_lang.is_empty() {
                opts.push(format!("DEFAULT_LANGUAGE = {}", qi(&self.default_lang)));
            }
            if sql_login && self.check_expiration != o.check_expiration {
                opts.push(format!("CHECK_EXPIRATION = {}", on_off(self.check_expiration)));
            }
            let policy_done = unlock && self.password.is_empty();
            if sql_login && self.check_policy != o.check_policy && !policy_done {
                opts.push(format!("CHECK_POLICY = {}", on_off(self.check_policy)));
            }
            if !opts.is_empty() {
                steps.push(server(format!("ALTER LOGIN {n} WITH {}", opts.join(", "))));
            }
            if self.enabled != o.enabled {
                steps.push(server(format!("ALTER LOGIN {n} {}", if self.enabled { "ENABLE" } else { "DISABLE" })));
            }
            let was_connect = o.connect != "D";
            if self.connect != was_connect {
                steps.push(server(format!("{} CONNECT SQL TO {n}", if self.connect { "GRANT" } else { "DENY" })));
            }
        }
        steps.extend(role_changes(&self.server_roles, name, true).into_iter().map(server));
        for m in &self.mappings {
            let user = if m.user.trim().is_empty() { name } else { m.user.trim() };
            let u = qi(user);
            match (&m.original_user, m.mapped) {
                (None, true) => {
                    let schema = if m.default_schema.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" WITH DEFAULT_SCHEMA = {}", qi(m.default_schema.trim()))
                    };
                    steps.push(in_db(&m.db, format!("CREATE USER {u} FOR LOGIN {n}{schema}")));
                }
                (Some(orig), false) if !m.is_dbo() => {
                    steps.push(in_db(&m.db, format!("DROP USER {}", qi(orig))));
                    continue;
                }
                (Some(_), true) if m.default_schema.trim() != m.original_schema && !m.default_schema.trim().is_empty() && !m.is_dbo() => {
                    steps.push(in_db(&m.db, format!("ALTER USER {u} WITH DEFAULT_SCHEMA = {}", qi(m.default_schema.trim()))));
                }
                _ => {}
            }
            if m.mapped && !m.is_dbo() {
                steps.extend(role_changes(&m.roles, user, false).into_iter().map(|s| in_db(&m.db, s)));
            }
        }
        for p in &self.perms {
            steps.extend(perm_sql(p, name).into_iter().map(server));
        }
        if mask && steps.iter().any(|s| s.sql.contains(MASK)) {
            steps.insert(0, server(format!("-- Replace {MASK} with the password before running this script.")));
        }
        Ok(steps)
    }
}

// ----- Database users ---------------------------------------------------------

pub struct UserForm {
    pub is_new: bool,
    pub db: String,
    pub name: String,
    pub with_login: bool,
    pub login: String,
    pub type_desc: String,
    pub default_schema: String,
    pub original_schema: String,
    pub logins: Vec<String>,
    pub owned_schemas: Vec<Member>,
    pub roles: Vec<Member>,
    pub perms: Vec<Perm>,
    pub choices: Choices,
}

fn user_load_sql(db: &str, name: &str) -> String {
    let (d, n) = (qi(db), lit(name));
    format!(
        "SET NOCOUNT ON;\n\
         SELECT u.name, u.type_desc, u.default_schema_name, sp.name AS login_name FROM {d}.sys.database_principals u \
         LEFT JOIN sys.server_principals sp ON sp.sid = u.sid WHERE u.name = {n} AND u.type <> 'R';\n\
         SELECT s.name, CAST(CASE WHEN o.name = {n} THEN 1 ELSE 0 END AS int) AS is_member FROM {d}.sys.schemas s \
         JOIN {d}.sys.database_principals o ON o.principal_id = s.principal_id ORDER BY s.name;\n\
         SELECT r.name, CAST(CASE WHEN EXISTS (SELECT 1 FROM {d}.sys.database_role_members m JOIN {d}.sys.database_principals p ON p.principal_id = m.member_principal_id \
           WHERE m.role_principal_id = r.principal_id AND p.name = {n}) THEN 1 ELSE 0 END AS int) AS is_member \
         FROM {d}.sys.database_principals r WHERE r.type = 'R' AND r.name <> N'public' ORDER BY r.name;\n\
         {perms}\n\
         SELECT name FROM sys.server_principals WHERE type IN ('S','U','G','E','X') AND name NOT LIKE N'##%' ORDER BY name;\n\
         {objects}\n\
         {BUILTIN_DB}",
        perms = db_perms_sql(&d, &n),
        objects = objects_sql(&d)
    )
}

fn parse_user(db: &str, name: Option<&str>, tables: &[Table]) -> Result<UserForm, String> {
    let info = table(tables, 0)?;
    let is_new = name.is_none();
    if !is_new && info.rows.is_empty() {
        return Err("This user no longer exists, or you do not have permission to see it.".into());
    }
    let g = |c: &str| if is_new { String::new() } else { info.get(0, c).to_string() };
    let owned = members(table(tables, 1)?);
    let schemas: Vec<String> = owned.iter().map(|m| m.name.clone()).collect();
    let schema = if is_new { "dbo".to_string() } else { g("default_schema_name") };
    let login = g("login_name");
    Ok(UserForm {
        is_new,
        db: db.to_string(),
        name: name.unwrap_or("").to_string(),
        with_login: is_new || !login.is_empty(),
        login,
        type_desc: g("type_desc"),
        original_schema: schema.clone(),
        default_schema: schema,
        owned_schemas: owned,
        roles: members(table(tables, 2)?),
        perms: db_perms(table(tables, 3)?),
        logins: names(table(tables, 4)?),
        choices: Choices {
            server: false,
            schemas,
            objects: objects(table(tables, 5)?),
            builtin: builtin(table(tables, 6)?),
        },
    })
}

impl UserForm {
    pub fn steps(&self) -> Result<Vec<Step>, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Enter a user name.".into());
        }
        if self.is_new && self.with_login && self.login.trim().is_empty() {
            return Err("Choose the login this user belongs to.".into());
        }
        let u = qi(name);
        let db = &self.db;
        let schema = self.default_schema.trim();
        let mut steps = Vec::new();
        if self.is_new {
            let from = if self.with_login { format!(" FOR LOGIN {}", qi(self.login.trim())) } else { " WITHOUT LOGIN".to_string() };
            let with = if schema.is_empty() { String::new() } else { format!(" WITH DEFAULT_SCHEMA = {}", qi(schema)) };
            steps.push(in_db(db, format!("CREATE USER {u}{from}{with}")));
        } else if schema != self.original_schema && !schema.is_empty() {
            steps.push(in_db(db, format!("ALTER USER {u} WITH DEFAULT_SCHEMA = {}", qi(schema))));
        }
        for s in self.owned_schemas.iter().filter(|s| s.member && !s.original) {
            steps.push(in_db(db, format!("ALTER AUTHORIZATION ON SCHEMA::{} TO {u}", qi(&s.name))));
        }
        steps.extend(role_changes(&self.roles, name, false).into_iter().map(|s| in_db(db, s)));
        for p in &self.perms {
            steps.extend(perm_sql(p, name).into_iter().map(|s| in_db(db, s)));
        }
        Ok(steps)
    }
}

// ----- Roles (database and server) ---------------------------------------------

pub struct RoleForm {
    pub is_new: bool,
    /// `None` for a server role.
    pub db: Option<String>,
    pub name: String,
    pub fixed: bool,
    pub owner: String,
    pub original_owner: String,
    pub members: Vec<String>,
    pub original_members: Vec<String>,
    /// Who can be added as a member or made the owner.
    pub candidates: Vec<String>,
    pub perms: Vec<Perm>,
    pub choices: Choices,
}

fn db_role_load_sql(db: &str, name: &str) -> String {
    let (d, n) = (qi(db), lit(name));
    format!(
        "SET NOCOUNT ON;\n\
         SELECT r.name, o.name AS owner, CAST(r.is_fixed_role AS int) AS is_fixed FROM {d}.sys.database_principals r \
         LEFT JOIN {d}.sys.database_principals o ON o.principal_id = r.owning_principal_id WHERE r.type = 'R' AND r.name = {n};\n\
         SELECT p.name FROM {d}.sys.database_role_members m JOIN {d}.sys.database_principals r ON r.principal_id = m.role_principal_id \
         JOIN {d}.sys.database_principals p ON p.principal_id = m.member_principal_id WHERE r.name = {n} ORDER BY p.name;\n\
         SELECT name FROM {d}.sys.database_principals WHERE type IN ('S','U','G','E','X','R','C','K') \
         AND name NOT IN (N'public', N'guest', N'INFORMATION_SCHEMA', N'sys') AND name <> {n} ORDER BY name;\n\
         {perms}\n\
         SELECT name FROM {d}.sys.schemas ORDER BY name;\n\
         {objects}\n\
         {BUILTIN_DB}",
        perms = db_perms_sql(&d, &n),
        objects = objects_sql(&d)
    )
}

fn server_role_load_sql(name: &str) -> String {
    let n = lit(name);
    format!(
        "SET NOCOUNT ON;\n\
         SELECT r.name, o.name AS owner, CAST(r.is_fixed_role AS int) AS is_fixed FROM sys.server_principals r \
         LEFT JOIN sys.server_principals o ON o.principal_id = r.owning_principal_id WHERE r.type = 'R' AND r.name = {n};\n\
         SELECT p.name FROM sys.server_role_members m JOIN sys.server_principals r ON r.principal_id = m.role_principal_id \
         JOIN sys.server_principals p ON p.principal_id = m.member_principal_id WHERE r.name = {n} ORDER BY p.name;\n\
         SELECT name FROM sys.server_principals WHERE type IN ('S','U','G','E','X','R','C','K') \
         AND name NOT LIKE N'##%' AND name <> N'public' AND name <> {n} ORDER BY name;\n\
         SELECT p.permission_name, p.state FROM sys.server_permissions p JOIN sys.server_principals g ON g.principal_id = p.grantee_principal_id \
         WHERE g.name = {n} AND p.class = 100 ORDER BY p.permission_name;\n\
         SELECT class_desc, permission_name FROM sys.fn_builtin_permissions(N'SERVER') ORDER BY permission_name;"
    )
}

fn parse_role(db: Option<&String>, name: Option<&str>, tables: &[Table]) -> Result<RoleForm, String> {
    let info = table(tables, 0)?;
    let is_new = name.is_none();
    if !is_new && info.rows.is_empty() {
        return Err("This role no longer exists, or you do not have permission to see it.".into());
    }
    let g = |c: &str| if is_new { String::new() } else { info.get(0, c).to_string() };
    let members = names(table(tables, 1)?);
    let candidates = names(table(tables, 2)?);
    let (perms, choices) = match db {
        Some(_) => (
            db_perms(table(tables, 3)?),
            Choices {
                server: false,
                schemas: names(table(tables, 4)?),
                objects: objects(table(tables, 5)?),
                builtin: builtin(table(tables, 6)?),
            },
        ),
        None => (
            server_perms(table(tables, 3)?),
            Choices { server: true, builtin: builtin(table(tables, 4)?), ..Default::default() },
        ),
    };
    Ok(RoleForm {
        is_new,
        db: db.cloned(),
        name: name.unwrap_or("").to_string(),
        fixed: g("is_fixed") == "1" || name == Some("public"),
        owner: g("owner"),
        original_owner: g("owner"),
        original_members: members.clone(),
        members,
        candidates,
        perms,
        choices,
    })
}

impl RoleForm {
    pub fn steps(&self) -> Result<Vec<Step>, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Enter a role name.".into());
        }
        let r = qi(name);
        let (kind, class) = if self.db.is_some() { ("ROLE", "ROLE") } else { ("SERVER ROLE", "SERVER ROLE") };
        let wrap = |sql: String| match &self.db {
            Some(db) => in_db(db, sql),
            None => server(sql),
        };
        let owner = self.owner.trim();
        let mut steps = Vec::new();
        if self.is_new {
            let auth = if owner.is_empty() { String::new() } else { format!(" AUTHORIZATION {}", qi(owner)) };
            steps.push(wrap(format!("CREATE {kind} {r}{auth}")));
        } else if !self.fixed && owner != self.original_owner && !owner.is_empty() {
            steps.push(wrap(format!("ALTER AUTHORIZATION ON {class}::{r} TO {}", qi(owner))));
        }
        for m in self.members.iter().filter(|m| !self.original_members.contains(m)) {
            steps.push(wrap(format!("ALTER {kind} {r} ADD MEMBER {}", qi(m))));
        }
        for m in self.original_members.iter().filter(|m| !self.members.contains(m)) {
            steps.push(wrap(format!("ALTER {kind} {r} DROP MEMBER {}", qi(m))));
        }
        if !self.fixed {
            for p in &self.perms {
                steps.extend(perm_sql(p, name).into_iter().map(&wrap));
            }
        }
        Ok(steps)
    }
}

// ----- Tables, views, procedures and functions -----------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObjKind {
    Table,
    View,
    Procedure,
    Function,
}

impl ObjKind {
    pub fn noun(self) -> &'static str {
        match self {
            ObjKind::Table => "Table",
            ObjKind::View => "View",
            ObjKind::Procedure => "Procedure",
            ObjKind::Function => "Function",
        }
    }

    /// `@level1type` for the extended property procedures.
    fn level1(self) -> &'static str {
        match self {
            ObjKind::Table => "TABLE",
            ObjKind::View => "VIEW",
            ObjKind::Procedure => "PROCEDURE",
            ObjKind::Function => "FUNCTION",
        }
    }

    /// `sys.objects.type` codes, as a T-SQL list.
    fn types(self) -> &'static str {
        match self {
            ObjKind::Table => "'U'",
            ObjKind::View => "'V'",
            ObjKind::Procedure => "'P','PC','X','RF'",
            ObjKind::Function => "'FN','IF','TF','FS','FT','AF'",
        }
    }
}

/// Permissions that mean something for this kind of object.
fn applies(kind: ObjKind, table_valued: bool, permission: &str) -> bool {
    const ANY: &[&str] = &["ALTER", "CONTROL", "TAKE OWNERSHIP", "VIEW DEFINITION"];
    const DATA: &[&str] = &["SELECT", "INSERT", "UPDATE", "DELETE", "REFERENCES"];
    if ANY.contains(&permission) {
        return true;
    }
    match kind {
        ObjKind::Table | ObjKind::View => DATA.contains(&permission) || permission == "VIEW CHANGE TRACKING",
        ObjKind::Procedure => permission == "EXECUTE",
        ObjKind::Function if table_valued => DATA.contains(&permission),
        ObjKind::Function => permission == "EXECUTE" || permission == "REFERENCES",
    }
}

/// One explicit permission on the object, for one user or role.
#[derive(Clone, Debug)]
pub struct ObjPerm {
    pub grantee: String,
    pub grantor: String,
    pub perm: Perm,
}

/// A row-level security predicate on a table (read-only).
#[derive(Clone, Debug)]
pub struct RowFilter {
    pub policy: String,
    pub kind: String,
    pub operation: String,
    pub predicate: String,
    pub enabled: bool,
}

/// An extended property; `original` is `None` for one added in the dialog.
#[derive(Clone, Debug)]
pub struct ExtProp {
    pub name: String,
    pub original: Option<String>,
    pub value: String,
    pub delete: bool,
}

pub struct ObjectForm {
    pub kind: ObjKind,
    pub db: String,
    pub schema: String,
    pub name: String,
    /// (label, value) rows for the General page.
    pub general: Vec<(&'static str, String)>,
    pub perms: Vec<ObjPerm>,
    /// Column-level permissions exist but are not listed.
    pub column_perms: usize,
    /// Users and roles that can be granted permissions.
    pub principals: Vec<String>,
    /// Permissions that apply to this object.
    pub builtin: Vec<String>,
    pub filters: Vec<RowFilter>,
    pub props: Vec<ExtProp>,
}

/// Runs in the object's database so OBJECTPROPERTY and the catalog views
/// see it. `@t` is filled in with the kind's type codes.
const OBJECT_LOAD: &str = "SET NOCOUNT ON;
DECLARE @id int = (SELECT o.object_id FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id
    WHERE s.name = @s AND o.name = @n AND o.type IN (@t));
SELECT s.name AS schema_name, o.name, o.type_desc, COALESCE(op.name, so.name) AS owner,
    CONVERT(varchar(19), o.create_date, 120) AS created, CONVERT(varchar(19), o.modify_date, 120) AS modified,
    CAST(o.is_ms_shipped AS int) AS is_system,
    CAST(m.uses_ansi_nulls AS int) AS ansi_nulls, CAST(m.uses_quoted_identifier AS int) AS quoted_identifier,
    CAST(m.is_schema_bound AS int) AS schema_bound, CAST(m.is_recompiled AS int) AS recompile,
    CAST(m.null_on_null_input AS int) AS null_on_null, CAST(m.execute_as_principal_id AS int) AS execute_as, ep.name AS execute_as_name,
    CAST(OBJECTPROPERTY(@id, N'IsEncrypted') AS int) AS encrypted, CAST(v.with_check_option AS int) AS check_option,
    CAST(t.uses_ansi_nulls AS int) AS table_ansi_nulls, t.lock_escalation_desc, CAST(t.is_replicated AS int) AS replicated,
    OBJECTPROPERTY(@id, N'TableTemporalType') AS temporal, OBJECTPROPERTY(@id, N'TableIsMemoryOptimized') AS memory_optimized,
    OBJECTPROPERTY(@id, N'ExecIsStartup') AS startup,
    (SELECT SUM(p.rows) FROM sys.partitions p WHERE p.object_id = @id AND p.index_id IN (0, 1)) AS row_count,
    (SELECT SUM(a.total_pages) * 8 FROM sys.partitions p JOIN sys.allocation_units a
        ON (a.type IN (1, 3) AND a.container_id = p.hobt_id) OR (a.type = 2 AND a.container_id = p.partition_id)
        WHERE p.object_id = @id) AS space_kb
FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id
LEFT JOIN sys.sql_modules m ON m.object_id = o.object_id
LEFT JOIN sys.views v ON v.object_id = o.object_id
LEFT JOIN sys.tables t ON t.object_id = o.object_id
LEFT JOIN sys.database_principals op ON op.principal_id = o.principal_id
LEFT JOIN sys.database_principals so ON so.principal_id = s.principal_id
LEFT JOIN sys.database_principals ep ON ep.principal_id = m.execute_as_principal_id
WHERE o.object_id = @id;
SELECT g.name AS grantee, gr.name AS grantor, p.permission_name, p.state, p.minor_id
FROM sys.database_permissions p
JOIN sys.database_principals g ON g.principal_id = p.grantee_principal_id
LEFT JOIN sys.database_principals gr ON gr.principal_id = p.grantor_principal_id
WHERE p.class = 1 AND p.major_id = @id ORDER BY g.name, p.permission_name;
SELECT name FROM sys.database_principals WHERE type IN ('S','U','G','E','X','R','C','K')
    AND is_fixed_role = 0 AND name NOT IN (N'dbo', N'guest', N'sys', N'INFORMATION_SCHEMA') ORDER BY name;
SELECT permission_name FROM sys.fn_builtin_permissions(N'OBJECT') ORDER BY permission_name;
IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL
    EXEC sp_executesql N'SELECT ps.name + N''.'' + sp.name AS policy, p.predicate_type_desc, p.operation_desc, p.predicate_definition, CAST(sp.is_enabled AS int) AS is_enabled
        FROM sys.security_predicates p JOIN sys.security_policies sp ON sp.object_id = p.object_id
        JOIN sys.schemas ps ON ps.schema_id = sp.schema_id WHERE p.target_object_id = @id ORDER BY policy, p.security_predicate_id', N'@id int', @id = @id;
ELSE
    SELECT CAST(NULL AS nvarchar(300)) AS policy, CAST(NULL AS nvarchar(60)) AS predicate_type_desc, CAST(NULL AS nvarchar(60)) AS operation_desc,
        CAST(NULL AS nvarchar(max)) AS predicate_definition, 0 AS is_enabled WHERE 1 = 0;
SELECT name, CONVERT(nvarchar(4000), value) AS value FROM sys.extended_properties
WHERE class = 1 AND major_id = @id AND minor_id = 0 ORDER BY name;";

fn object_load_sql(db: &str, schema: &str, name: &str, kind: ObjKind) -> String {
    format!(
        "EXEC {}.sys.sp_executesql {}, N'@s sysname, @n sysname', @s = {}, @n = {};",
        qi(db),
        lit(&OBJECT_LOAD.replace("@t", kind.types())),
        lit(schema),
        lit(name)
    )
}

fn yes_no(v: &str) -> String {
    match v {
        "1" => "Yes".into(),
        "0" => "No".into(),
        _ => "Unknown".into(),
    }
}

/// `execute_as_principal_id`: NULL is the caller, -2 the owner.
fn runs_as(id: &str, name: &str) -> String {
    match id {
        "" => "The caller".into(),
        "-2" => "The owner".into(),
        _ if !name.is_empty() => name.to_string(),
        _ => "Unknown".into(),
    }
}

/// 2048 -> "2.0 MB".
fn size_kb(kb: &str) -> String {
    let Ok(kb) = kb.parse::<f64>() else { return "Unknown".into() };
    if kb < 1024.0 {
        format!("{kb:.0} KB")
    } else if kb < 1024.0 * 1024.0 {
        format!("{:.1} MB", kb / 1024.0)
    } else {
        format!("{:.2} GB", kb / (1024.0 * 1024.0))
    }
}

/// `SQL_TABLE_VALUED_FUNCTION` -> "SQL table-valued function".
fn type_text(type_desc: &str) -> String {
    let s = type_desc.to_lowercase().replace('_', " ").replace("table valued", "table-valued");
    s.replacen("sql ", "SQL ", 1).replacen("clr ", "CLR ", 1)
}

fn general_rows(kind: ObjKind, db: &str, g: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("Name", g("name")),
        ("Schema", g("schema_name")),
        ("Owner", g("owner")),
        ("Database", db.to_string()),
        ("Created", g("created")),
        ("Last changed", g("modified")),
        ("Built in (system object)", yes_no(&g("is_system"))),
    ];
    match kind {
        ObjKind::Table => {
            let rows_text = if g("row_count").is_empty() { "Unknown".into() } else { g("row_count") };
            let temporal = match g("temporal").as_str() {
                "0" => "No".into(),
                "1" => "This is a history table".into(),
                "2" => "Yes".into(),
                _ => "Unknown".into(),
            };
            rows.extend([
                ("Rows", rows_text),
                ("Space used", size_kb(&g("space_kb"))),
                ("Keeps history (system-versioned)", temporal),
                ("Kept in memory (memory-optimized)", yes_no(&g("memory_optimized"))),
                ("Lock escalation", g("lock_escalation_desc").to_lowercase()),
                ("Replicated", yes_no(&g("replicated"))),
                ("ANSI NULLs when created", yes_no(&g("table_ansi_nulls"))),
            ]);
        }
        ObjKind::View => rows.extend([
            ("Definition hidden (encrypted)", yes_no(&g("encrypted"))),
            ("Bound to its tables (schema binding)", yes_no(&g("schema_bound"))),
            ("Rows must match the view (check option)", yes_no(&g("check_option"))),
            ("ANSI NULLs when created", yes_no(&g("ansi_nulls"))),
            ("Quoted identifiers when created", yes_no(&g("quoted_identifier"))),
        ]),
        ObjKind::Procedure => rows.extend([
            ("Type", type_text(&g("type_desc"))),
            ("Runs as", runs_as(&g("execute_as"), &g("execute_as_name"))),
            ("Definition hidden (encrypted)", yes_no(&g("encrypted"))),
            ("New plan every run (recompile)", yes_no(&g("recompile"))),
            ("Runs when the server starts", yes_no(&g("startup"))),
            ("ANSI NULLs when created", yes_no(&g("ansi_nulls"))),
            ("Quoted identifiers when created", yes_no(&g("quoted_identifier"))),
        ]),
        ObjKind::Function => rows.extend([
            ("Type", type_text(&g("type_desc"))),
            ("Runs as", runs_as(&g("execute_as"), &g("execute_as_name"))),
            ("Definition hidden (encrypted)", yes_no(&g("encrypted"))),
            ("Bound to its tables (schema binding)", yes_no(&g("schema_bound"))),
            ("NULL in gives NULL out (skips the body)", yes_no(&g("null_on_null"))),
            ("ANSI NULLs when created", yes_no(&g("ansi_nulls"))),
            ("Quoted identifiers when created", yes_no(&g("quoted_identifier"))),
        ]),
    }
    rows
}

fn parse_object(db: &str, schema: &str, name: &str, kind: ObjKind, tables: &[Table]) -> Result<ObjectForm, String> {
    let info = table(tables, 0)?;
    if info.rows.is_empty() {
        let noun = kind.noun().to_lowercase();
        return Err(format!("This {noun} no longer exists, or you do not have permission to see it."));
    }
    let g = |c: &str| info.get(0, c).to_string();
    let general = general_rows(kind, db, &g);
    let type_desc = g("type_desc");
    let table_valued = type_desc.contains("TABLE_VALUED");
    let p = table(tables, 1)?;
    let mut perms = Vec::new();
    let mut column_perms = 0;
    for r in 0..p.rows.len() {
        if p.get(r, "minor_id") != "0" {
            column_perms += 1;
            continue;
        }
        let state = PermState::from_code(p.get(r, "state"));
        perms.push(ObjPerm {
            grantee: p.get(r, "grantee").to_string(),
            grantor: p.get(r, "grantor").to_string(),
            perm: Perm {
                on: Securable::Object { schema: schema.to_string(), name: name.to_string() },
                permission: p.get(r, "permission_name").to_string(),
                original: state,
                state,
            },
        });
    }
    let principals = names(table(tables, 2)?);
    let b = table(tables, 3)?;
    let builtin = (0..b.rows.len())
        .map(|r| b.get(r, "permission_name").to_string())
        .filter(|p| applies(kind, table_valued, p))
        .collect();
    let f = table(tables, 4)?;
    let filters = (0..f.rows.len())
        .map(|r| RowFilter {
            policy: f.get(r, "policy").to_string(),
            kind: f.get(r, "predicate_type_desc").to_lowercase().replace('_', " "),
            operation: f.get(r, "operation_desc").to_lowercase().replace('_', " "),
            predicate: f.get(r, "predicate_definition").to_string(),
            enabled: f.get(r, "is_enabled") == "1",
        })
        .collect();
    let e = table(tables, 5)?;
    let props = (0..e.rows.len())
        .map(|r| {
            let value = e.get(r, "value").to_string();
            ExtProp { name: e.get(r, "name").to_string(), original: Some(value.clone()), value, delete: false }
        })
        .collect();
    Ok(ObjectForm {
        kind,
        db: db.to_string(),
        schema: schema.to_string(),
        name: name.to_string(),
        general,
        perms,
        column_perms,
        principals,
        builtin,
        filters,
        props,
    })
}

impl ObjectForm {
    /// The permission picked first in "Add a permission".
    pub fn usual_permission(&self) -> &str {
        if self.builtin.iter().any(|p| p == "SELECT") { "SELECT" } else { "EXECUTE" }
    }

    /// Adds a permission for `grantee` unless it is already listed.
    pub fn add_perm(&mut self, grantee: &str, permission: &str, state: PermState) {
        if let Some(p) = self.perms.iter_mut().find(|p| p.grantee == grantee && p.perm.permission == permission) {
            p.perm.state = state;
            return;
        }
        self.perms.push(ObjPerm {
            grantee: grantee.to_string(),
            grantor: String::new(),
            perm: Perm {
                on: Securable::Object { schema: self.schema.clone(), name: self.name.clone() },
                permission: permission.to_string(),
                original: PermState::None,
                state,
            },
        });
    }

    pub fn steps(&self) -> Result<Vec<Step>, String> {
        let mut steps = Vec::new();
        for p in &self.perms {
            steps.extend(perm_sql(&p.perm, &p.grantee).into_iter().map(|sql| in_db(&self.db, sql)));
        }
        let mut seen: Vec<&str> = Vec::new();
        for p in self.props.iter().filter(|p| !(p.delete && p.original.is_none())) {
            let name = p.name.trim();
            if name.is_empty() {
                return Err("Every extended property needs a name.".into());
            }
            if seen.contains(&name) {
                return Err(format!("There are two extended properties called \"{name}\"."));
            }
            seen.push(name);
        }
        let target = format!(
            "@level0type = N'SCHEMA', @level0name = {}, @level1type = N'{}', @level1name = {}",
            lit(&self.schema),
            self.kind.level1(),
            lit(&self.name)
        );
        for p in &self.props {
            let name = lit(p.name.trim());
            let sql = match (&p.original, p.delete) {
                (None, true) => continue,
                (Some(_), true) => format!("EXEC sys.sp_dropextendedproperty @name = {name}, {target}"),
                (None, false) => format!("EXEC sys.sp_addextendedproperty @name = {name}, @value = {}, {target}", lit(&p.value)),
                (Some(v), false) if *v != p.value => {
                    format!("EXEC sys.sp_updateextendedproperty @name = {name}, @value = {}, {target}", lit(&p.value))
                }
                _ => continue,
            };
            steps.push(in_db(&self.db, sql));
        }
        Ok(steps)
    }
}

// ----- Schemas -------------------------------------------------------------------

/// Schema Properties / Schema - New: name, owner and extended properties.
pub struct SchemaForm {
    pub db: String,
    pub original: Option<String>,
    pub name: String,
    pub original_owner: String,
    pub owner: String,
    /// Users and roles that can own the schema.
    pub principals: Vec<String>,
    pub props: Vec<ExtProp>,
}

fn schema_load_sql(db: &str, name: &str) -> String {
    let sql = "SELECT s.name, USER_NAME(s.principal_id) AS owner FROM sys.schemas s WHERE s.name = @n;
SELECT name FROM sys.database_principals WHERE type IN ('S', 'U', 'G', 'R', 'A', 'E', 'X', 'C', 'K') AND name NOT IN ('guest', 'INFORMATION_SCHEMA', 'sys', 'public') ORDER BY name;
SELECT ep.name, CAST(ep.value AS nvarchar(max)) AS value FROM sys.extended_properties ep WHERE ep.class = 3 AND ep.major_id = SCHEMA_ID(@n) ORDER BY ep.name;";
    format!("EXEC {}.sys.sp_executesql {}, N'@n sysname', @n = {};", qi(db), lit(sql), lit(name))
}

fn parse_schema(db: &str, name: Option<&str>, tables: &[Table]) -> Result<SchemaForm, String> {
    let info = table(tables, 0)?;
    if name.is_some() && info.rows.is_empty() {
        return Err("This schema no longer exists, or you do not have permission to see it.".into());
    }
    let owner = info.get(0, "owner").to_string();
    let e = table(tables, 2)?;
    let props = (0..e.rows.len())
        .map(|r| {
            let value = e.get(r, "value").to_string();
            ExtProp { name: e.get(r, "name").to_string(), original: Some(value.clone()), value, delete: false }
        })
        .collect();
    Ok(SchemaForm {
        db: db.to_string(),
        original: name.map(str::to_string),
        name: name.unwrap_or("").to_string(),
        original_owner: owner.clone(),
        owner,
        principals: names(table(tables, 1)?),
        props,
    })
}

impl SchemaForm {
    pub fn steps(&self) -> Result<Vec<Step>, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Enter a schema name.".into());
        }
        let mut steps = Vec::new();
        match &self.original {
            None => {
                let auth = if self.owner.trim().is_empty() { String::new() } else { format!(" AUTHORIZATION {}", qi(self.owner.trim())) };
                steps.push(in_db(&self.db, format!("CREATE SCHEMA {}{auth}", qi(name))));
            }
            Some(_) if self.owner.trim() != self.original_owner && !self.owner.trim().is_empty() => {
                steps.push(in_db(&self.db, format!("ALTER AUTHORIZATION ON SCHEMA::{} TO {}", qi(name), qi(self.owner.trim()))));
            }
            Some(_) => {}
        }
        let target = format!("@level0type = N'SCHEMA', @level0name = {}", lit(name));
        for p in &self.props {
            let pname = p.name.trim();
            if pname.is_empty() && !p.delete {
                return Err("Every extended property needs a name.".into());
            }
            let n = lit(pname);
            let sql = match (&p.original, p.delete) {
                (None, true) => continue,
                (Some(_), true) => format!("EXEC sys.sp_dropextendedproperty @name = {n}, {target}"),
                (None, false) => format!("EXEC sys.sp_addextendedproperty @name = {n}, @value = {}, {target}", lit(&p.value)),
                (Some(v), false) if *v != p.value => format!("EXEC sys.sp_updateextendedproperty @name = {n}, @value = {}, {target}", lit(&p.value)),
                _ => continue,
            };
            steps.push(in_db(&self.db, sql));
        }
        Ok(steps)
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

    fn login_tables() -> Vec<Table> {
        vec![
            t(
                &["name", "type_desc", "is_disabled", "default_database_name", "default_language_name", "is_policy_checked", "is_expiration_checked", "is_locked", "connect_state"],
                &[&["app", "SQL_LOGIN", "0", "master", "us_english", "1", "0", "1", "G"]],
            ),
            t(&["name", "is_member"], &[&["public", "1"], &["sysadmin", "0"], &["dbcreator", "1"]]),
            t(&["name"], &[&["master"], &["Sales"]]),
            t(&["name"], &[&["us_english"]]),
            t(
                &["db", "user_name", "default_schema", "role", "is_member"],
                &[
                    &["Sales", "app", "dbo", "db_datareader", "1"],
                    &["Sales", "app", "dbo", "db_datawriter", "0"],
                    &["Shop", "", "", "db_datareader", "0"],
                ],
            ),
            t(&["permission_name", "state"], &[&["VIEW SERVER STATE", "W"]]),
            t(&["class_desc", "permission_name"], &[&["SERVER", "VIEW ANY DATABASE"]]),
        ]
    }

    #[test]
    fn new_sql_login() {
        let mut f = parse_login(None, &login_tables()[1..].iter().cloned().fold(vec![t(&["name"], &[])], |mut v, x| {
            v.push(x);
            v
        }))
        .unwrap();
        f.name = "web".into();
        f.password = "It's 9!".into();
        f.confirm = "It's 9!".into();
        f.mappings[1].mapped = true;
        f.mappings[1].roles[0].member = true;
        let steps = f.steps().unwrap();
        assert_eq!(
            steps[0].sql,
            "CREATE LOGIN [web] WITH PASSWORD = N'It''s 9!', DEFAULT_DATABASE = [master], CHECK_EXPIRATION = OFF, CHECK_POLICY = ON"
        );
        assert!(steps.contains(&in_db("Shop", "CREATE USER [web] FOR LOGIN [web]".into())), "{steps:?}");
        assert!(steps.contains(&in_db("Shop", "ALTER ROLE [db_datareader] ADD MEMBER [web]".into())), "{steps:?}");
    }

    #[test]
    fn edit_login() {
        let mut f = parse_login(Some("app"), &login_tables()).unwrap();
        assert!(f.locked && f.connect && f.mappings[0].mapped && !f.mappings[1].mapped);
        assert!(f.steps().unwrap().is_empty(), "no edits, no statements");
        f.locked = false;
        f.enabled = false;
        f.server_roles[2].member = false;
        f.mappings[0].roles[1].member = true;
        f.perms[0].state = PermState::Deny;
        let s: Vec<String> = f.steps().unwrap().into_iter().map(|s| s.sql).collect();
        assert_eq!(
            s,
            [
                "ALTER LOGIN [app] WITH CHECK_POLICY = OFF",
                "ALTER LOGIN [app] WITH CHECK_POLICY = ON",
                "ALTER LOGIN [app] DISABLE",
                "ALTER SERVER ROLE [dbcreator] DROP MEMBER [app]",
                "ALTER ROLE [db_datawriter] ADD MEMBER [app]",
                "REVOKE VIEW SERVER STATE FROM [app] CASCADE",
                "DENY VIEW SERVER STATE TO [app]",
            ]
        );
    }

    #[test]
    fn unmap_drops_user_but_not_dbo() {
        let mut f = parse_login(Some("app"), &login_tables()).unwrap();
        f.mappings[0].mapped = false;
        assert_eq!(f.steps().unwrap(), vec![in_db("Sales", "DROP USER [app]".into())]);
        f.mappings[0].original_user = Some("dbo".into());
        assert!(f.steps().unwrap().is_empty());
    }

    #[test]
    fn mismatched_password() {
        let mut f = parse_login(Some("app"), &login_tables()).unwrap();
        f.password = "a".into();
        assert!(f.steps().is_err());
        f.confirm = "a".into();
        assert_eq!(f.steps().unwrap()[0].sql, "ALTER LOGIN [app] WITH PASSWORD = N'a'");
    }

    #[test]
    fn script_masks_password() {
        let mut f = parse_login(Some("app"), &login_tables()).unwrap();
        f.password = "S3cret!".into();
        f.confirm = "S3cret!".into();
        let script = script_text(&Form::Login(f).script_steps().unwrap());
        assert!(!script.contains("S3cret!"), "{script}");
        assert!(script.contains("PASSWORD = N'********'"), "{script}");
    }

    #[test]
    fn scripts() {
        let steps = vec![server("CREATE LOGIN [a]".into()), in_db("x]y", "CREATE USER [a] FOR LOGIN [a]".into())];
        assert_eq!(script_text(&steps), "USE [master]\nGO\nCREATE LOGIN [a]\nGO\n\nUSE [x]]y]\nGO\nCREATE USER [a] FOR LOGIN [a]\nGO\n");
        assert_eq!(
            exec_batch(&steps),
            "SET XACT_ABORT ON;\nEXEC [master].sys.sp_executesql N'CREATE LOGIN [a]';\nEXEC [x]]y].sys.sp_executesql N'CREATE USER [a] FOR LOGIN [a]';\n"
        );
    }

    #[test]
    fn user_and_role() {
        let tables = vec![
            t(&["name"], &[]),
            t(&["name", "is_member"], &[&["dbo", "0"], &["sales", "0"]]),
            t(&["name", "is_member"], &[&["db_owner", "0"]]),
            t(&["class_desc", "schema_name", "object_name", "object_schema", "permission_name", "state"], &[]),
            t(&["name"], &[&["app"]]),
            t(&["schema_name", "name"], &[&["sales", "Orders"]]),
            t(&["class_desc", "permission_name"], &[&["OBJECT", "SELECT"]]),
        ];
        let mut u = parse_user("Shop", None, &tables).unwrap();
        u.name = "app".into();
        u.login = "app".into();
        u.owned_schemas[1].member = true;
        add_perm(&mut u.perms, u.choices.targets(2)[0].clone(), "SELECT", PermState::Grant);
        let s: Vec<String> = u.steps().unwrap().into_iter().map(|s| s.sql).collect();
        assert_eq!(
            s,
            [
                "CREATE USER [app] FOR LOGIN [app] WITH DEFAULT_SCHEMA = [dbo]",
                "ALTER AUTHORIZATION ON SCHEMA::[sales] TO [app]",
                "GRANT SELECT ON OBJECT::[sales].[Orders] TO [app]",
            ]
        );

        let role = RoleForm {
            is_new: false,
            db: None,
            name: "ops".into(),
            fixed: false,
            owner: "sa".into(),
            original_owner: "sa".into(),
            members: vec!["b".into()],
            original_members: vec!["a".into()],
            candidates: vec![],
            perms: vec![],
            choices: Choices::default(),
        };
        let s: Vec<String> = role.steps().unwrap().into_iter().map(|s| s.sql).collect();
        assert_eq!(s, ["ALTER SERVER ROLE [ops] ADD MEMBER [b]", "ALTER SERVER ROLE [ops] DROP MEMBER [a]"]);
    }

    fn object_tables(info: &[(&str, &str)], builtin: &[&str]) -> Vec<Table> {
        let cols: Vec<&str> = info.iter().map(|(c, _)| *c).collect();
        let vals: Vec<&str> = info.iter().map(|(_, v)| *v).collect();
        let builtin: Vec<&[&str]> = builtin.iter().map(std::slice::from_ref).collect();
        vec![
            t(&cols, &[&vals]),
            t(
                &["grantee", "grantor", "permission_name", "state", "minor_id"],
                &[&["app_read", "dbo", "SELECT", "G", "0"], &["clerk", "dbo", "SELECT", "G", "2"]],
            ),
            t(&["name"], &[&["app_read"], &["clerk"], &["public"]]),
            t(&["permission_name"], &builtin),
            t(&["policy", "predicate_type_desc", "operation_desc", "predicate_definition", "is_enabled"], &[]),
            t(&["name", "value"], &[&["MS_Description", "Orders view"], &["Owner team", "Sales"]]),
        ]
    }

    const BUILTIN: &[&str] = &["ALTER", "DELETE", "EXECUTE", "RECEIVE", "SELECT", "VIEW DEFINITION"];

    fn view_tables() -> Vec<Table> {
        object_tables(
            &[
                ("schema_name", "dbo"),
                ("name", "vOrders"),
                ("type_desc", "VIEW"),
                ("owner", "dbo"),
                ("created", "2026-11-05 08:29:00"),
                ("is_system", "0"),
                ("ansi_nulls", "1"),
                ("encrypted", "0"),
            ],
            BUILTIN,
        )
    }

    #[test]
    fn view_parse() {
        let f = parse_object("Shop", "dbo", "vOrders", ObjKind::View, &view_tables()).unwrap();
        assert_eq!(f.perms.len(), 1);
        assert_eq!(f.column_perms, 1);
        assert_eq!(f.general[0], ("Name", "vOrders".to_string()));
        assert!(f.general.contains(&("ANSI NULLs when created", "Yes".to_string())));
        assert!(f.general.contains(&("Quoted identifiers when created", "Unknown".to_string())));
        assert_eq!(f.builtin, ["ALTER", "DELETE", "SELECT", "VIEW DEFINITION"]);
        assert_eq!(f.usual_permission(), "SELECT");
        assert!(f.steps().unwrap().is_empty());
        let mut gone = view_tables();
        gone[0].rows.clear();
        let e = parse_object("Shop", "dbo", "vOrders", ObjKind::View, &gone).err().unwrap();
        assert!(e.starts_with("This view no longer exists"), "{e}");
    }

    #[test]
    fn view_steps() {
        let mut f = parse_object("Shop", "dbo", "vOrders", ObjKind::View, &view_tables()).unwrap();
        f.perms[0].perm.state = PermState::Deny;
        f.add_perm("clerk", "SELECT", PermState::WithGrant);
        f.props[0].value = "Open orders".into();
        f.props[1].delete = true;
        f.props.push(ExtProp { name: "Note".into(), original: None, value: "it's new".into(), delete: false });
        f.props.push(ExtProp { name: "".into(), original: None, value: "".into(), delete: true });
        let sql: Vec<String> = f.steps().unwrap().into_iter().map(|s| s.sql).collect();
        let on = "@level0type = N'SCHEMA', @level0name = N'dbo', @level1type = N'VIEW', @level1name = N'vOrders'";
        assert_eq!(
            sql,
            vec![
                "REVOKE SELECT ON OBJECT::[dbo].[vOrders] FROM [app_read]".to_string(),
                "DENY SELECT ON OBJECT::[dbo].[vOrders] TO [app_read]".to_string(),
                "GRANT SELECT ON OBJECT::[dbo].[vOrders] TO [clerk] WITH GRANT OPTION".to_string(),
                format!("EXEC sys.sp_updateextendedproperty @name = N'MS_Description', @value = N'Open orders', {on}"),
                format!("EXEC sys.sp_dropextendedproperty @name = N'Owner team', {on}"),
                format!("EXEC sys.sp_addextendedproperty @name = N'Note', @value = N'it''s new', {on}"),
            ]
        );
        f.props.push(ExtProp { name: "Note".into(), original: None, value: "x".into(), delete: false });
        assert!(f.steps().is_err());
    }

    #[test]
    fn procedure_properties() {
        let tables = object_tables(
            &[("schema_name", "app"), ("name", "GetOrders"), ("type_desc", "SQL_STORED_PROCEDURE"), ("execute_as", "-2"), ("startup", "0")],
            BUILTIN,
        );
        let mut f = parse_object("Shop", "app", "GetOrders", ObjKind::Procedure, &tables).unwrap();
        assert_eq!(f.builtin, ["ALTER", "EXECUTE", "VIEW DEFINITION"]);
        assert_eq!(f.usual_permission(), "EXECUTE");
        assert!(f.general.contains(&("Type", "SQL stored procedure".to_string())));
        assert!(f.general.contains(&("Runs as", "The owner".to_string())));
        assert!(f.general.contains(&("Runs when the server starts", "No".to_string())));
        f.add_perm("public", "EXECUTE", PermState::Grant);
        f.props[0].delete = true;
        let sql: Vec<String> = f.steps().unwrap().into_iter().map(|s| s.sql).collect();
        assert_eq!(sql[0], "GRANT EXECUTE ON OBJECT::[app].[GetOrders] TO [public]");
        assert!(sql[1].ends_with("@level1type = N'PROCEDURE', @level1name = N'GetOrders'"), "{}", sql[1]);
        assert_eq!(Form::Object(f).pages().len(), 3);
    }

    #[test]
    fn table_and_function_properties() {
        let tables = object_tables(
            &[("name", "Orders"), ("type_desc", "USER_TABLE"), ("row_count", "1200"), ("space_kb", "3072"), ("temporal", "2"), ("lock_escalation_desc", "TABLE")],
            BUILTIN,
        );
        let f = parse_object("Shop", "dbo", "Orders", ObjKind::Table, &tables).unwrap();
        assert!(f.general.contains(&("Rows", "1200".to_string())));
        assert!(f.general.contains(&("Space used", "3.0 MB".to_string())));
        assert!(f.general.contains(&("Keeps history (system-versioned)", "Yes".to_string())));
        assert!(f.general.contains(&("Lock escalation", "table".to_string())));
        assert_eq!(Form::Object(f).pages()[2], "Security Predicates");

        let tvf = object_tables(&[("name", "fnOpen"), ("type_desc", "SQL_INLINE_TABLE_VALUED_FUNCTION"), ("execute_as", "")], BUILTIN);
        let f = parse_object("Shop", "dbo", "fnOpen", ObjKind::Function, &tvf).unwrap();
        assert_eq!(f.builtin, ["ALTER", "DELETE", "SELECT", "VIEW DEFINITION"]);
        assert!(f.general.contains(&("Type", "SQL inline table-valued function".to_string())));
        assert!(f.general.contains(&("Runs as", "The caller".to_string())));
        let scalar = object_tables(&[("name", "fnTax"), ("type_desc", "SQL_SCALAR_FUNCTION")], BUILTIN);
        let f = parse_object("Shop", "dbo", "fnTax", ObjKind::Function, &scalar).unwrap();
        assert_eq!(f.builtin, ["ALTER", "EXECUTE", "VIEW DEFINITION"]);
    }

    #[test]
    fn object_load_quotes_names() {
        let sql = object_load_sql("My ]DB", "dbo", "it's", ObjKind::Function);
        assert!(sql.starts_with("EXEC [My ]]DB].sys.sp_executesql N'SET NOCOUNT ON;"), "{sql}");
        assert!(sql.ends_with("@s = N'dbo', @n = N'it''s';"), "{sql}");
        assert!(sql.contains("N''''.''''"), "{sql}");
        assert!(sql.contains("o.type IN (''FN'',''IF'',''TF'',''FS'',''FT'',''AF'')"), "{sql}");
        assert!(!sql.contains("@t"), "{sql}");
    }
}
