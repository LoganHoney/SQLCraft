# Contributing to SQLCraft

Thanks for helping. SQLCraft follows the Craft suite's shared rules; [AGENTS.md](AGENTS.md)
has them in full, for people and coding agents alike. In short:

- **Open an issue first** for anything beyond a small fix, and say there that you are
  working on it.
- **One change per pull request**, with a test that fails without it when it fixes a bug.
- **Never crash.** Return errors instead of panicking; treat what the server and files
  send as hostile.
- **Clean room.** SQLCraft follows the layout and keyboard conventions database tools
  share, but its wording, icons and colours are our own. Do not copy text, icons,
  colours or screenshots from another product. Name features in plain words; see
  [docs/feature-names.md](docs/feature-names.md).
- **Licences.** New dependencies must use a licence on the allowlist in
  [deny.toml](deny.toml). Record any asset in [ATTRIBUTION.md](ATTRIBUTION.md) in the
  same change.
- **Security problems** go to a private security advisory, never a public issue: see
  [SECURITY.md](SECURITY.md).

## Building

```sh
cargo test --locked
cargo run                       # without Kerberos
cargo run --features kerberos   # needs MIT krb5 headers and libclang
flatpak/build.sh                # Flatpak, installed for your user
```

Contributions are licensed under MIT OR Apache-2.0, like the rest of the project.
