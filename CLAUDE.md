@AGENTS.md

## 作業モデルの呼び出し

作業モデルへの委任には既定で Codex を使う。リポジトリのルートから PowerShell で `tools/ai.ps1` を実行する。モデルと推論レベルは [Codex モデル選択ガイド](docs/codex-model-routing.md) とタスクの計画に従って `-Model`・`-Effort` で指定する（省略時は調査 `gpt-6-luna` / `high`、実装 `gpt-6.2-sol` / `medium`）。特に指定が無い場合でも、メインのコンテキストを極力綺麗に保つため、積極的に調査と実装を委任する。


- 委任する調査には `.\tools\ai.ps1 -Harness claude -ReadOnly -Model <モデル> -Effort <レベル> "<指示>"` を使う。
- 委任する実装には `.\tools\ai.ps1 -Harness claude -Model <モデル> -Effort <レベル> "<指示>"` を使う。
- Codex の利用枠が切れたときなどの補欠として `-Backend OpenCode` を指定できる。

各試行の受け入れ判定と所見は [委任履歴の記録](README.md#委任履歴の記録) の手順で記録する。
