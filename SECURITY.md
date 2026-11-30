# Security

## Reporting a vulnerability

Please report security problems privately through GitHub:
**Security → Report a vulnerability** on https://github.com/LoganHoney/SQLCraft
(a private security advisory). Do not open a public issue for a vulnerability.

Include the SQLCraft version (Help → About), what you did, what happened, and how
serious you think it is. You will get an answer within 7 days.

## Supported versions

Only the latest release gets fixes.

## How SQLCraft handles credentials and connections

- **Passwords** are never written to the settings file. "Remember password" stores
  them in the desktop's keyring (Secret Service: GNOME Keyring or KWallet).
- **Encryption** defaults to *Mandatory*, with the server certificate checked
  (rustls, using AWS-LC). *Strict* (TDS 8) is available for SQL Server 2022 and later.
  Turning encryption off or trusting the server certificate without checking it is
  possible for test servers; both are off by default.
- **Kerberos** (Active Directory) uses the system's GSSAPI library in-process; a
  password typed for sign-in is never passed on a command line.
- **Security changes** (logins, users, roles, permissions) are built with every name
  quoted as an identifier and every value as a string literal. *Script* masks
  passwords, and *OK* will not send a login password over a connection set to
  *Encrypt: Off*.
- **No telemetry.** SQLCraft only connects to the SQL Servers you choose, their
  SQL Browser service, and your domain controllers for Kerberos.
- **Sandbox.** The Flatpak has no access to your home directory; files are opened
  and saved through the desktop's file chooser.

## Releases

Each release lists `SHA256SUMS.txt` and carries a GitHub build provenance
attestation. Check a download with `sha256sum -c SHA256SUMS.txt`, or with
`gh attestation verify <file> --repo LoganHoney/SQLCraft`.

## Known issues

- The *Windows (NTLM)* sign-in uses `sspi` 0.23, which pins `rsa` to the
  pre-release 0.10.0-rc.18. RustSec lists RUSTSEC-2023-0071 (Marvin attack, a
  timing leak when decrypting with an RSA private key) for every `rsa` before
  0.10.0. NTLM itself does not use RSA, and SQLCraft never decrypts with an RSA
  key, so this code path is not reached. It clears when `sspi` moves to `rsa`
  0.10.0. SQL Server logins and Kerberos do not use `sspi` at all.
- Some dependencies are marked unmaintained by RustSec (no known vulnerability):
  `chrono` (RUSTSEC-2026-0543), `paste` (RUSTSEC-2024-0436), `pin-utils`
  (RUSTSEC-2026-0441), and `zbus_names` / `zvariant` / `zvariant_derive`
  (RUSTSEC-2026-0370, -0371, -0372, used by the system keyring).
- The cryptography is not built in a FIPS 140-validated mode.
- Open query windows are saved on exit and restored next time, in plain text in
  SQLCraft's data folder.
