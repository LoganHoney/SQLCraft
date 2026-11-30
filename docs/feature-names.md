# Feature names

SQLCraft keeps the familiar layout, keyboard shortcuts and workflow of the
common Windows SQL Server tools, so people who know them feel at home. Under
the Craft clean-room and naming rules (storytold/craft-contrib
`standards/clean-room.md`, `standards/naming.md`, RFC 0029), the words, names,
icons and colours are our own. This page lists every user-visible name we
changed and why.

The general reasons, referred to below:

- **Own words:** the old label was another product's exact wording; layout and
  behaviour stay, the text is ours.
- **Plainer:** the new label says what happens in everyday words.
- **Trademark:** the old name is, or reads like, another company's product or
  feature name.

## Renamed

| Was | Now | Why |
|---|---|---|
| Object Explorer | Servers | Trademark, plainer |
| Template Browser | Templates | Trademark, plainer |
| Results to Grid / Results to Text | Results as Grid / Results as Text | Own words |
| Results to File | Save Results to File | Plainer |
| Parse | Check Syntax | Plainer |
| Cancel Executing Query | Stop Query | Plainer |
| Specify Values for Template Parameters | Fill In Template Values | Own words, plainer |
| Select Top 1000 Rows | Show First 1000 Rows | Own words |
| Script *X* as ▸ CREATE To ▸ New Query Editor Window / File… / Clipboard | Generate Script ▸ CREATE ▸ In a New Query / Save to File… / Copy to Clipboard | Own words, plainer |
| View Dependencies | Show Dependencies | Own words |
| Modify | Edit Definition | Plainer |
| Execute Stored Procedure | Run Procedure… | Plainer |
| Programmability (folder) | Procedures and Functions | Plainer |
| Connect ▸ Database Engine… | Connect ▸ SQL Server… | Own words; "Database Engine" is the other tool's server-type name |
| Server type: Database Engine (connect dialog row) | removed | Own words; SQLCraft only connects to one kind of server |
| SQLQuery1.sql (tab names) | Query1.sql | Own words |
| Query executed successfully. / Completion time: … | Query finished. / Done. / Finished at … | Own words |
| SQL Server Authentication / Windows Authentication (connect dialog) | SQL Server login / Windows sign-in (NTLM) / Active Directory (Kerberos) | Own words; says which protocol is used |
| Connection time-out | Give up after | Own words, plainer |
| Use custom color | Colour the status bar | Own words, plainer |
| Options >> (connect dialog) | More options | Own words |
| SQL Server files (file filter) | SQL scripts | Own words |
| Show output from | Messages from | Own words |
| The following specified text was not found: … | Not found: … | Own words, plainer |
| Login Properties - *x* / Login - New | Login: *x* / New Login | Own words |
| Database User - *x* / Database User - New | Database User: *x* / New Database User | Own words |
| Server Role Properties - *x* | Server Role: *x* | Own words |
| Database Role Properties - *x* / Database Role - New | Database Role: *x* / New Database Role | Own words |
| User Mapping (page) | Database Access | Plainer |
| Securables (page) | Permissions | Plainer |
| Membership (page) | Roles | Plainer |
| Owned Schemas (page) | Schemas Owned | Own words |
| Users mapped to this login | Databases this login can open | Plainer |
| Map (column) | Open | Plainer |
| Database role membership for: *X* | Roles in *X* | Plainer |
| Enforce password policy | Require a strong password (password policy) | Plainer; keeps the SQL Server term in brackets so admins can match it to `CHECK_POLICY` |
| Enforce password expiration | Make the password expire | Plainer |
| User must change password at next login | Ask for a new password at next sign-in | Plainer |
| Permission to connect to the database engine | Allowed to connect | Plainer |
| Windows authentication / SQL Server authentication (new login) | Windows account / SQL Server login with a password | Plainer |
| SQL Server authentication (status page) | Password sign-in | Plainer |
| "Blue" colour theme (Visual Studio's) | "Slate", with new colours | Own colours; all three themes (Dark, Light, Slate) use our own plum-based palettes with text at 4.5:1 contrast or better |
| Table / View / Stored Procedure / Function Properties - *x*, pages Security Predicates / Extended Properties | Table: *schema.x* (and View:, Procedure:, Function:), pages Row Security (tables only) / Extended Properties | Own words; the General page labels say what each setting does ("Bound to its tables (schema binding)", "Runs as", "New plan every run (recompile)") |
| .desktop GenericName "SQL Server Management Studio", keyword "SSMS" | "SQL Server Tool", keyword removed | Trademark |

Not-yet-built features that the other tool shows greyed out (activity
monitoring, registered servers, tracing, execution plans, table designer,
"Edit Top 200 Rows", policies, facets, shell launchers, reports and others) are
no longer shown at all, so their names do not appear.

## Kept on purpose

These are the names of the thing SQLCraft connects to, used to describe it
factually, not as names for our own features:

- **SQL Server**, **Microsoft SQL Server**, **T-SQL**: the database server and
  its language.
- **SQL Server Agent**, **Jobs**: the server component shown in the tree, named
  as the server names it.
- **Microsoft Entra** (login type): how the server reports `EXTERNAL_LOGIN`
  logins; shown read-only.
- **Windows**, **NTLM**, **Active Directory**, **Kerberos**: the sign-in
  methods, named so an administrator knows which protocol is used.
- **Row-level security**, **security policy**, **extended properties**: SQL
  Server's own names for these features (`CREATE SECURITY POLICY`,
  `sp_addextendedproperty`), used for the object dialog's "Row Security" and
  "Extended Properties" pages so administrators can match them to the T-SQL.
- SQL keywords and catalog terms (`GRANT`, `DENY`, `CREATE`, schema, role,
  login, user, `dbo`, `public`) are part of the language, not product names.
- Generic words such as Properties, Connect to Server, New Query, Execute and
  Results are ordinary software vocabulary.

Code comments still mention the other tool where they explain matching
behaviour (for example, which shortcut or file encoding it uses). They are not
user-visible.

## Trademark search

RFC 0029 asks for a trademark search (USPTO, EUIPO, WIPO) on new feature names
and the app name. **It has not been run yet** for "SQLCraft" or the names
above. It should be done before SQLCraft is listed.
