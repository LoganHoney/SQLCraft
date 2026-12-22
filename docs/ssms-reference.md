# SSMS 22 reference (branch `ssms22-overhaul`)

On this branch SQLCraft follows SQL Server Management Studio 22 as closely as
it can: the same menus, dialog layout, page names, labels, status texts and
script output. The owner chose this on purpose ("spitting image, we can change
it later"). It goes against the clean-room wording rule in `AGENTS.md` (rule
23) and against `docs/feature-names.md`. Decide which wording wins before this
merges to `main`.

The behaviour was written from Microsoft Learn documentation of SSMS and
SQL Server. No SSMS code, install or assets were used. Icons are drawn in code
(`src/icons.rs`).

## Dialog shell

Every properties dialog and task uses one layout (`tasks::left_pane_ui`):

- On the left: **Select a page**, then **Connection** (Server, Connection,
  View connection properties) and **Progress** (Ready / Executing).
- At the top: **Script ▾** (Script Action to New Query Window / File /
  Clipboard; Job is not built yet) and **Help**.
- At the bottom: **OK** and **Cancel**. Wizards use < Previous, Next >,
  Finish and Cancel instead.

## What is covered

| SSMS feature | SQLCraft file | Notes |
|---|---|---|
| Results grid: click a cell, row number or column header; drag; Shift+click; Ctrl+click; corner = select all; arrows, Shift+arrows, Home/End, Ctrl+Home/End, Page Up/Down. Context menu Copy (Ctrl+C), Copy with Headers (Ctrl+Shift+C), Select All (Ctrl+A), Save Results As..., Page Setup..., Print... | `grid.rs`, `query_ui.rs` | Copy is tab-separated, NULL as `NULL`, only the rows and columns the selection touches. Tools > Options has Include column headers when copying or saving the results (off) and Retain CR/LF on copy or save (off). Save Results As offers CSV and Text (Tab delimited) and always writes headers, like SSMS 22.10's Save dialog with its header box ticked. Learn has no page for the grid menu; it follows SSMS 19-22 |
| Object Explorer Filter Settings (Tables, Views, Stored Procedures, Functions folders): Name, Schema, Owner, Creation Date with Contains / Equals / Does not contain and date comparisons | `explorer.rs`, `dialogs.rs` | Folder reads "(filtered)"; Filter ▸ Remove Filter or Clear Filter restores it; the toolbar funnel opens it for the selected folder |
| Database Properties (General, Files, Filegroups, Options, Change Tracking, Permissions, Extended Properties, Query Store) | `dbprops.rs` | Property grid with categories and a description area |
| New Database | `dbprops.rs` | Files follow the name as you type (`db`, `db_log`) |
| Server Properties (General, Memory, Processors, Security, Connections, Database Settings, Advanced, Permissions) | `dbprops.rs` | `sp_configure` runs inside `show advanced options` and `RECONFIGURE WITH OVERRIDE` |
| Login / User / Server role / Database role / Schema properties | `security.rs`, `security_ui.rs` | Same page names as SSMS; Schema has General, Permissions, Extended Properties |
| Table Properties (General, Permissions, Change Tracking, FileTable, Storage, Security Predicates, Extended Properties) | `objprops.rs` | Pages and labels from Learn's "Table Properties - SSMS"; Lock Escalation, Change Tracking and FileTable namespace can be changed |
| View, Stored Procedure and Function Properties (General, Permissions, Extended Properties) | `objprops.rs` | |
| Permissions page (server, database, schema, object) | `props.rs` (`PermGrid`) | Users or roles with Search... (Select Users or Roles, Browse for Objects), Explicit grid (Permission, Grantor, Grant, With Grant, Deny), Effective tab, Column Permissions..., and the View server / database / schema permissions links |
| Script *X* as CREATE / DROP / DROP And CREATE / SELECT / INSERT / UPDATE / DELETE / EXECUTE | `scripting.rs` | SSMS headers (`/****** Object: ... Script Date: ******/`), `SET ANSI_NULLS`, inline PK `WITH (PAD_INDEX ...)` |
| Generate and Publish Scripts wizard | `genscripts.rs` | Choose Objects, Set Scripting Options (Advanced), Summary, Save Scripts |
| Back Up Database, Restore Database | `tasks.rs` | Same statement shape SSMS writes (`NOFORMAT, NOINIT, NAME = ..., SKIP, NOREWIND, NOUNLOAD, STATS = 10`) |
| Attach, Detach, Shrink (database and files), Delete Object, Execute Procedure | `tasks.rs` | |
| Edit Top 200 Rows | `editrows.rs` | Saves a row when you leave it or press Enter; each change must touch exactly one row |
| Activity Monitor | `activity.rs` | Overview, Processes (Kill Process), Resource Waits, Data File I/O, Recent and Active Expensive Queries |
| IntelliSense | `intellisense.rs` | Schemas, objects, columns and aliases; nine rows before it scrolls |
| Query Options | `dialogs.rs` | Execution General / Advanced / ANSI, Results |
| Messages tab | `app.rs`, `db.rs` | `Commands completed successfully.`, `(n rows affected)`, `Completion time: ...`, `Query was canceled by user.` |

