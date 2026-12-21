//! Object Explorer tree: what each node is, the SQL that lists its
//! children, and how a fetched table turns into child nodes. The folders
//! and their order follow SSMS 22.

use crate::db::Table;
use crate::format::{lit, qi};
use crate::icons::Icon;

/// Folders whose children are a plain list of names from one query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    // Server level
    Credentials,
    CryptographicProviders,
    Audits,
    ServerAuditSpecs,
    BackupDevices,
    Endpoints,
    LinkedServers,
    ServerTriggers,
    XeSessions,
    ErrorLogs,
    Alerts,
    Operators,
    Proxies,
    AvailabilityGroups,
    Snapshots,
    // Database level
    Diagrams,
    FileTables,
    ExternalTables,
    GraphTables,
    ExternalDataSources,
    ExternalFileFormats,
    Synonyms,
    DbTriggers,
    Assemblies,
    UserDataTypes,
    TableTypes,
    ClrTypes,
    XmlSchemas,
    Rules,
    Defaults,
    PlanGuides,
    Sequences,
    MessageTypes,
    Contracts,
    Queues,
    Services,
    Routes,
    RemoteBindings,
    BrokerPriorities,
    FullTextCatalogs,
    PartitionSchemes,
    PartitionFunctions,
    FullTextStoplists,
    AsymmetricKeys,
    Certificates,
    SymmetricKeys,
    ColumnMasterKeys,
    ColumnEncryptionKeys,
    DbAuditSpecs,
    SecurityPolicies,
    AppRoles,
    SystemDataTypes,
    // Under a table or view
    Constraints,
    Statistics,
    Parameters,
}

impl List {
    pub fn icon(self) -> Icon {
        use List::*;
        match self {
            Credentials => Icon::Credential,
            ColumnMasterKeys | ColumnEncryptionKeys | SymmetricKeys | AsymmetricKeys => Icon::Key,
            Certificates => Icon::Certificate,
            LinkedServers => Icon::LinkedServer,
            Endpoints => Icon::Endpoint,
            ErrorLogs => Icon::Log,
            Alerts => Icon::Alert,
            Operators | Proxies => Icon::Operator,
            Snapshots => Icon::Snapshot,
            FileTables | ExternalTables | GraphTables => Icon::Table,
            Synonyms => Icon::Synonym,
            ServerTriggers | DbTriggers => Icon::Trigger,
            Assemblies => Icon::Assembly,
            UserDataTypes | TableTypes | ClrTypes | XmlSchemas | SystemDataTypes => Icon::Type,
            Sequences => Icon::Sequence,
            Constraints => Icon::Constraint,
            Statistics => Icon::Statistic,
            Parameters | Rules | Defaults => Icon::Column,
            AppRoles => Icon::AppRole,
            _ => Icon::Page,
        }
    }

    /// `name` (and optionally `detail`) for each child.
    fn sql(self, db: Option<&str>, obj: Option<&str>) -> String {
        use List::*;
        let d = db.map(qi).unwrap_or_default();
        let o = obj.unwrap_or("NULL");
        let objs = |types: &str| {
            format!(
                "SELECT s.name + N'.' + o.name AS name FROM {d}.sys.objects o JOIN {d}.sys.schemas s ON s.schema_id = o.schema_id \
                 WHERE o.type IN ({types}) AND o.is_ms_shipped = 0 ORDER BY s.name, o.name"
            )
        };
        let tables = |cond: &str| {
            format!(
                "SELECT s.name + N'.' + t.name AS name FROM {d}.sys.tables t JOIN {d}.sys.schemas s ON s.schema_id = t.schema_id \
                 WHERE {cond} ORDER BY s.name, t.name"
            )
        };
        let named = |view: &str| format!("SELECT name FROM {d}.sys.{view} ORDER BY name");
        match self {
            Credentials => "SELECT name, credential_identity AS detail FROM sys.credentials ORDER BY name".into(),
            CryptographicProviders => "SELECT name FROM sys.cryptographic_providers ORDER BY name".into(),
            Audits => "SELECT name FROM sys.server_audits ORDER BY name".into(),
            ServerAuditSpecs => "SELECT name FROM sys.server_audit_specifications ORDER BY name".into(),
            BackupDevices => "SELECT name FROM sys.backup_devices ORDER BY name".into(),
            Endpoints => "SELECT name FROM sys.endpoints ORDER BY name".into(),
            LinkedServers => "SELECT name FROM sys.servers WHERE is_linked = 1 ORDER BY name".into(),
            ServerTriggers => "SELECT name FROM sys.server_triggers ORDER BY name".into(),
            XeSessions => "SELECT name FROM sys.server_event_sessions ORDER BY name".into(),
            ErrorLogs => "SET NOCOUNT ON; DECLARE @l TABLE (n int, d nvarchar(40), s bigint); INSERT @l EXEC master.sys.xp_enumerrorlogs; \
                 SELECT CASE n WHEN 0 THEN N'Current - ' ELSE N'Archive #' + CAST(n AS nvarchar(5)) + N' - ' END + d AS name FROM @l ORDER BY n"
                .into(),
            Alerts => "SELECT name FROM msdb.dbo.sysalerts ORDER BY name".into(),
            Operators => "SELECT name FROM msdb.dbo.sysoperators ORDER BY name".into(),
            Proxies => "SELECT name FROM msdb.dbo.sysproxies ORDER BY name".into(),
            AvailabilityGroups => "SELECT name FROM sys.availability_groups ORDER BY name".into(),
            Snapshots => "SELECT name FROM sys.databases WHERE source_database_id IS NOT NULL ORDER BY name".into(),
            Diagrams => format!("IF OBJECT_ID(N'{}.dbo.sysdiagrams') IS NOT NULL EXEC (N'SELECT name FROM {}.dbo.sysdiagrams ORDER BY name')", d.replace('\'', "''"), d.replace('\'', "''")),
            FileTables => tables("t.is_filetable = 1"),
            ExternalTables => tables("t.is_external = 1"),
            GraphTables => tables("(t.is_node = 1 OR t.is_edge = 1)"),
            ExternalDataSources => named("external_data_sources"),
            ExternalFileFormats => named("external_file_formats"),
            Synonyms => objs("'SN'"),
            DbTriggers => format!("SELECT name FROM {d}.sys.triggers WHERE parent_class = 0 ORDER BY name"),
            Assemblies => format!("SELECT name FROM {d}.sys.assemblies WHERE is_user_defined = 1 ORDER BY name"),
            UserDataTypes => format!(
                "SELECT s.name + N'.' + t.name AS name FROM {d}.sys.types t JOIN {d}.sys.schemas s ON s.schema_id = t.schema_id \
                 WHERE t.is_user_defined = 1 AND t.is_table_type = 0 AND t.is_assembly_type = 0 ORDER BY 1"
            ),
            TableTypes => format!(
                "SELECT s.name + N'.' + t.name AS name FROM {d}.sys.table_types t JOIN {d}.sys.schemas s ON s.schema_id = t.schema_id ORDER BY 1"
            ),
            ClrTypes => format!(
                "SELECT s.name + N'.' + t.name AS name FROM {d}.sys.assembly_types t JOIN {d}.sys.schemas s ON s.schema_id = t.schema_id WHERE t.is_user_defined = 1 ORDER BY 1"
            ),
            XmlSchemas => format!(
                "SELECT s.name + N'.' + x.name AS name FROM {d}.sys.xml_schema_collections x JOIN {d}.sys.schemas s ON s.schema_id = x.schema_id WHERE x.xml_collection_id > 1 ORDER BY 1"
            ),
            Rules => objs("'R'"),
            Defaults => format!(
                "SELECT s.name + N'.' + o.name AS name FROM {d}.sys.objects o JOIN {d}.sys.schemas s ON s.schema_id = o.schema_id \
                 WHERE o.type = 'D' AND o.parent_object_id = 0 ORDER BY 1"
            ),
            PlanGuides => named("plan_guides"),
            Sequences => objs("'SO'"),
            MessageTypes => named("service_message_types"),
            Contracts => named("service_contracts"),
            Queues => objs("'SQ'"),
            Services => named("services"),
            Routes => named("routes"),
            RemoteBindings => named("remote_service_bindings"),
            BrokerPriorities => named("conversation_priorities"),
            FullTextCatalogs => named("fulltext_catalogs"),
            PartitionSchemes => named("partition_schemes"),
            PartitionFunctions => named("partition_functions"),
            FullTextStoplists => named("fulltext_stoplists"),
            AsymmetricKeys => named("asymmetric_keys"),
            Certificates => format!("SELECT name FROM {d}.sys.certificates WHERE name NOT LIKE N'##%' ORDER BY name"),
            SymmetricKeys => format!("SELECT name FROM {d}.sys.symmetric_keys WHERE name NOT LIKE N'##%' ORDER BY name"),
            ColumnMasterKeys => named("column_master_keys"),
            ColumnEncryptionKeys => named("column_encryption_keys"),
            DbAuditSpecs => named("database_audit_specifications"),
            SecurityPolicies => objs("'SP'"),
            AppRoles => format!("SELECT name FROM {d}.sys.database_principals WHERE type = 'A' ORDER BY name"),
            SystemDataTypes => format!("SELECT name FROM {d}.sys.types WHERE is_user_defined = 0 ORDER BY name"),
            Constraints => format!(
                "SELECT name FROM {d}.sys.check_constraints WHERE parent_object_id = OBJECT_ID({o}) \
                 UNION ALL SELECT name FROM {d}.sys.default_constraints WHERE parent_object_id = OBJECT_ID({o}) ORDER BY 1"
            ),
            Statistics => format!("SELECT name FROM {d}.sys.stats WHERE object_id = OBJECT_ID({o}) ORDER BY name"),
            Parameters => format!(
                "SELECT CASE WHEN p.parameter_id = 0 THEN N'Returns ' + TYPE_NAME(p.user_type_id) \
                 ELSE p.name + N' (' + TYPE_NAME(p.user_type_id) + CASE WHEN p.is_output = 1 THEN N', Input/Output' ELSE N', Input' END \
                 + CASE WHEN p.has_default_value = 1 THEN N', Default' ELSE N', No default' END + N')' END AS name \
                 FROM {d}.sys.parameters p WHERE p.object_id = OBJECT_ID({o}) ORDER BY CASE WHEN p.parameter_id = 0 THEN 99999 ELSE p.parameter_id END"
            ),
        }
    }
}

