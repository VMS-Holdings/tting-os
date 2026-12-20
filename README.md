# tting-task-manager

tting-task-manager is a local-first AI work desktop app for **Windows, macOS and Linux**.
It runs tasks, chats, delegated runs, memory and a knowledge graph on your own computer, and adds:

- **Marketplace** — agents, skills and workflows served by the tting service (`api.tting.ai`), installed locally or run in tting.
- **Plugins** — tting-task-manager-only plugins, installed **only** from signed GitHub releases of [`VMS-Holdings/tting-task-manager-plugin`](https://github.com/VMS-Holdings/tting-task-manager-plugin).
- **Browser sign-in for connections** — third-party MCP servers are connected by signing in with your browser (OAuth 2.1 with CIMD / DCR / PKCE / resource indicators; GitHub through `gh`). There are no API keys to paste and no OAuth apps to register.
- **7 UI languages** — English, 日本語, 简体中文, 한국어, Español, Français, Português (Brasil).

> Status: early development. The foundation (settings, secret store, 7 languages, desktop shell, CI on three OSes,
> automatic releases) is in place; tasks, chats and runs come next. Builds are unsigned previews.

## Develop

Requirements: Rust (stable), Node.js 22, pnpm 10, and CMake (`brew install cmake` on macOS) — CMake builds whisper.cpp,
which voice mode uses to turn speech into text on your computer. On Linux, the Tauri system packages listed in `.github/workflows/ci.yml`.

```bash
cd apps
pnpm install
pnpm desktop            # runs the app (servers are started by the desktop app)
cargo test --workspace  # Rust tests
pnpm i18n:check         # every UI string must exist in all 7 languages
```

Use `TTING_HOME=/some/empty/folder` to run against a throwaway data folder instead of `~/.tting`.

## Releases

Releases (`app-v0.1.<N>`) are currently built locally on an Apple Silicon Mac with `bash apps/scripts/release.sh`
and published for macOS (Apple Silicon) only. Windows and Linux builds are paused. Versions are never bumped by hand.

To install the latest release on a Mac, run `make tting` at the repository root. It downloads the newest release,
checks its SHA-256, installs it as `/Applications/tting-task-manager.app`, clears the quarantine flag and removes the app installed
under the names it had before it was renamed. Your data in `~/.tting` is kept.

## Design

The design documents are maintained in the VMS-Holdings internal workspace and are not published in this repository.

## Secrets policy

No credential of any kind belongs in this repository. Every setting is configured from the in-app **Settings** screen;
secret values are stored only in the secret store (an encrypted file on macOS, Windows Credential Manager, Linux Secret Service).
Every push is scanned with gitleaks (`.github/workflows/secret-scan.yml`). Please enable GitHub secret scanning push protection on forks as well.

If you find a leaked secret, do not open a public issue — contact the maintainers privately.
