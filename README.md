<p align="center">
  <img src="flatpak/io.github.loganhoney.SQLCraft.svg" width="96" height="96" alt="SQLCraft" />
</p>

<h1 align="center">SQLCraft</h1>

<p align="center">
  <strong>A desktop tool for Microsoft SQL Server on Linux, written in Rust.</strong><br />
  Browse a server, write and run T-SQL, and manage logins, users, roles and permissions.
  Sign in with a SQL Server login, Windows (NTLM) or Active Directory (Kerberos).
</p>

<p align="center">
  <a href="https://github.com/LoganHoney/SQLCraft/releases/latest">Download</a> ·
  <a href="docs/feature-names.md">Feature names</a> ·
  <a href="SECURITY.md">Security</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <a href="https://github.com/LoganHoney/SQLCraft/actions/workflows/flatpak.yml?query=branch%3Amain"><img src="https://github.com/LoganHoney/SQLCraft/actions/workflows/flatpak.yml/badge.svg?branch=main" alt="Build" /></a>
  <a href="https://github.com/LoganHoney/SQLCraft/releases/latest"><img src="https://img.shields.io/github/v/release/LoganHoney/SQLCraft?label=release" alt="Latest release" /></a>
  <a href="#licence"><img src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue" alt="Licence" /></a>
</p>

SQLCraft is early (0.3.x) and Linux-only for now. If you have used the usual
Windows SQL Server tools, the layout and keyboard shortcuts will feel familiar;
the wording, icons and colours are SQLCraft's own.

## Download