/// Folders with a fixed set of child folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    ServerObjects,
    Replication,
    AlwaysOn,
    Management,
    ExtendedEvents,
    IntegrationServices,
    XEventProfiler,
    ExternalResources,
    Types,
    AlwaysEncrypted,
    QueryStore,
    ServiceBroker,
    Storage,
    /// A folder SQLCraft shows for the layout but lists nothing in.
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Server,
    DatabasesFolder,
    SystemDatabasesFolder,
    Database { db: String },
    TablesFolder { db: String },
    SystemTablesFolder { db: String },
    ViewsFolder { db: String },
    SystemViewsFolder { db: String },
    ProgrammabilityFolder { db: String },
    ProceduresFolder { db: String },
    SystemProceduresFolder { db: String },
    FunctionsFolder { db: String },
    /// Table-valued (`TF`), scalar-valued (`FN`) or aggregate (`AF`) functions.
    FnFolder { db: String, sub: &'static str },
    SystemFunctionsFolder { db: String },
    DbSecurityFolder { db: String },
    UsersFolder { db: String },
    User { db: String, name: String },
    RolesFolder { db: String },
    DbRolesFolder { db: String },
    DbRole { db: String, name: String, fixed: bool },
    SchemasFolder { db: String },
    Schema { db: String, name: String },
    Table { db: String, schema: String, name: String },
    View { db: String, schema: String, name: String },
    Procedure { db: String, schema: String, name: String },
    Function { db: String, schema: String, name: String, kind: String },
    ColumnsFolder { db: String, schema: String, name: String },
    IndexesFolder { db: String, schema: String, name: String },
    KeysFolder { db: String, schema: String, name: String },
    TriggersFolder { db: String, schema: String, name: String },
    Index { db: String, schema: String, table: String, name: String },
    SecurityFolder,
    LoginsFolder,
    Login { name: String, disabled: bool },
    ServerRolesFolder,
    ServerRole { name: String, fixed: bool },
    AgentFolder,
    JobsFolder,
    Job { name: String, enabled: bool },
    Group { db: Option<String>, g: Group },
    /// A list folder; `obj` is the quoted 3-part name for lists under an object.
    List { db: Option<String>, l: List, obj: Option<(String, String)> },
    /// A node with nothing beneath it (columns, keys, items of a list...).
    Leaf { icon: Icon },
}

impl Kind {
    pub fn icon(&self) -> Icon {
        match self {
            Kind::Server => Icon::Server,
            Kind::Database { .. } => Icon::Database,
            Kind::Table { .. } => Icon::Table,
            Kind::View { .. } => Icon::View,
            Kind::Procedure { .. } => Icon::Procedure,
            Kind::Function { .. } => Icon::Function,
            Kind::Login { disabled: true, .. } => Icon::LoginDisabled,
            Kind::Login { .. } => Icon::Login,
            Kind::User { .. } => Icon::User,
            Kind::ServerRole { .. } | Kind::DbRole { .. } => Icon::Role,
            Kind::Schema { .. } => Icon::Schema,
            Kind::Index { .. } => Icon::Index,
            Kind::Job { enabled: false, .. } => Icon::JobDisabled,
            Kind::Job { .. } => Icon::Job,
            Kind::AgentFolder => Icon::Agent,
            Kind::Leaf { icon } => *icon,
            Kind::SystemDatabasesFolder | Kind::SystemTablesFolder { .. } | Kind::SystemViewsFolder { .. }
            | Kind::SystemProceduresFolder { .. } | Kind::SystemFunctionsFolder { .. } => Icon::FolderSystem,
            _ => Icon::Folder,
        }
    }

    pub fn expandable(&self) -> bool {
        !matches!(
            self,
            Kind::Leaf { .. }
                | Kind::Login { .. }
                | Kind::User { .. }
                | Kind::ServerRole { .. }
                | Kind::DbRole { .. }
                | Kind::Schema { .. }
                | Kind::Index { .. }
                | Kind::Job { .. }
        )
    }

    /// The database a node belongs to, for "New Query" from that node.
    pub fn database(&self) -> Option<&str> {
        use Kind::*;
        match self {
            Database { db } | TablesFolder { db } | SystemTablesFolder { db } | ViewsFolder { db } | SystemViewsFolder { db }
            | ProgrammabilityFolder { db } | ProceduresFolder { db } | SystemProceduresFolder { db } | FunctionsFolder { db }
            | FnFolder { db, .. } | SystemFunctionsFolder { db } | DbSecurityFolder { db } | UsersFolder { db }
            | SchemasFolder { db } | RolesFolder { db } | DbRolesFolder { db } => Some(db),
            User { db, .. } | DbRole { db, .. } | Schema { db, .. } | Index { db, .. } => Some(db),
            Table { db, .. } | View { db, .. } | Procedure { db, .. } | Function { db, .. } | ColumnsFolder { db, .. }
            | IndexesFolder { db, .. } | KeysFolder { db, .. } | TriggersFolder { db, .. } => Some(db),
            Group { db: Some(db), .. } | List { db: Some(db), .. } => Some(db),
            _ => None,
        }
    }
}

