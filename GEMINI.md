@AGENTS.md

## 作業モデルの呼び出し

作業モデルへの委任には、リポジトリルートから `.\tools\ai.ps1 -Harness gemini` を使う（調査は `-ReadOnly`、補欠は `-Backend OpenCode`）。
モデルと推論レベルは [Codex モデル選択ガイド](docs/codex-model-routing.md) に従って `-Model`・`-Effort` で指定する（省略時は `ai.ps1` の既定値を使う）。
