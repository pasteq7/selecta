# Security

Selecta is pre-release software with no published builds. If you find a security problem, please report it privately instead of opening a public issue: use GitHub's **Report a vulnerability** option on the Security tab of this repository.

Areas where a report is especially useful:

- Escaping a profile or music-folder boundary (path validation, imports, ZIP extraction, junctions and symlinks).
- Reading or leaking stored API keys.
- The UI or remote content gaining native privileges (Tauri capabilities, CSP, the local artwork protocol).
- The external-program runner executing something the user did not configure.

How the boundaries are meant to work is described in [docs/product/ARCHITECTURE.md](docs/product/ARCHITECTURE.md).