pub struct Node {
    pub id: u64,
    pub label: String,
    pub kind: Kind,
    /// `None` until the node has been expanded once.
    pub children: Option<Vec<Node>>,
    pub loading: bool,
    pub error: Option<String>,
    /// Object Explorer Filter Settings on a Tables, Views, Stored Procedures or Functions folder.
    pub filter: Option<Filter>,
}

impl Node {
    pub fn new(id: u64, label: impl Into<String>, kind: Kind) -> Self {
        Self { id, label: label.into(), kind, children: None, loading: false, error: None, filter: None }
    }

    /// Sets or clears the filter, and marks the folder "(filtered)" as SSMS does.
    pub fn set_filter(&mut self, filter: Option<Filter>) {
        let base = self.label.trim_end_matches(FILTERED).to_string();
        self.label = if filter.is_some() { format!("{base}{FILTERED}") } else { base };
        self.filter = filter;
    }

    pub fn find_mut(&mut self, id: u64) -> Option<&mut Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.as_mut()?.iter_mut().find_map(|c| c.find_mut(id))
    }

    pub fn find(&self, id: u64) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.as_ref()?.iter().find_map(|c| c.find(id))
    }

    /// The node that holds `id`.
    pub fn parent_of(&self, id: u64) -> Option<&Node> {
        let children = self.children.as_ref()?;
        if children.iter().any(|c| c.id == id) {
            return Some(self);
        }
        children.iter().find_map(|c| c.parent_of(id))
    }

    pub fn reset(&mut self) {
        self.children = None;
        self.loading = false;
        self.error = None;
    }
}

/// Children that need no query: folders under a server, database or object.
pub fn static_children(kind: &Kind, next_id: &mut dyn FnMut() -> u64) -> Option<Vec<Node>> {
    let mut n = |label: &str, kind: Kind| Node::new(next_id(), label, kind);
    let list = |db: &str, l: List| Kind::List { db: Some(db.to_string()), l, obj: None };
    let srv = |l: List| Kind::List { db: None, l, obj: None };
    let grp = |db: Option<&str>, g: Group| Kind::Group { db: db.map(str::to_string), g };
    Some(match kind {
        Kind::Server => vec![
            n("Databases", Kind::DatabasesFolder),
            n("Security", Kind::SecurityFolder),
            n("Server Objects", grp(None, Group::ServerObjects)),
            n("Replication", grp(None, Group::Replication)),
            n("Always On High Availability", grp(None, Group::AlwaysOn)),
            n("Management", grp(None, Group::Management)),
            n("Integration Services Catalogs", grp(None, Group::IntegrationServices)),
            n("SQL Server Agent", Kind::AgentFolder),
            n("XEvent Profiler", grp(None, Group::XEventProfiler)),
        ],
        Kind::SecurityFolder => vec![
            n("Logins", Kind::LoginsFolder),
            n("Server Roles", Kind::ServerRolesFolder),
            n("Credentials", srv(List::Credentials)),
            n("Cryptographic Providers", srv(List::CryptographicProviders)),
            n("Audits", srv(List::Audits)),
            n("Server Audit Specifications", srv(List::ServerAuditSpecs)),
        ],
        Kind::Group { db: None, g: Group::ServerObjects } => vec![
            n("Backup Devices", srv(List::BackupDevices)),
            n("Endpoints", srv(List::Endpoints)),
            n("Linked Servers", srv(List::LinkedServers)),
            n("Triggers", srv(List::ServerTriggers)),
        ],
        Kind::Group { db: None, g: Group::Replication } => vec![
            n("Local Publications", grp(None, Group::Empty)),
            n("Local Subscriptions", grp(None, Group::Empty)),
        ],
        Kind::Group { db: None, g: Group::AlwaysOn } => vec![n("Availability Groups", srv(List::AvailabilityGroups))],
        Kind::Group { db: None, g: Group::Management } => vec![
            n("Policy Management", grp(None, Group::Empty)),
            n("Data Collection", grp(None, Group::Empty)),
            n("Resource Governor", grp(None, Group::Empty)),
            n("Extended Events", grp(None, Group::ExtendedEvents)),
            n("Maintenance Plans", grp(None, Group::Empty)),
            n("SQL Server Logs", srv(List::ErrorLogs)),
            n("Database Mail", grp(None, Group::Empty)),
            n("Legacy", grp(None, Group::Empty)),
        ],
        Kind::Group { db: None, g: Group::ExtendedEvents } => vec![n("Sessions", srv(List::XeSessions))],
        Kind::Group { g: Group::XEventProfiler, .. } => vec![
            n("Standard", Kind::Leaf { icon: Icon::Page }),
            n("TSQL", Kind::Leaf { icon: Icon::Page }),
        ],
        Kind::AgentFolder => vec![
            n("Jobs", Kind::JobsFolder),
            n("Job Activity Monitor", Kind::Leaf { icon: Icon::Job }),
            n("Alerts", srv(List::Alerts)),
            n("Operators", srv(List::Operators)),
            n("Proxies", srv(List::Proxies)),
            n("Error Logs", grp(None, Group::Empty)),
        ],
        Kind::Database { db } => {
            let d = db.as_str();
            vec![
                n("Database Diagrams", list(d, List::Diagrams)),
                n("Tables", Kind::TablesFolder { db: db.clone() }),
                n("Views", Kind::ViewsFolder { db: db.clone() }),
                n("External Resources", grp(Some(d), Group::ExternalResources)),
                n("Synonyms", list(d, List::Synonyms)),
                n("Programmability", Kind::ProgrammabilityFolder { db: db.clone() }),
                n("Query Store", grp(Some(d), Group::QueryStore)),
                n("Service Broker", grp(Some(d), Group::ServiceBroker)),
                n("Storage", grp(Some(d), Group::Storage)),
                n("Security", Kind::DbSecurityFolder { db: db.clone() }),
            ]
        }
        Kind::Group { db: Some(d), g: Group::ExternalResources } => vec![
            n("External Data Sources", list(d, List::ExternalDataSources)),
            n("External File Formats", list(d, List::ExternalFileFormats)),
        ],
        Kind::Group { db: Some(d), g: Group::QueryStore } => vec![
            n("Regressed Queries", Kind::Leaf { icon: Icon::Page }),
            n("Overall Resource Consumption", Kind::Leaf { icon: Icon::Page }),
            n("Top Resource Consuming Queries", Kind::Leaf { icon: Icon::Page }),
            n("Queries With Forced Plans", Kind::Leaf { icon: Icon::Page }),
            n("Queries With High Variation", Kind::Leaf { icon: Icon::Page }),
            n("Query Wait Statistics", Kind::Leaf { icon: Icon::Page }),
            n("Tracked Queries", Kind::Leaf { icon: Icon::Page }),
        ]
        .into_iter()
        .map(|mut c| {
            c.kind = Kind::Leaf { icon: Icon::Page };
            let _ = d;
            c
        })
        .collect(),
        Kind::Group { db: Some(d), g: Group::ServiceBroker } => vec![
            n("Message Types", list(d, List::MessageTypes)),
            n("Contracts", list(d, List::Contracts)),
            n("Queues", list(d, List::Queues)),
            n("Services", list(d, List::Services)),
            n("Routes", list(d, List::Routes)),
            n("Remote Service Binding", list(d, List::RemoteBindings)),
            n("Broker Priorities", list(d, List::BrokerPriorities)),
        ],
        Kind::Group { db: Some(d), g: Group::Storage } => vec![
            n("Full Text Catalogs", list(d, List::FullTextCatalogs)),
            n("Partition Schemes", list(d, List::PartitionSchemes)),
            n("Partition Functions", list(d, List::PartitionFunctions)),
            n("Full Text Stoplists", list(d, List::FullTextStoplists)),
        ],
        Kind::ProgrammabilityFolder { db } => {
            let d = db.as_str();
            vec![
                n("Stored Procedures", Kind::ProceduresFolder { db: db.clone() }),
                n("Functions", Kind::FunctionsFolder { db: db.clone() }),
                n("Database Triggers", list(d, List::DbTriggers)),
                n("Assemblies", list(d, List::Assemblies)),
                n("Types", grp(Some(d), Group::Types)),
                n("Rules", list(d, List::Rules)),
                n("Defaults", list(d, List::Defaults)),
                n("Plan Guides", list(d, List::PlanGuides)),
                n("Sequences", list(d, List::Sequences)),
            ]
        }
        Kind::FunctionsFolder { db } => vec![
            n("Table-valued Functions", Kind::FnFolder { db: db.clone(), sub: "TF" }),
            n("Scalar-valued Functions", Kind::FnFolder { db: db.clone(), sub: "FN" }),
            n("Aggregate Functions", Kind::FnFolder { db: db.clone(), sub: "AF" }),
            n("System Functions", Kind::SystemFunctionsFolder { db: db.clone() }),
        ],
        Kind::Group { db: Some(d), g: Group::Types } => vec![
            n("System Data Types", list(d, List::SystemDataTypes)),
            n("User-Defined Data Types", list(d, List::UserDataTypes)),
            n("User-Defined Table Types", list(d, List::TableTypes)),
            n("User-Defined Types", list(d, List::ClrTypes)),
            n("XML Schema Collections", list(d, List::XmlSchemas)),
        ],
        Kind::DbSecurityFolder { db } => {
            let d = db.as_str();
            vec![
                n("Users", Kind::UsersFolder { db: db.clone() }),
                n("Roles", Kind::RolesFolder { db: db.clone() }),
                n("Schemas", Kind::SchemasFolder { db: db.clone() }),
                n("Asymmetric Keys", list(d, List::AsymmetricKeys)),
                n("Certificates", list(d, List::Certificates)),
                n("Symmetric Keys", list(d, List::SymmetricKeys)),
                n("Always Encrypted Keys", grp(Some(d), Group::AlwaysEncrypted)),
                n("Database Audit Specifications", list(d, List::DbAuditSpecs)),
                n("Security Policies", list(d, List::SecurityPolicies)),
            ]
        }
        Kind::RolesFolder { db } => vec![
            n("Database Roles", Kind::DbRolesFolder { db: db.clone() }),
            n("Application Roles", list(db, List::AppRoles)),
        ],
        Kind::Table { db, schema, name } => {
            let obj = Some((schema.clone(), name.clone()));
            let o = |l: List| Kind::List { db: Some(db.clone()), l, obj: obj.clone() };
            vec![
                n("Columns", Kind::ColumnsFolder { db: db.clone(), schema: schema.clone(), name: name.clone() }),
                n("Keys", Kind::KeysFolder { db: db.clone(), schema: schema.clone(), name: name.clone() }),
                n("Constraints", o(List::Constraints)),
                n("Triggers", Kind::TriggersFolder { db: db.clone(), schema: schema.clone(), name: name.clone() }),
                n("Indexes", Kind::IndexesFolder { db: db.clone(), schema: schema.clone(), name: name.clone() }),
                n("Statistics", o(List::Statistics)),
            ]
        }
        Kind::View { db, schema, name } => {
            let obj = Some((schema.clone(), name.clone()));
            vec![
                n("Columns", Kind::ColumnsFolder { db: db.clone(), schema: schema.clone(), name: name.clone() }),
                n("Triggers", Kind::TriggersFolder { db: db.clone(), schema: schema.clone(), name: name.clone() }),
                n("Indexes", Kind::IndexesFolder { db: db.clone(), schema: schema.clone(), name: name.clone() }),
                n("Statistics", Kind::List { db: Some(db.clone()), l: List::Statistics, obj }),
            ]
        }
        Kind::Procedure { db, schema, name } | Kind::Function { db, schema, name, .. } => {
            vec![n("Parameters", Kind::List { db: Some(db.clone()), l: List::Parameters, obj: Some((schema.clone(), name.clone())) })]
        }
        Kind::Group { db: Some(d), g: Group::AlwaysEncrypted } => vec![
            n("Column Master Keys", list(d, List::ColumnMasterKeys)),
            n("Column Encryption Keys", list(d, List::ColumnEncryptionKeys)),
        ],
        Kind::Group { g: Group::Empty | Group::IntegrationServices, .. } => Vec::new(),
        _ => return None,
    })
}

