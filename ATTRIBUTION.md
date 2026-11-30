# Attribution

Every asset SQLCraft ships, and all code it vendors, with where it came from and its licence.
Rust crates pulled in through `Cargo.lock` are listed with their licences in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) (regenerate it with
`python3 tools/third-party-licenses.py`).

## Assets

| Path | What | Author | Source | Licence | How it was made |
| --- | --- | --- | --- | --- | --- |
| `flatpak/io.github.loganhoney.SQLCraft.svg` | App icon: a database with a query lens | SQLCraft contributors | this repository | MIT OR Apache-2.0 | Original work, written by hand as SVG (2026-11-30) |

## Fonts (bundled through a dependency)

SQLCraft adds no font files of its own. The UI uses the fonts that `epaint_default_fonts`
0.37.0 (an egui dependency, from crates.io) embeds:

| Font | Author | Licence | Notes |
| --- | --- | --- | --- |
| Ubuntu Light | Dalton Maag / Canonical | Ubuntu-font-1.0 | `fonts/UFL.txt` in the crate |
| Hack Regular | Source Foundry Authors (derived from DejaVu and Bitstream Vera) | MIT AND Bitstream-Vera | `fonts/Hack-Regular.txt` in the crate |
| Noto Emoji Regular | Google | OFL-1.1 | `fonts/OFL.txt` in the crate; tree icons are drawn with its glyphs |
| emoji-icon-font, egui-icons | John Slegers; egui contributors (subset) | MIT | `fonts/emoji-icon-font-mit-license.txt` in the crate |

Fonts installed on the user's machine are not read or embedded.

## Vendored code

| Path | Upstream | Version | Licence | Changes |
| --- | --- | --- | --- | --- |
| `vendor/tiberius/` | https://github.com/prisma/tiberius (crates.io `tiberius`) | 0.13.0 | MIT OR Apache-2.0 (`LICENSE-MIT.txt`, `LICENSE-APACHE.txt` kept) | Adds `QueryStream::drain_events()`, `TokenDone::row_count()` and `Config::service_principal_name()`. Changed files carry a "Changed by SQLCraft" line; [vendor/tiberius/PATCHED.md](vendor/tiberius/PATCHED.md) lists them. |

## Built into the Flatpak

| Component | Source | Version | Licence |
| --- | --- | --- | --- |
| MIT Kerberos (krb5), for Active Directory sign-in | https://kerberos.org/dist/krb5/1.22/krb5-1.22.3.tar.gz (sha256 pinned in the manifest) | 1.22.3 | BSD-2-Clause-style MIT notice, with the component notices in krb5's `NOTICE` file |
| freedesktop runtime 25.08 | Flathub | 25.08 | Installed by Flatpak, not shipped in the bundle |
