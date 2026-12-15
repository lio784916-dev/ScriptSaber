---
phase: now
---

# T152: 実機テストサービスの分離実装（`N = 1` 直列キュー・DLL 3 本受け渡し）

## 目的

開発ワーカー（ローカル `git worktree` 等）や PR 受け入れから、ソース切替やゲームフォルダ管理を意識せずに PC Mod の実機テストを依頼できるよう、[TestHarness CLI](../../tools/TestHarness/Run.ps1) の「ビルド」と「配置・起動・計測」を切り離し、固定スロット（初期 `N = 1`）で受け付ける **実機テストサービス** を実装する。

## 背景と確定方針（実機検証結果）

- FPFC での 2 インスタンス同時起動実験（1.40.8＋1.39.1・1.40.8×2 の Smoke 12/12・Motion 4/4 合格）により、Unity / SteamAPI 上の多重起動自体は可能と確認できた一方、`%USERPROFILE%\AppData\LocalLow\Hyperbolic Magnetism\Beat Saber\PlayerData.dat.tmp` への同時書き込み競合（約 0.30 秒差）が実測された。
- よって初期構成は **スロット数 `N = 1`（Windows ユーザー単位のゲーム実行排他＋直列キュー）** とし、将来 `LocalLow` 隔離（[T153](testharness-multi-instance-isolation.md)）が整えば呼び出し側を変えずに `N >= 2` へ拡張できる構造にする。

## 入出力契約と設計急所

- **Input**：
  - 成果物バンドル：Windows では `scriptsaber.dll` と `ScriptSaber.dll` が大文字小文字非区別で同一フォルダ衝突するため、**`Libs/Native/` と `Plugins/` の相対パス構造を維持**して DLL 3 本（`scriptsaber.dll`・`ScriptSaber.dll`・`ScriptSaber.TestHarness.dll`）と SHA-256 を受け渡す。
  - 対象版と固定資材：ビルド生成の `profile.txt`（対象 Beat Saber 版 `1.40.8` / `1.39.1` / `1.34.2` / `1.29.1`＋`stage` `full` / `smoke`）を DLL ハッシュと紐付け、固定譜面 6 ファイル・専用 DSL も成果物側と対応付ける（`manifest.json` は DLL 埋め込み済みで外付け不要）。
  - テスト内容：ケース種別（`Smoke` / `EventCheck` / `MenuCheck` / `Motion` 等）、`RequirePixels`、環境名、検査フラグ、タイムアウト、必要なら入力 `.scriptsaber`（＋SHA-256）。`smoke` 段階は `Smoke`・`Cuts`・`FullCombo` の単発のみ許可。
- **Output**：`jobId`・`runId`・使用版・ハッシュ・終了コード（`0` 合格 / `2` 不合格 / `1` 実行失敗 / `3` `vr-busy`）・`phase`・PID・成果物一覧（`result.json`・PNG・ログ。`diagnostics.json` は失敗時のみ生成のため任意項目）。
- **スロット管理・安全性**：
  - [Common.ps1](../../tools/TestHarness/Common.ps1) の `Install-Harness` を「ビルド成果物生成」と「スロットへの配置」へ分離し、`Run.ps1` / `Start.ps1` が共通配置処理を使う。
  - **状態依存ジョブ列**：`Save → Restore → Hide → Reset` は同一スロットの不可分な連続ジョブ列として予約し、途中に別ケースを割り込ませない。
  - **配置途中失敗スロットの隔離**：3 本配置の途中で失敗したスロットは使用禁止（quarantine）とし、全ファイル再配置と SHA-256 照合完了後にのみ復帰させる。
  - **常駐再利用**：同版・同 `stage`・同一 DLL ハッシュの `full` Motion 系のみ再利用し、DLL 変更時は停止確認後に再配置する。
  - **排他と VR 保護**：Windows ユーザー単位のゲーム実行排他＋インスタンス単位ロックを持ち、`vrmonitor` / `vrcompositor` 検出時は新規投入停止・所有プロセス終了・終了コード `3`（自動再試行なし）を維持する。

## やること・受け入れ条件

- [ ] [Common.ps1](../../tools/TestHarness/Common.ps1)・[Run.ps1](../../tools/TestHarness/Run.ps1)・[Start.ps1](../../tools/TestHarness/Start.ps1) でビルド成果物生成（バンドル出力）とスロット配置・実行を分離する
- [ ] 上記入出力契約・不可分ジョブ列・失敗スロット隔離・ユーザー単位排他・`vr-busy` 処理を備えた実機テストサービスの入口スクリプトを実装する
- [ ] [TestHarness ガイド](../guides/test-harness.md) と [検証コマンド](../guides/commands.md) に成果物分離・サービス利用手順を同期する
- [ ] 実機（1.40.8 `Smoke`・`Motion`・`Save→Restore→Hide→Reset` および 1.39.1 `Smoke`）でビルド済み成果物バンドルからの実行が通ることを確認し、文書リンク・`Status.ps1 -Check` を通す