## Not built yet

Execution plans, the table designer, Agent job editing, Script Action to Job,
Help, Database Diagrams, XEvent Profiler and Microsoft Entra ID sign-in.

## Screenshot automation

Build with `--features test-hooks`, then:

- `SQLCRAFT_TEST_CONNECT="host,port|login|password"` connects at start.
- `SQLCRAFT_TEST_OPEN` opens one thing after connecting: `dbprops:DB`,
  `srvprops`, `newdb`, `backup:DB`, `restore:DB`, `shrink:DB`, `detach:DB`,
  `gen:DB`, `activity`, `edit:db.schema.table`, `select:...`, `script:...`,
  `exec:...`, `login:name`, `query:SQL` (opens) or `run:SQL` (opens and runs).
- `SQLCRAFT_TEST_TYPE` types text into the focused editor three seconds
  after connecting, one character a frame.
- `SQLCRAFT_TEST_EXPAND=Databases/AdventureWorks2022/Tables` opens each node of the path as it loads and selects the last.
- `SQLCRAFT_TEST_CLIP=/path` also writes whatever the results grid copies to that file (there is no clipboard tool in the test image).
- `SQLCRAFT_TEST_TYPE` takes key tokens: `{copy}` (Ctrl+C), `{copyh}` (Ctrl+Shift+C), `{all}` (Ctrl+A), `{down}`, `{sdown}`, `{right}`, `{sright}` (Shift+arrow).
- `SQLCRAFT_TEST_CLICKS_AT` / `SQLCRAFT_TEST_TYPE_AT` move the first click / first typed character to that many seconds after connecting (defaults 4 and 3).
- `SQLCRAFT_TEST_CLICKS="x,y x,y"` clicks those points, 1.5 seconds apart,
  starting four seconds after connecting.
- `SQLCRAFT_TEST_PAGE` opens the dialog at a page (`Permissions`; a number for
  the login/user/role/schema dialogs). `tblprops:`, `viewprops:`, `procprops:`
  (`db.schema.name`) and `schema:db.name` open those dialogs.

## How the Effective tab works

SSMS's documentation says the Effective tab combines explicit permissions with
those from role membership, and that a deny overrides grants. SQLCraft gets
that from SQL Server itself: it runs `sys.fn_my_permissions` for the securable
while impersonating the user (`EXECUTE AS USER`, or `EXECUTE AS LOGIN` on the
server page) inside `sp_executesql`, with `REVERT` on success and on error.
Roles cannot be impersonated, so a role's Effective tab shows SQL Server's
error. The documentation does not say how SSMS computes the tab.

Release builds leave the feature off, so none of this ships.
