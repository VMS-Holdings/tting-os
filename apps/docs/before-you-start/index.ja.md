---
title: はじめる前に
summary: AI CLI を準備する方法。ないとアプリは動作しません。
group: start
order: 1
---

tting-task-manager は、このコンピューターにインストールされた AI CLI を使って動きます。**Claude Code か Antigravity がないと動作しません。** 使っているほうを 1 つ準備すれば十分です。

| CLI | ログイン |
|---|---|
| Claude Code | Claude のサブスクリプション (Pro・Max・Team・Enterprise) または Claude Console アカウント |
| Antigravity | Google アカウント |

Codex と Grok は、使用量の表示とアカウントの切り替えにだけ使います。これだけでは仕事を任せられません。

## インストールする

![AI CLI の準備画面: インストールするボタンと自分で実行するコマンド](shots/setup.ja.png)

アプリを初めて開くと **AI CLI を準備してください** の画面が出ます。**インストールする**を押すと、アプリが公式のインストールコマンドを実行します。ターミナルで自分でインストールしてもかまいません。

macOS:

```
curl -fsSL https://claude.ai/install.sh | bash
curl -fsSL https://antigravity.google/cli/install.sh | bash
```

Windows PowerShell:

```
irm https://claude.ai/install.ps1 | iex
irm https://antigravity.google/cli/install.ps1 | iex
```

## ログインする

インストールが終わったら**ブラウザーでログイン**を押します。Windows の Antigravity では**ターミナルでログイン**を押します。すでにターミナルでログインしていれば、アプリがそのログインを見つけてすぐに使えます。

Claude Code を API キーやクラウドのアカウント (Amazon Bedrock・Google Vertex AI) で使っている場合も、そのまま動きます。

## CLI がないとき

**準備せずに見て回る**を押すと画面は見られますが、チャット・Run・タスクの判定は止まったままです。画面のいちばん上の**準備する**からいつでも戻れます。

どちらか 1 つだけを準備した場合は、その CLI のモデルで動きます。仕事ごとに使うモデルは設定 → **モデル**で選びます。
