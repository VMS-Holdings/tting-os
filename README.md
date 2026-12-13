# tting-os

tting-os is a local-first AI work desktop app for **Windows, macOS and Linux**.
It runs tasks, chats, delegated runs, memory and a knowledge graph on your own computer, and adds:

- **Marketplace** — agents, skills and workflows served by the tting service (`api.tting.ai`), installed locally or run in tting.
- **Plugins** — tting-os-only plugins, installed **only** from signed GitHub releases of [`VMS-Holdings/tting-os-plugin`](https://github.com/VMS-Holdings/tting-os-plugin).
- **OAuth-first connections** — third-party MCP servers are connected with OAuth 2.1 (CIMD / DCR / PKCE / resource indicators) wherever the provider allows it.
- **7 UI languages** — English, 日本語, 简体中文, 한국어, Español, Français, Português (Brasil).

> Status: design phase. This repository currently contains the design blueprint only.

## Design blueprint

The implementation-grade design lives in [`docs/design/`](./docs/design/) (written in Korean):

| # | Document |
|---|---|
| 00 | [Overview & architecture](./docs/design/00-overview-and-architecture.md) |
| 01 | [Monorepo & modules](./docs/design/01-monorepo-and-modules.md) |
| 02 | [Settings & secrets](./docs/design/02-settings-and-secrets.md) |
| 03 | [Marketplace](./docs/design/03-marketplace.md) |
| 04 | [Plugins](./docs/design/04-plugins.md) |
| 05 | [MCP & OAuth](./docs/design/05-mcp-and-oauth.md) |
| 06 | [Internationalization](./docs/design/06-i18n.md) |
| 07 | [Cross-platform](./docs/design/07-cross-platform.md) |
| 08 | [CI/CD & release](./docs/design/08-ci-cd-and-release.md) |
| 09 | [Roadmap & open questions](./docs/design/09-roadmap-and-open-questions.md) |

## Secrets policy

No credential of any kind belongs in this repository. Every setting is configured from the in-app **Settings** screen;
secret values are stored only in the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service).
Every push is scanned with gitleaks (`.github/workflows/secret-scan.yml`). Please enable GitHub secret scanning push protection on forks as well.

If you find a leaked secret, do not open a public issue — contact the maintainers privately.
