---
phase: now
---

# T160: Desktop CLI の `--json` 保存失敗時に実行済み結果を保持する

## 目的

Desktop CLI（`live` / `batch`）でコマンド実行が完了した後に `--json FILE` への書き出しだけが失敗した場合、実行済みの `results` が失われると利用側が完了済みの保存などを誤って再実行するおそれがある。コマンド実行の結果と JSON ファイル保存の失敗を区別して返す契約を定め、実装・文書・テストを揃える（GitHub Issue #1）。

## 確定契約

- `--json FILE` への書き出しはコマンド実行とは分離して扱い、書き出しに失敗してもコマンド実行で得た応答（`ok`・`results`・コマンド側の `error`）を上書きしない。
- 書き出しに失敗した場合は元の応答に `jsonError` フィールドを追加して標準出力へ出力し、CLI の終了コードは `1` を返す（`ok` はコマンド列の成否、終了コードは要求全体の成否を表す）。
- コマンド実行前の初期化やコマンド実行自体が例外で失敗した場合は従来どおり `error_response` を作り、`--json FILE` への保存に失敗したときは `jsonError` を添えて標準出力へ返す。

## やること・受け入れ条件

- [ ] `hosts/desktop/main.cpp` でコマンド実行後の `--json` 書き出し失敗時に元の応答（`ok`・`results`・`error`）を保持し、`jsonError` を付けて標準出力へ出しつつ終了コード `1` を返す
- [ ] `hosts/desktop/Test.ps1` に、コマンド成功（保存など副作用あり）かつ `--json` 保存失敗のケースと、コマンド途中失敗かつ `--json` 保存失敗のケースの自動テストを追加する
- [ ] [hosts/desktop/README.md](../../hosts/desktop/README.md) に `--json` 保存失敗時の契約（`ok`・`results`・`jsonError`・終了コード）を明記する
- [ ] Desktop ビルド・バッチ検証・`Status.ps1 -Check`・`CheckDocLinks.ps1`・`ReadBudget.ps1 -Strict` を通す