Get `sqlcraft-<version>-linux-x86_64.flatpak` from the
[latest release](https://github.com/LoganHoney/SQLCraft/releases/latest)
(`SQLCraft.flatpak` there is the same file). Check it against `SHA256SUMS.txt`
from the same release, and optionally verify where it was built:

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
gh attestation verify sqlcraft-*-linux-x86_64.flatpak --repo LoganHoney/SQLCraft
```

Then install and run it:

```sh
flatpak install --user sqlcraft-*-linux-x86_64.flatpak
flatpak run io.github.loganhoney.SQLCraft    # or "SQLCraft" in the app menu
```

The freedesktop 25.08 runtime comes from Flathub automatically (Bazzite and
most Flatpak desktops already have Flathub set up).

## What works

- **Connect** to `host`, `host,port`, `host\instance` (through SQL Browser) or
  `tcp:host,port`, with encryption options, a time limit, and an optional
  status-bar colour per connection (red for production, say). Passwords can be
  kept in the system keyring.
- **Sign in** with a SQL Server login, Windows sign-in (NTLM, `DOMAIN\user` and
  password) or Active Directory (Kerberos, see below).
- **Servers tree:** databases (user and system) with tables, views, procedures
  and functions, and security; table columns, keys, indexes and triggers;
  server logins, server roles, credentials and SQL Server Agent jobs. The
  Properties window shows details of the selected item.
- **Right-click actions:** show the first 1000 rows, generate CREATE, ALTER,
  SELECT, INSERT, UPDATE, DELETE, DROP or EXECUTE scripts (into a new query, a
  file or the clipboard), edit a definition, run a procedure, show
  dependencies, rename, refresh, and delete (which opens the `DROP` statement
  for you to review and run).
- **Query tabs:** T-SQL highlighting, line numbers, `GO` and `GO n` batches,
  F5 runs the selection if there is one, Check Syntax, Stop Query (stops it on
  the server), find and replace, go to line, comment, indent and case commands,
  and templates with fill-in values. Each tab has its own connection and shows
  the server, database, login and session in its caption.
- **Results** as a grid (one per result set, NULLs marked, copy with or without
  headers, export to CSV), as text, or saved to a file, plus a Messages tab
  with `PRINT` output, row counts, and errors numbered by the line in your
  script.
- **Object properties** (right-click a table, view, procedure or function →
  Properties): owner, dates and settings (rows and space used for tables;
  who a procedure or function runs as), who can use it (grant, deny or
  revoke), the row-level security policies on a table, and extended
  properties, which you can add, change or delete.
- **Security:** create and edit logins, database users, and server and
  database roles: passwords and password policy, server roles, which databases
  a login can open and its roles there, owned schemas, and GRANT / DENY /
  REVOKE permissions. The Script button shows the SQL before anything runs, with
  passwords masked.
- **Files:** open and save `.sql` files (UTF-16 files from Windows tools are
  read correctly), recent files, and unsaved tabs restored on the next start.
- **Themes:** Dark, Light and Slate, all with text at 4.5:1 contrast or better.
- **Docking:** the Servers, Properties, Output and Templates windows can be
  dragged, docked, tabbed together or floated. Window → Reset Layout puts them
  back.

- **SSMS 22 dialogs** (branch `ssms22-overhaul`): Database, Server and object
  Properties, New Database, Back Up and Restore Database, Attach, Detach,
  Shrink, Generate and Publish Scripts, Edit Top 200 Rows, Activity Monitor,
  IntelliSense and Query Options. Each uses SSMS's layout: pages on the left, a
  Script menu at the top, OK and Cancel at the bottom. See
  [docs/ssms-reference.md](docs/ssms-reference.md).

Not yet: execution plans, a table designer, Agent job editing, Microsoft
Entra ID sign-in, macOS and Windows builds.

### Updating on Bazzite or Fedora

`tools/sqlcraft-update.sh` installs the latest release if it is newer than the
one you have. It checks the download against the release's `SHA256SUMS.txt`
and refuses to install if they don't match.

```sh
curl -fsSLO https://raw.githubusercontent.com/LoganHoney/SQLCraft/main/tools/sqlcraft-update.sh
less sqlcraft-update.sh            # read it first
bash sqlcraft-update.sh            # or --check to only compare, --force to reinstall
```

### Keyboard shortcuts

| Keys | Command |
|---|---|
| F5 or Ctrl+E / Ctrl+F5 / Alt+Break | Run / Check Syntax / Stop Query |
| Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S, Ctrl+F4 | New query, Open, Save, Save All, Close |
| Ctrl+R / Ctrl+D / Ctrl+T / Ctrl+Shift+F | Show or hide results / as grid / as text / to a file |
| Ctrl+F, Ctrl+H, F3, Ctrl+G | Find, Replace, Find next, Go to line |
| Ctrl+K Ctrl+C / Ctrl+K Ctrl+U | Comment / Uncomment lines |
| Ctrl+Shift+U / Ctrl+Shift+L | Uppercase / Lowercase |
| Tab / Shift+Tab on a selection | Indent / Outdent |
| Ctrl+Shift+M | Fill in template values |
| Alt+F1, Ctrl+1, Ctrl+2 | `sp_help`, `sp_who`, `sp_lock` |
| F8, F4, Ctrl+Alt+T, Ctrl+Alt+O | Servers, Properties, Templates, Output |
| Ctrl+Tab, Shift+Alt+Enter | Next query, Full screen |

Help → Keyboard Shortcuts shows the same list in the app.

## Active Directory

Choose **Active Directory (Kerberos)** and either:

- leave the user name and password blank to use the Kerberos ticket you already
  have (you signed in to a domain-joined machine, or ran
  `kinit user@CORP.EXAMPLE.COM`); or
- type `user@CORP.EXAMPLE.COM` (or `CORP\user`) and your password, and SQLCraft
  gets a ticket for you, as `kinit` does.

The dialog shows which domain account you are signed in as. Use the server's
full DNS name (`sql01.corp.example.com`); short names are expanded through DNS.
If the domain registered a different service principal, set it under
More options → Service principal (SPN).

The Flatpak reads the host's `/etc/krb5.conf` (read-only) and uses the KCM
ticket cache that Fedora-based systems such as Bazzite use by default, so
tickets from `kinit` on the host and from SQLCraft are shared. For the domain
to be found, the machine needs either `realm join`, or a `krb5.conf` with
`default_realm` (DNS SRV records locate the domain controllers).

## Security

Every name and value that reaches SQL is quoted, non-test code is not allowed
to panic, `unsafe` code is limited to the Kerberos module, and saved passwords
go only to the system keyring. Known issues and how to report a vulnerability
privately are in [SECURITY.md](SECURITY.md).

## Build from source

```sh
cargo run --release                     # run the app
cargo test --locked && cargo clippy --all-targets
flatpak/build.sh                        # build and install the Flatpak for your user
flatpak/build.sh --bundle               # also write SQLCraft.flatpak
```

The Flatpak build needs `flatpak` and `flatpak-builder` (on Bazzite,
`flatpak install flathub org.flatpak.Builder` and use
`flatpak run org.flatpak.Builder` in place of `flatpak-builder`). Kerberos is
the `kerberos` cargo feature, which the Flatpak turns on; it needs MIT krb5
headers and libclang. After changing `Cargo.lock`, run
`python3 flatpak/gen-cargo-sources.py` and `python3 tools/third-party-licenses.py`.

Every push to `main` builds the Flatpak in GitHub Actions; a `v*` tag that
matches the version in `Cargo.toml` publishes a release with the bundle,
`SHA256SUMS.txt` and a build-provenance attestation.

The code layout is described in [AGENTS.md](AGENTS.md). `vendor/tiberius` is
the tiberius 0.13 SQL Server driver with a small patch for messages and row
counts (see `vendor/tiberius/PATCHED.md`).

## Licence

SQLCraft is licensed under either the [MIT licence](LICENSE-MIT) or the
[Apache License 2.0](LICENSE-APACHE), at your option. Third-party licences are
in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) and
[ATTRIBUTION.md](ATTRIBUTION.md).

Microsoft and SQL Server are trademarks of Microsoft Corporation. SQLCraft is
an independent project and is not affiliated with or endorsed by Microsoft.
