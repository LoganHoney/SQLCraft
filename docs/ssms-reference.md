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
| Database Properties (General, Files, Filegroups, Options, Change Tracking, Permissions, Extended Properties, Query Store) | `dbprops.rs` | Property grid with categories and a description area |
| New Database | `dbprops.rs` | Files follow the name as you type (`db`, `db_log`) |
| Server Properties (General, Memory, Processors, Security, Connections, Database Settings, Advanced, Permissions) | `dbprops.rs` | `sp_configure` runs inside `show advanced options` and `RECONFIGURE WITH OVERRIDE` |
| Login / User / Server role / Database role / Schema properties | `security.rs`, `security_ui.rs` | Same page names as SSMS |
| Table, view, procedure and function Properties | `security.rs`, `security_ui.rs` | General, Permissions, Security Predicates, Extended Properties |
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

Release builds leave the feature off, so none of this ships.
