---
phase: now
---

# T152: 実機テストサービスの分離実装（`N = 2` 並列スロット・DLL 3 本受け渡し）

## 目的

開発ワーカー（ローカル `git worktree` 等）や PR 受け入れから、ソース切替やゲームフォルダ管理を意識せずに PC Mod の実機テストを依頼できるよう、[TestHarness CLI](../../tools/TestHarness/Run.ps1) の「ビルド」と「配置・起動・計測」を切り離し、固定スロット（初期 `N = 2`、同版・別版とも並列実行可）で受け付ける **実機テストサービス** を実装する。

## 背景と確定方針（実機検証結果）

- 完了した `T153` の実機検証により、[PersistentDataIsolation.cs](../../mod/ScriptSaber.TestHarness/Execution/PersistentDataIsolation.cs) と [Common.ps1](../../tools/TestHarness/Common.ps1) で `Application.persistentDataPath` をスロット専用の `UserData\ScriptSaber.TestHarness\PersistentData` へ隔離し（必須パッチ検証に失敗した場合は fail-closed で起動中断）、新品スロットへ最小シード（[player-data-seed.json](../../tools/TestHarness/fixtures/player-data-seed.json)）を配置する方式を確立した。
- 通常権限での 2 並列実験（同版 `1.40.8×2` の `MenuCheck Handheld`・`Save`・`Restore`・`Hide`・`Reset`・`Smoke`・`Motion (-RequirePixels blade.body)`、別版 `1.40.8+1.39.1`、`1.34.2+1.29.1` の計 9 ペア 18 起動）で全アサーション合格・フレーク 0・利用者 `AppData\LocalLow`（全 21 ファイル）無変更を確認済み。
- `HKCU\Software\Hyperbolic Magnetism\Beat Saber` も通常権限で前後照合し、Screenmanager やゲーム設定キーは無変更（Unity の起動カウンタ `unity.player_session_count_*` と `unity.player_sessionid_*` のみ更新され動作・判定へ無影響）と確認できたため、レジストリ隔離は不要と判断した。
- よって初期構成から **スロット数 `N = 2`（同版・別版とも並列可、スロット単位ロック＋VR 共通監視）** を採用し、呼び出し側の I/O 契約を変えずにスロット数を増減できる構造にする。

## 入出力契約と設計急所

- **Input**：
  - 成果物バンドル：Windows では `scriptsaber.dll` と `ScriptSaber.dll` が大文字小文字非区別で同一フォルダ衝突するため、**`Libs/Native/` と `Plugins/` の相対パス構造を維持**して DLL 3 本（`scriptsaber.dll`・`ScriptSaber.dll`・`ScriptSaber.TestHarness.dll`）と SHA-256 を受け渡す。
  - 対象版と固定資材：ビルド生成の `profile.txt`（対象 Beat Saber 版 `1.40.8` / `1.39.1` / `1.34.2` / `1.29.1`＋`stage` `full` / `smoke`）を DLL ハッシュと紐付け、固定譜面 6 ファイル・専用 DSL・`player-data-seed.json` も成果物側と対応付ける（`manifest.json` は DLL 埋め込み済みで外付け不要）。
  - テスト内容：ケース種別（`Smoke` / `EventCheck` / `MenuCheck` / `Motion` 等）、`RequirePixels`、環境名、検査フラグ、タイムアウト、必要なら入力 `.scriptsaber`（＋SHA-256）。`smoke` 段階は `Smoke`・`Cuts`・`FullCombo` の単発のみ許可。
- **Output**：`jobId`・`runId`・使用版・ハッシュ・終了コード（`0` 合格 / `2` 不合格 / `1` 実行失敗 / `3` `vr-busy`）・`phase`・PID・失敗時 `message`・成果物一覧（`result.json`・PNG・`bsipa.log` を含むログ。`diagnostics.json` は失敗時のみ生成のため任意項目）。
  - **起動前ガード失敗の原因可視化**：[PersistentDataIsolation.cs](../../mod/ScriptSaber.TestHarness/Execution/PersistentDataIsolation.cs) や [HarnessPlugin.cs](../../mod/ScriptSaber.TestHarness/HarnessPlugin.cs) の隔離拒否等で早期終了する場合も、有効な起動ディレクトリがあれば `error.json` を書き出してから終了し、[Resident.ps1](../../tools/TestHarness/Resident.ps1) もプロセス終了時に `error.json` を優先参照して依頼側へ原因を返す。
- **スロット管理・安全性**：
  - [Common.ps1](../../tools/TestHarness/Common.ps1) の `Install-Harness` を「ビルド成果物生成」と「スロットへの配置」へ分離し、`Run.ps1` / `Start.ps1` が共通配置処理を使う。
  - **状態依存ジョブ列**：`Save → Restore → Hide → Reset` は同一スロットの不可分な連続ジョブ列として予約し、途中に別ケースを割り込ませない。
  - **配置途中失敗スロットの隔離**：3 本配置の途中で失敗したスロットは使用禁止（quarantine）とし、全ファイル再配置と SHA-256 照合完了後にのみ復帰させる。
  - **常駐再利用とスロット占有**：同版・同 `stage`・同一 DLL ハッシュの `full` Motion 系のみ再利用し、DLL 変更時は停止確認後に再配置する。サービス管理下のスロットはサービス専用とし、常駐稼働中もスロット占有を維持して同一スロットへの従来 CLI からの直接介入を防ぐ。
  - **並列スロットと VR 保護**：スロット単位の `PersistentData` 隔離＋インスタンスロックで最大 `N = 2` 並列を許可し、`vrmonitor` / `vrcompositor` 検出時は全スロットで新規投入停止・所有プロセス終了・終了コード `3`（自動再試行なし）を維持する。

## やること・受け入れ条件

- [ ] [Common.ps1](../../tools/TestHarness/Common.ps1)・[Run.ps1](../../tools/TestHarness/Run.ps1)・[Start.ps1](../../tools/TestHarness/Start.ps1) でビルド成果物生成（バンドル出力）とスロット配置・実行を分離する
- [ ] 上記入出力契約・`N = 2` スロットキュー・常駐中を含むスロット占有・不可分ジョブ列・失敗スロット隔離・`vr-busy` 全スロット停止を備えた実機テストサービスの入口スクリプトを実装する
- [ ] [PersistentDataIsolation.cs](../../mod/ScriptSaber.TestHarness/Execution/PersistentDataIsolation.cs) / [HarnessPlugin.cs](../../mod/ScriptSaber.TestHarness/HarnessPlugin.cs) の起動前ガード失敗時に `error.json` を書き出し、[Resident.ps1](../../tools/TestHarness/Resident.ps1) のプロセス終了時も `error.json` を優先参照して依頼側結果に原因が出るようにする
- [ ] [TestHarness ガイド](../guides/test-harness.md) と [検証コマンド](../guides/commands.md) に成果物分離・サービス利用手順を同期する
- [ ] 実機（1.40.8 × 2 並列での `Smoke`・`Motion`・`Save→Restore→Hide→Reset`、および 1.40.8 `Motion` ＋ 1.39.1 `Smoke` の別版並列）でビルド済み成果物バンドルからの並列実行が通ることを確認し、文書リンク・`Status.ps1 -Check` を通す
