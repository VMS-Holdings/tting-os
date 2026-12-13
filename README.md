# tting-os

tting-os is a local-first AI work desktop app for **Windows, macOS and Linux**.
It runs tasks, chats, delegated runs, memory and a knowledge graph on your own computer, and adds:

- **Marketplace** — agents, skills and workflows served by the tting service (`api.tting.ai`), installed locally or run in tting.
- **Plugins** — tting-os-only plugins, installed **only** from signed GitHub releases of [`VMS-Holdings/tting-os-plugin`](https://github.com/VMS-Holdings/tting-os-plugin).
- **OAuth-first connections** — third-party MCP servers are connected with OAuth 2.1 (CIMD / DCR / PKCE / resource indicators) wherever the provider allows it.
- **7 UI languages** — English, 日本語, 简体中文, 한국어, Español, Français, Português (Brasil).

> Status: design phase. No application code has been written yet.

## Design

The design documents are maintained in the VMS-Holdings internal workspace and are not published in this repository.

## Secrets policy

No credential of any kind belongs in this repository. Every setting is configured from the in-app **Settings** screen;
secret values are stored only in the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service).
Every push is scanned with gitleaks (`.github/workflows/secret-scan.yml`). Please enable GitHub secret scanning push protection on forks as well.

If you find a leaked secret, do not open a public issue — contact the maintainers privately.
