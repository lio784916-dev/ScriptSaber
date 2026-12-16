# ScriptSaber エージェント起動ツール（`tools/agents/`）

リポジトリのクローンまたは `git worktree` を **1 つの独立した作業枠** として扱い、調査・実装・受け入れ・統合を行うための最小スクリプト群です。中央の状態ファイルを持たないため、クローンや worktree を増やすだけで並列環境を増やせ、不要になればフォルダーごと削除できます。

## 構成

| ファイル | 役割 |
| --- | --- |
| `research.md` / `Research.ps1` | 指定コミット（既定 `HEAD`）の読み取り専用調査 |
| `implement.md` / `Implement.ps1` | 作業ブランチでの実装・自動テストと自動コミット（`-NoCommit` 可） |
| `accept.md` / `Accept.ps1` | 自動機械検査（`Status.ps1 -Check`・`CheckDocLinks.ps1`・`ReadBudget.ps1 -Strict`・`cargo test`）と独立レビュー |
| `Merge.ps1` | 人の承認後、主ツリーのクリーンな `main` へ確定コミットを `--squash` で 1 コミット統合 |
| `Common.ps1` | 1 作業ツリー 1 排他ロック、再委任防止、Codex CLI 起動・タイムアウト・ログ保存 |

## 前提

- Windows PowerShell 5.1 / PowerShell 7 のどちらでも動作します（`pwsh` 必須ではありません）。
- 調査・実装・受け入れの AI 実行には、認証済みの Codex CLI（`codex`）が必要です。未導入環境では実行時に即エラーで終了します。
- モデルや推論強度は `-Model`・`-Effort` で直接指定するか、ローカルの TOML プロファイル（`.codex/agents/<名前>.toml` または `.local-notes/codex/agents/<名前>.toml`）を `-Profile <名前>` で指定します。省略時は Codex CLI の既定設定を使います。

## 使い方の例

### 1. 作業枠を増やす（クローンまたは worktree）

```powershell
# 任意の場所に worktree を 1 つ追加する（不要になったら git worktree remove で削除）
git worktree add --detach ..\ScriptSaber-slot-a main
```

クラウドや別マシンでは通常どおりリポジトリを `git clone` するだけで同じスクリプトが使えます。

### 2. 調査（読み取り専用）

```powershell
powershell -NoProfile -File tools/agents/Research.ps1 -Question 'T06 に関わる公開 API を調べて'
```

### 3. 実装（専用 worktree / クローン内で実行）

```powershell
# 新規ブランチを切って実装し、変更を自動コミットする
powershell -NoProfile -File tools/agents/Implement.ps1 -Task T06 -Branch codex/t06 -Instructions '合意済みの仕様に従って実装する'

# 既存作業ブランチ上で修正を続ける
powershell -NoProfile -File tools/agents/Implement.ps1 -Branch codex/t06 -Instructions 'レビュー指摘を修正する'
```

- 誤爆防止のため、`main` ブランチ上での直接実行は拒否します（`-Branch` で作業ブランチを指定してください）。
- 同じ作業ツリーでの二重起動は `target/agent-runs/.agent.lock` の OS ロックで即座に拒否します。

### 4. 受け入れ（専用 worktree / クローンで対象ブランチをチェックアウトして実行）

```powershell
powershell -NoProfile -File tools/agents/Accept.ps1 -Base main -Task T06
```

- 機械検査（`git diff --check`・`Status.ps1 -Check`・`CheckDocLinks.ps1`・`ReadBudget.ps1 -Strict`・`cargo test --workspace --locked --offline`）をすべて通したうえで、独立レビュー担当を起動します。
- 終了コードは `0`（`PASS`）、`2`（`BLOCK`）、`3`（`ESCALATE`）、`1`（実行失敗・機械検査不合格）です。
- Beat Saber 実機検証が必要な場合は、このスクリプトとは分離して [TestHarness CLI](../../docs/guides/test-harness.md)（`tools/TestHarness/Run.ps1`）を直接実行します。

### 5. 統合（人の承認後、主ツリーの `main` で実行）

```powershell
powershell -NoProfile -File tools/agents/Merge.ps1 -Candidate codex/t06 -ExpectedHead <40桁SHA> -Message 'Implement mesh copy, inflate, and invert' -Approved
```

- `main` がクリーンであり、かつ `$Candidate` の実 SHA が `-ExpectedHead` と一致し、`main` が祖先である場合だけ `--squash` で 1 コミットに統合します。

## 実行記録

各実行の依頼文・標準出力 JSONL・標準エラー・回答・メタデータは、その作業ツリーの `target/agent-runs/<role>-<日時>-<id>/` に保存されます（Git 管理外）。