fn object(db: &str, schema: &str, name: &str) -> String {
    lit(&format!("{}.{}.{}", qi(db), qi(schema), qi(name)))
}

// ----- Object Explorer Filter ------------------------------------------------------

const FILTERED: &str = " (filtered)";

/// The operators SSMS offers, in its words.
pub const TEXT_OPS: &[&str] = &["Contains", "Equals", "Does not contain"];
pub const DATE_OPS: &[&str] = &["Equals", "Less than", "Less than or equal", "Greater than", "Greater than or equal", "Between", "Not between"];

/// One row of Filter Settings: Property, Operator, Value (and the second
/// value of Between / Not between).
#[derive(Clone, Debug, PartialEq)]
pub struct FilterRow {
    pub property: &'static str,
    pub op: &'static str,
    pub value: String,
    pub value2: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub rows: Vec<FilterRow>,
}

impl Filter {
    /// The empty settings for a folder: Name, Schema, Owner, Creation Date.
    pub fn blank() -> Self {
        let row = |property, op| FilterRow { property, op, value: String::new(), value2: String::new() };
        Self { rows: vec![row("Name", "Contains"), row("Schema", "Contains"), row("Owner", "Contains"), row("Creation Date", "Equals")] }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| r.value.trim().is_empty())
    }

    /// The WHERE condition for objects `o` in schemas `s` of database `db`.
    /// Dates that do not parse are an error rather than a silent no-op.
    pub fn condition(&self, db: &str) -> Result<String, String> {
        let mut parts = Vec::new();
        for r in self.rows.iter().filter(|r| !r.value.trim().is_empty()) {
            let v = r.value.trim();
            let column = match r.property {
                "Name" => "o.name".to_string(),
                "Schema" => "s.name".to_string(),
                "Owner" => format!("(SELECT dp.name FROM {}.sys.database_principals dp WHERE dp.principal_id = COALESCE(o.principal_id, s.principal_id))", qi(db)),
                _ => {
                    let date = |d: &str| -> Result<String, String> {
                        if valid_date(d) {
                            Ok(format!("CONVERT(date, {}, 23)", lit(d)))
                        } else {
                            Err(format!("\"{d}\" is not a date. Use the form 2024-12-31."))
                        }
                    };
                    let a = date(v)?;
                    let c = "CAST(o.create_date AS date)";
                    parts.push(match r.op {
                        "Less than" => format!("{c} < {a}"),
                        "Less than or equal" => format!("{c} <= {a}"),
                        "Greater than" => format!("{c} > {a}"),
                        "Greater than or equal" => format!("{c} >= {a}"),
                        "Between" => format!("{c} BETWEEN {a} AND {}", date(r.value2.trim())?),
                        "Not between" => format!("{c} NOT BETWEEN {a} AND {}", date(r.value2.trim())?),
                        _ => format!("{c} = {a}"),
                    });
                    continue;
                }
            };
            let like = v.replace('[', "[[]").replace('%', "[%]").replace('_', "[_]");
            parts.push(match r.op {
                "Equals" => format!("{column} = {}", lit(v)),
                "Does not contain" => format!("{column} NOT LIKE {}", lit(&format!("%{like}%"))),
                _ => format!("{column} LIKE {}", lit(&format!("%{like}%"))),
            });
        }
        Ok(parts.join(" AND "))
    }
}

