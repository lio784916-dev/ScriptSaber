@AGENTS.md

## 作業モデルの呼び出し

作業モデルへの委任には、Codex を既定のバックエンドとして呼び出す `tools/ai.ps1` を使う。リポジトリのルートから PowerShell で実行する。

- 調査・計画は `.\tools\ai.ps1 -ReadOnly "<指示>"` で委任する。
- 人と合意した実装は `.\tools\ai.ps1 "<指示>"` で委任する。

オプションと OpenCode の利用方法は [README](README.md#作業モデルへの委任) を参照する。