/// `2024-12-31`.
fn valid_date(d: &str) -> bool {
    let p: Vec<&str> = d.split('-').collect();
    p.len() == 3 && p[0].len() == 4 && p[1].len() == 2 && p[2].len() == 2 && p.iter().all(|x| x.chars().all(|c| c.is_ascii_digit()))
}

/// Folders Filter Settings applies to.
pub fn filterable(kind: &Kind) -> bool {
    matches!(kind, Kind::TablesFolder { .. } | Kind::ViewsFolder { .. } | Kind::ProceduresFolder { .. } | Kind::FnFolder { .. })
}

/// `children_sql` narrowed by the folder's filter.
pub fn filtered_children_sql(kind: &Kind, filter: Option<&Filter>) -> Option<Result<String, String>> {
    let sql = children_sql(kind)?;
    let db = match kind {
        Kind::TablesFolder { db } | Kind::ViewsFolder { db } | Kind::ProceduresFolder { db } | Kind::FnFolder { db, .. } => Some(db.as_str()),
        _ => None,
    };
    let (Some(f), Some(db)) = (filter.filter(|f| !f.is_empty()), db) else { return Some(Ok(sql)) };
    let cond = match f.condition(db) {
        Ok(c) => c,
        Err(e) => return Some(Err(e)),
    };
    Some(Ok(match sql.rfind(" ORDER BY ") {
        Some(i) => format!("{} AND ({cond}){}", &sql[..i], &sql[i..]),
        None => sql,
    }))
}

/// SQL that lists a node's children, for nodes that need a query.
pub fn children_sql(kind: &Kind) -> Option<String> {
    let user_objects = |d: &str, view: &str, cond: &str| {
        format!(
            "SELECT s.name AS [schema], o.name FROM {d}.sys.{view} o JOIN {d}.sys.schemas s ON s.schema_id = o.schema_id \
             WHERE {cond} ORDER BY s.name, o.name"
        )
    };
    Some(match kind {
        Kind::DatabasesFolder => "SELECT name, state_desc, CAST(is_read_only AS int) AS ro, user_access_desc FROM sys.databases \
             WHERE database_id > 4 AND source_database_id IS NULL ORDER BY name"
            .into(),
        Kind::SystemDatabasesFolder => {
            "SELECT name, state_desc, CAST(is_read_only AS int) AS ro, user_access_desc FROM sys.databases WHERE database_id <= 4 ORDER BY name".into()
        }
        Kind::TablesFolder { db } => user_objects(&qi(db), "tables", "o.is_ms_shipped = 0 AND o.is_filetable = 0 AND o.is_external = 0 AND o.is_node = 0 AND o.is_edge = 0"),
        Kind::SystemTablesFolder { db } => user_objects(&qi(db), "tables", "o.is_ms_shipped = 1"),
        Kind::ViewsFolder { db } => user_objects(&qi(db), "views", "o.is_ms_shipped = 0"),
        Kind::SystemViewsFolder { db } => user_objects(&qi(db), "all_views", "o.is_ms_shipped = 1"),
        Kind::ProceduresFolder { db } => user_objects(&qi(db), "procedures", "o.is_ms_shipped = 0"),
        Kind::SystemProceduresFolder { db } => user_objects(&qi(db), "all_objects", "o.is_ms_shipped = 1 AND o.type IN ('P','X','PC')"),
        Kind::FnFolder { db, sub } => {
            let types = match *sub {
                "TF" => "'TF','IF','FT'",
                "FN" => "'FN','FS'",
                _ => "'AF'",
            };
            format!(
                "SELECT s.name AS [schema], o.name, o.type_desc FROM {d}.sys.objects o JOIN {d}.sys.schemas s ON s.schema_id = o.schema_id \
                 WHERE o.type IN ({types}) AND o.is_ms_shipped = 0 ORDER BY s.name, o.name",
                d = qi(db)
            )
        }
        Kind::SystemFunctionsFolder { db } => format!(
            "SELECT s.name AS [schema], o.name, o.type_desc FROM {d}.sys.all_objects o JOIN {d}.sys.schemas s ON s.schema_id = o.schema_id \
             WHERE o.type IN ('FN','IF','TF','FS','FT','AF') AND o.is_ms_shipped = 1 ORDER BY s.name, o.name",
            d = qi(db)
        ),
        Kind::UsersFolder { db } => format!(
            "SELECT name, type_desc FROM {d}.sys.database_principals WHERE type IN ('S','U','G','E','X','C','K') ORDER BY name",
            d = qi(db)
        ),
        Kind::SchemasFolder { db } => format!("SELECT name FROM {}.sys.schemas ORDER BY name", qi(db)),
        Kind::DbRolesFolder { db } => format!(
            "SELECT name, CAST(is_fixed_role AS int) AS is_fixed FROM {}.sys.database_principals WHERE type = 'R' ORDER BY name",
            qi(db)
        ),
        Kind::ColumnsFolder { db, schema, name } => format!(
            "SELECT c.name, t.name AS type_name, c.max_length, c.precision, c.scale, c.is_nullable, c.is_identity, c.is_computed, \
             CASE WHEN EXISTS (SELECT 1 FROM {d}.sys.index_columns ic JOIN {d}.sys.indexes i ON i.object_id = ic.object_id AND i.index_id = ic.index_id \
               WHERE i.is_primary_key = 1 AND ic.object_id = c.object_id AND ic.column_id = c.column_id) THEN 1 ELSE 0 END AS is_pk, \
             CASE WHEN EXISTS (SELECT 1 FROM {d}.sys.foreign_key_columns f WHERE f.parent_object_id = c.object_id AND f.parent_column_id = c.column_id) THEN 1 ELSE 0 END AS is_fk, \
             CAST(t.is_user_defined AS int) AS is_udt, bt.name AS base_type \
             FROM {d}.sys.columns c JOIN {d}.sys.types t ON t.user_type_id = c.user_type_id \
             LEFT JOIN {d}.sys.types bt ON bt.user_type_id = t.system_type_id \
             WHERE c.object_id = OBJECT_ID({o}) ORDER BY c.column_id",
            d = qi(db),
            o = object(db, schema, name)
        ),
        Kind::KeysFolder { db, schema, name } => format!(
            "SELECT name, type AS type_desc FROM {d}.sys.key_constraints WHERE parent_object_id = OBJECT_ID({o}) \
             UNION ALL SELECT name, 'F' FROM {d}.sys.foreign_keys WHERE parent_object_id = OBJECT_ID({o}) ORDER BY 2 DESC, 1",
            d = qi(db),
            o = object(db, schema, name)
        ),
        Kind::IndexesFolder { db, schema, name } => format!(
            "SELECT name, type_desc, CAST(is_unique AS int) AS is_unique, CAST(is_primary_key AS int) AS is_primary_key, \
             CAST(is_unique_constraint AS int) AS is_uq, CAST(is_disabled AS int) AS is_disabled \
             FROM {d}.sys.indexes WHERE object_id = OBJECT_ID({o}) AND name IS NOT NULL ORDER BY name",
            d = qi(db),
            o = object(db, schema, name)
        ),
        Kind::TriggersFolder { db, schema, name } => format!(
            "SELECT name, is_disabled FROM {d}.sys.triggers WHERE parent_id = OBJECT_ID({o}) ORDER BY name",
            d = qi(db),
            o = object(db, schema, name)
        ),
        Kind::LoginsFolder => "SELECT name, type_desc, CAST(is_disabled AS int) AS is_disabled FROM sys.server_principals \
             WHERE type IN ('S','U','G','E','X','C','K') AND name NOT LIKE '##%' ORDER BY name"
            .into(),
        Kind::ServerRolesFolder => "SELECT name, CAST(is_fixed_role AS int) AS is_fixed FROM sys.server_principals WHERE type = 'R' ORDER BY name".into(),
        Kind::JobsFolder => "SELECT name, CAST(enabled AS int) AS enabled FROM msdb.dbo.sysjobs ORDER BY name".into(),
        Kind::List { db, l, obj } => {
            let o = match (db, obj) {
                (Some(d), Some((s, n))) => Some(object(d, s, n)),
                _ => None,
            };
            l.sql(db.as_deref(), o.as_deref())
        }
        _ => return None,
    })
}

/// Formats a column's type the way SSMS does: `nvarchar(50)`, `decimal(18,2)`, `varchar(max)`.
pub fn column_type(type_name: &str, max_length: &str, precision: &str, scale: &str) -> String {
    let len: i32 = max_length.parse().unwrap_or(0);
    let t = type_name.to_lowercase();
    match t.as_str() {
        "varchar" | "char" | "varbinary" | "binary" => {
            if len == -1 { format!("{t}(max)") } else { format!("{t}({len})") }
        }
        "nvarchar" | "nchar" => {
            if len == -1 { format!("{t}(max)") } else { format!("{t}({})", len / 2) }
        }
        "decimal" | "numeric" => format!("{t}({precision},{scale})"),
        "datetime2" | "time" | "datetimeoffset" => format!("{t}({scale})"),
        _ => t,
    }
}

pub fn build_children(kind: &Kind, table: &Table, next_id: &mut dyn FnMut() -> u64) -> Vec<Node> {
    let rows = 0..table.rows.len();
    let g = |r: usize, c: &str| table.get(r, c).to_string();
    match kind {
        Kind::DatabasesFolder => {
            let mut v = vec![
                Node::new(next_id(), "System Databases", Kind::SystemDatabasesFolder),
                Node::new(next_id(), "Database Snapshots", Kind::List { db: None, l: List::Snapshots, obj: None }),
            ];
            v.extend(rows.map(|r| database_node(next_id(), table, r)));
            v
        }
        Kind::SystemDatabasesFolder => rows.map(|r| database_node(next_id(), table, r)).collect(),
        Kind::TablesFolder { db } | Kind::ViewsFolder { db } | Kind::ProceduresFolder { db } => {
            let mut v = match kind {
                Kind::TablesFolder { .. } => vec![
                    Node::new(next_id(), "System Tables", Kind::SystemTablesFolder { db: db.clone() }),
                    Node::new(next_id(), "FileTables", Kind::List { db: Some(db.clone()), l: List::FileTables, obj: None }),
                    Node::new(next_id(), "External Tables", Kind::List { db: Some(db.clone()), l: List::ExternalTables, obj: None }),
                    Node::new(next_id(), "Graph Tables", Kind::List { db: Some(db.clone()), l: List::GraphTables, obj: None }),
                ],
                Kind::ViewsFolder { .. } => vec![Node::new(next_id(), "System Views", Kind::SystemViewsFolder { db: db.clone() })],
                _ => vec![Node::new(next_id(), "System Stored Procedures", Kind::SystemProceduresFolder { db: db.clone() })],
            };
            v.extend(rows.map(|r| object_node(next_id(), kind, db, &g(r, "schema"), &g(r, "name"))));
            v
        }
        Kind::SystemTablesFolder { db } | Kind::SystemViewsFolder { db } | Kind::SystemProceduresFolder { db } => {
            rows.map(|r| object_node(next_id(), kind, db, &g(r, "schema"), &g(r, "name"))).collect()
        }
        Kind::FnFolder { db, .. } | Kind::SystemFunctionsFolder { db } => rows
            .map(|r| {
                let (schema, name) = (g(r, "schema"), g(r, "name"));
                Node::new(next_id(), format!("{schema}.{name}"), Kind::Function { db: db.clone(), schema, name, kind: g(r, "type_desc") })
            })
            .collect(),
        Kind::ColumnsFolder { .. } => rows
            .map(|r| {
                let mut tags = Vec::new();
                if g(r, "is_pk") == "1" {
                    tags.push("PK".to_string());
                }
                if g(r, "is_fk") == "1" {
                    tags.push("FK".to_string());
                }
                if g(r, "is_computed") == "1" {
                    tags.push("Computed".to_string());
                }
                let ty = column_type(&g(r, "type_name"), &g(r, "max_length"), &g(r, "precision"), &g(r, "scale"));
                // SSMS shows a user-defined type with its base type: Name(nvarchar(50)).
                let ty = if g(r, "is_udt") == "1" && !g(r, "base_type").is_empty() {
                    format!("{}({})", g(r, "type_name"), column_type(&g(r, "base_type"), &g(r, "max_length"), &g(r, "precision"), &g(r, "scale")))
                } else {
                    ty
                };
                tags.push(ty);
                tags.push(if g(r, "is_nullable") == "1" { "null" } else { "not null" }.to_string());
                let icon = if g(r, "is_pk") == "1" {
                    Icon::PrimaryKey
                } else if g(r, "is_fk") == "1" {
                    Icon::ForeignKey
                } else {
                    Icon::Column
                };
                Node::new(next_id(), format!("{} ({})", g(r, "name"), tags.join(", ")), Kind::Leaf { icon })
            })
            .collect(),
        Kind::KeysFolder { .. } => rows
            .map(|r| {
                let icon = if g(r, "type_desc") == "F" { Icon::ForeignKey } else { Icon::PrimaryKey };
                Node::new(next_id(), g(r, "name"), Kind::Leaf { icon })
            })
            .collect(),
        Kind::IndexesFolder { db, schema, name } => rows
            .map(|r| {
                let ty = match g(r, "type_desc").as_str() {
                    "CLUSTERED" => "Clustered",
                    "NONCLUSTERED" => "Non-Clustered",
                    "XML" => "XML",
                    "SPATIAL" => "Spatial",
                    "CLUSTERED COLUMNSTORE" => "Clustered Columnstore",
                    "NONCLUSTERED COLUMNSTORE" => "Non-Clustered Columnstore",
                    "NONCLUSTERED HASH" => "Non-Clustered Hash",
                    other => other,
                }
                .to_string();
                // SSMS: "PK_x (Clustered)", "IX_y (Non-Unique, Non-Clustered)", "AK_z (Unique, Non-Clustered)".
                let label = if g(r, "is_primary_key") == "1" {
                    format!("{} ({ty})", g(r, "name"))
                } else {
                    let uniq = if g(r, "is_unique") == "1" { "Unique" } else { "Non-Unique" };
                    format!("{} ({uniq}, {ty})", g(r, "name"))
                };
                let label = if g(r, "is_disabled") == "1" { format!("{label} (Disabled)") } else { label };
                Node::new(next_id(), label, Kind::Index { db: db.clone(), schema: schema.clone(), table: name.clone(), name: g(r, "name") })
            })
            .collect(),
        Kind::TriggersFolder { .. } => rows
            .map(|r| {
                let off = if g(r, "is_disabled") == "1" { " (Disabled)" } else { "" };
                Node::new(next_id(), format!("{}{off}", g(r, "name")), Kind::Leaf { icon: Icon::Trigger })
            })
            .collect(),
        Kind::LoginsFolder => rows
            .map(|r| Node::new(next_id(), g(r, "name"), Kind::Login { name: g(r, "name"), disabled: g(r, "is_disabled") == "1" }))
            .collect(),
        Kind::UsersFolder { db } => rows
            .map(|r| Node::new(next_id(), g(r, "name"), Kind::User { db: db.clone(), name: g(r, "name") }))
            .collect(),
        Kind::DbRolesFolder { db } => rows
            .map(|r| Node::new(next_id(), g(r, "name"), Kind::DbRole { db: db.clone(), name: g(r, "name"), fixed: g(r, "is_fixed") == "1" }))
            .collect(),
        Kind::ServerRolesFolder => rows
            .map(|r| Node::new(next_id(), g(r, "name"), Kind::ServerRole { name: g(r, "name"), fixed: g(r, "is_fixed") == "1" }))
            .collect(),
        Kind::SchemasFolder { db } => rows
            .map(|r| Node::new(next_id(), g(r, "name"), Kind::Schema { db: db.clone(), name: g(r, "name") }))
            .collect(),
        Kind::JobsFolder => rows
            .map(|r| Node::new(next_id(), g(r, "name"), Kind::Job { name: g(r, "name"), enabled: g(r, "enabled") != "0" }))
            .collect(),
        Kind::List { l: List::Snapshots, .. } => rows
            .map(|r| {
                let mut n = Node::new(next_id(), g(r, "name"), Kind::Database { db: g(r, "name") });
                n.kind = Kind::Database { db: g(r, "name") };
                n
            })
            .collect(),
        Kind::List { l, .. } => rows
            .map(|r| {
                let detail = g(r, "detail");
                let label = if detail.is_empty() { g(r, "name") } else { format!("{} ({detail})", g(r, "name")) };
                Node::new(next_id(), label, Kind::Leaf { icon: l.icon() })
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn object_node(id: u64, folder: &Kind, db: &str, schema: &str, name: &str) -> Node {
    let (db, schema2, name2) = (db.to_string(), schema.to_string(), name.to_string());
    let k = match folder {
        Kind::TablesFolder { .. } | Kind::SystemTablesFolder { .. } => Kind::Table { db, schema: schema2, name: name2 },
        Kind::ViewsFolder { .. } | Kind::SystemViewsFolder { .. } => Kind::View { db, schema: schema2, name: name2 },
        _ => Kind::Procedure { db, schema: schema2, name: name2 },
    };
    Node::new(id, format!("{schema}.{name}"), k)
}

/// SSMS's database label: `Shop`, `Shop (Read-Only)`, `Shop (Offline)`, `Shop (Single User)`.
fn database_node(id: u64, t: &Table, r: usize) -> Node {
    let name = t.get(r, "name");
    let mut tags = Vec::new();
    match t.get(r, "state_desc") {
        "" | "ONLINE" => {}
        "OFFLINE" => tags.push("Offline".to_string()),
        "RESTORING" => tags.push("Restoring...".to_string()),
        "RECOVERING" => tags.push("In Recovery".to_string()),
        "RECOVERY_PENDING" => tags.push("Recovery Pending".to_string()),
        "SUSPECT" => tags.push("Suspect".to_string()),
        "EMERGENCY" => tags.push("Emergency".to_string()),
        other => tags.push(other.to_lowercase()),
    }
    if t.get(r, "ro") == "1" {
        tags.push("Read-Only".into());
    }
    match t.get(r, "user_access_desc") {
        "SINGLE_USER" => tags.push("Single User".into()),
        "RESTRICTED_USER" => tags.push("Restricted User".into()),
        _ => {}
    }
    let label = if tags.is_empty() { name.to_string() } else { format!("{name} ({})", tags.join(", ")) };
    Node::new(id, label, Kind::Database { db: name.to_string() })
}

/// One row whose columns are the Properties window entries for a node.
pub fn properties_sql(kind: &Kind) -> Option<String> {
    Some(match kind {
        Kind::Server => "SELECT CAST(SERVERPROPERTY('ServerName') AS nvarchar(256)) AS [Name], \
             CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(128)) AS [Version], \
             CAST(SERVERPROPERTY('Edition') AS nvarchar(128)) AS [Edition], \
             CAST(SERVERPROPERTY('ProductLevel') AS nvarchar(128)) AS [Product Level], \
             CAST(SERVERPROPERTY('ProductUpdateLevel') AS nvarchar(128)) AS [Update Level], \
             CAST(SERVERPROPERTY('Collation') AS nvarchar(128)) AS [Server Collation], \
             CAST(SERVERPROPERTY('IsClustered') AS nvarchar(10)) AS [Is Clustered], \
             CAST(SERVERPROPERTY('IsHadrEnabled') AS nvarchar(10)) AS [Is HADR Enabled], \
             CAST(SERVERPROPERTY('IsIntegratedSecurityOnly') AS nvarchar(10)) AS [Windows Authentication Only], \
             (SELECT CAST(cpu_count AS nvarchar(10)) FROM sys.dm_os_sys_info) AS [Processors], \
             (SELECT CAST(physical_memory_kb / 1024 AS nvarchar(20)) + ' MB' FROM sys.dm_os_sys_info) AS [Memory], \
             (SELECT CONVERT(nvarchar(30), sqlserver_start_time, 120) FROM sys.dm_os_sys_info) AS [Started], \
             @@VERSION AS [Full Version]"
            .into(),
        Kind::Database { db } => format!(
            "SELECT d.name AS [Name], d.state_desc AS [Status], SUSER_SNAME(d.owner_sid) AS [Owner], \
             CONVERT(nvarchar(30), d.create_date, 120) AS [Date Created], d.recovery_model_desc AS [Recovery Model], \
             d.collation_name AS [Collation], CAST(d.compatibility_level AS nvarchar(10)) AS [Compatibility Level], \
             d.user_access_desc AS [Restrict Access], CAST(d.is_read_only AS nvarchar(5)) AS [Read Only], \
             (SELECT CAST(CAST(SUM(size) * 8 / 1024.0 AS decimal(18,2)) AS nvarchar(30)) + ' MB' FROM sys.master_files f WHERE f.database_id = d.database_id) AS [Size], \
             (SELECT CONVERT(nvarchar(30), MAX(backup_finish_date), 120) FROM msdb.dbo.backupset b WHERE b.database_name = d.name AND b.type = 'D') AS [Last Database Backup] \
             FROM sys.databases d WHERE d.name = {}",
            lit(db)
        ),
        Kind::Table { db, schema, name } => format!(
            "SELECT t.name AS [Name], s.name AS [Schema], CONVERT(nvarchar(30), t.create_date, 120) AS [Created Date], \
             CONVERT(nvarchar(30), t.modify_date, 120) AS [Modified Date], \
             (SELECT CAST(SUM(p.rows) AS nvarchar(30)) FROM {d}.sys.partitions p WHERE p.object_id = t.object_id AND p.index_id IN (0, 1)) AS [Row Count], \
             (SELECT CAST(CAST(SUM(a.used_pages) * 8 / 1024.0 AS decimal(18,2)) AS nvarchar(30)) + ' MB' FROM {d}.sys.partitions p JOIN {d}.sys.allocation_units a ON a.container_id = p.partition_id WHERE p.object_id = t.object_id) AS [Data Space Used], \
             t.lock_escalation_desc AS [Lock Escalation], CAST(t.is_memory_optimized AS nvarchar(5)) AS [Memory Optimized], \
             t.temporal_type_desc AS [Temporal Type] \
             FROM {d}.sys.tables t JOIN {d}.sys.schemas s ON s.schema_id = t.schema_id WHERE t.object_id = OBJECT_ID({o})",
            d = qi(db),
            o = object(db, schema, name)
        ),
        Kind::View { db, schema, name } | Kind::Procedure { db, schema, name } | Kind::Function { db, schema, name, .. } => format!(
            "SELECT o.name AS [Name], s.name AS [Schema], o.type_desc AS [Type], CONVERT(nvarchar(30), o.create_date, 120) AS [Created Date], \
             CONVERT(nvarchar(30), o.modify_date, 120) AS [Modified Date], \
             CAST(OBJECTPROPERTY(o.object_id, 'IsEncrypted') AS nvarchar(5)) AS [Encrypted], \
             CAST(OBJECTPROPERTY(o.object_id, 'IsSchemaBound') AS nvarchar(5)) AS [Schema Bound] \
             FROM {d}.sys.objects o JOIN {d}.sys.schemas s ON s.schema_id = o.schema_id WHERE o.object_id = OBJECT_ID({o})",
            d = qi(db),
            o = object(db, schema, name)
        ),
        _ => return None,
    })
}

// ----- Scripting --------------------------------------------------------

/// Turns `CREATE PROCEDURE` into `CREATE OR ALTER PROCEDURE` for "Script as CREATE OR ALTER".
pub fn as_alter(definition: &str) -> String {
    let lower = definition.to_ascii_lowercase();
    if let Some(pos) = lower.find("create") {
        let after = &lower[pos + 6..];
        if !after.trim_start().starts_with("or ") {
            return format!("{}CREATE OR ALTER{}", &definition[..pos], &definition[pos + 6..]);
        }
    }
    definition.to_string()
}

/// Turns the `CREATE` (or `CREATE OR ALTER`) that starts a module into `keyword`, e.g. `ALTER` for "Modify".
pub fn retitle(definition: &str, keyword: &str) -> String {
    let lower = definition.to_ascii_lowercase();
    let Some(pos) = lower.find("create") else { return definition.to_string() };
    let mut end = pos + 6;
    let rest = lower[end..].trim_start();
    if let Some(alter) = rest.strip_prefix("or").map(str::trim_start).and_then(|r| r.strip_prefix("alter")) {
        end = lower.len() - alter.len();
    }
    format!("{}{keyword}{}", &definition[..pos], &definition[end..])
}

/// "View Dependencies": what uses this object, and what it uses.
pub fn dependencies_sql(db: &str, schema: &str, name: &str) -> String {
    let o = lit(&format!("{}.{}", qi(schema), qi(name)));
    format!(
        "USE {}\nGO\n\n-- Objects that depend on {schema}.{name}\n\
         SELECT DISTINCT OBJECT_SCHEMA_NAME(d.referencing_id) AS [Schema], OBJECT_NAME(d.referencing_id) AS [Name], o.type_desc AS [Type]\n\
         FROM sys.sql_expression_dependencies d JOIN sys.objects o ON o.object_id = d.referencing_id\n\
         WHERE d.referenced_id = OBJECT_ID({o})\nORDER BY 1, 2;\n\n\
         -- Objects that {schema}.{name} depends on\n\
         SELECT DISTINCT d.referenced_database_name AS [Database], d.referenced_schema_name AS [Schema], d.referenced_entity_name AS [Name], o.type_desc AS [Type]\n\
         FROM sys.sql_expression_dependencies d LEFT JOIN sys.objects o ON o.object_id = d.referenced_id\n\
         WHERE d.referencing_id = OBJECT_ID({o})\nORDER BY 2, 3;\n",
        qi(db)
    )
}

/// A Template Browser template pointed at one database, for "New View..." and friends.
pub fn new_object_script(db: &str, template: &str) -> String {
    let sql = crate::templates::TEMPLATES.iter().find(|t| t.name == template).map_or("", |t| t.sql);
    let body = match sql.strip_prefix("USE ") {
        Some(rest) => rest.split_once("GO\n").map_or(sql, |(_, b)| b.trim_start()),
        None => sql,
    };
    format!("USE {}\nGO\n\n{body}", qi(db))
}

#[cfg(test)]
mod tests {

    #[test]
    fn filter_narrows_the_folder_query() {
        let kind = Kind::TablesFolder { db: "Adv'Works".into() };
        let mut f = Filter::blank();
        f.rows[0].value = "O'Brien_%".into();
        f.rows[1].op = "Equals";
        f.rows[1].value = "Person".into();
        let sql = filtered_children_sql(&kind, Some(&f)).and_then(Result::ok).unwrap_or_default();
        assert!(sql.contains("AND (o.name LIKE N'%O''Brien[_][%]%' AND s.name = N'Person') ORDER BY s.name, o.name"), "{sql}");
        // No values: the plain folder query.
        assert_eq!(filtered_children_sql(&kind, Some(&Filter::blank())), children_sql(&kind).map(Ok));
    }

    #[test]
    fn filter_dates_and_owner() {
        let mut f = Filter::blank();
        f.rows[2].op = "Does not contain";
        f.rows[2].value = "dbo".into();
        f.rows[3].op = "Between";
        f.rows[3].value = "2024-01-01".into();
        f.rows[3].value2 = "2024-12-31".into();
        let c = f.condition("Shop").unwrap_or_default();
        assert!(c.contains("[Shop].sys.database_principals dp WHERE dp.principal_id = COALESCE(o.principal_id, s.principal_id)) NOT LIKE N'%dbo%'"), "{c}");
        assert!(c.contains("CAST(o.create_date AS date) BETWEEN CONVERT(date, N'2024-01-01', 23) AND CONVERT(date, N'2024-12-31', 23)"), "{c}");
        f.rows[3].value2 = "next week".into();
        assert!(f.condition("Shop").is_err());
    }

    #[test]
    fn filtered_label() {
        let mut n = Node::new(1, "Tables", Kind::TablesFolder { db: "x".into() });
        n.set_filter(Some(Filter::blank()));
        assert_eq!(n.label, "Tables (filtered)");
        n.set_filter(Some(Filter::blank()));
        assert_eq!(n.label, "Tables (filtered)");
        n.set_filter(None);
        assert_eq!(n.label, "Tables");
        assert!(!filterable(&Kind::SchemasFolder { db: "x".into() }));
    }
    use super::*;

    #[test]
    fn types() {
        assert_eq!(column_type("nvarchar", "100", "0", "0"), "nvarchar(50)");
        assert_eq!(column_type("varchar", "-1", "0", "0"), "varchar(max)");
        assert_eq!(column_type("decimal", "9", "18", "2"), "decimal(18,2)");
        assert_eq!(column_type("int", "4", "10", "0"), "int");
    }

    #[test]
    fn alter() {
        assert_eq!(as_alter("CREATE PROCEDURE x AS SELECT 1"), "CREATE OR ALTER PROCEDURE x AS SELECT 1");
        assert_eq!(as_alter("create or alter view v as select 1"), "create or alter view v as select 1");
    }

    #[test]
    fn retitles() {
        assert_eq!(retitle("CREATE VIEW v AS SELECT 1", "ALTER"), "ALTER VIEW v AS SELECT 1");
        assert_eq!(retitle("-- x\ncreate or alter proc p as select 1", "ALTER"), "-- x\nALTER proc p as select 1");
        let s = new_object_script("Shop", "Create Table");
        assert!(s.starts_with("USE [Shop]\nGO\n\nCREATE TABLE"), "{s}");
        assert!(new_object_script("Shop", "Create View").starts_with("USE [Shop]\nGO\n\nCREATE OR ALTER VIEW"));
    }
}
