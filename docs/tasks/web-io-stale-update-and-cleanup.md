---
phase: now
owner: local
---

# T154: Web 保存の多タブ stale 更新保護と `io.js` の上限検査・キー整理

## 目的

Web Studio の IndexedDB 保存経路 [io.js](../../hosts/web/src/io.js) で、複数タブが同じ作品を開いた際の stale 更新による無警告上書きを防ぎ、あわせて `write()` の上限検査の暗黙契約とキー名前空間の可読性を改善する。

## 背景と現状の事実

- [io.js](../../hosts/web/src/io.js) の `saveSource`（`intent === "update"`）はトランザクション内でキーの存在確認のみを行い、格納済みバイト列を照合せずに `store.put` で上書きする。読み取り側も `this.files` のキャッシュを返すため、別タブで先に更新された作品を古いタブが保存すると更新内容が無警告で失われる（`create` 競合と元ファイル消失のみ保護済み）。
- `write(operation)` は呼び出し側が手動で `existing.add(...)` した集合に対して `catalogEntries(existing)` を検証しており、追加漏れがあると上限検査を素通りする構造になっている。なお、`ACTION_SAVE_STATE` と `ACTION_SAVE_ADJUSTED` でも上限検査を通しているのは、DB が外部変更等で既に上限超過している場合に古いタブからの書き込みも拒否してロールバックする既存契約（[save.mjs](../../hosts/web/tests/save.mjs) の `staleWrite`）のためであり、この不変条件は維持する必要がある。
- 同一 IndexedDB ストア `"files"` に 3 種類のキー（空文字列の設定キー `""`、`adjusted/<親 Content ID 64桁hex>.scriptsaber`、作品ファイル名 `<name>.scriptsaber`）が同居しており、ローカル変数名 `id` がファイル名とハッシュの両方を指して初読コストが高い。

## やること・受け入れ条件

- [ ] [io.js](../../hosts/web/src/io.js) の `saveSource`（`intent === "update"`）で、同一 `readwrite` トランザクション内に格納済みバイト列と `this.files.get(name)` を照合し、別タブで更新されていた場合はエラーで中止して編集中の本文を保持する（別名保存を促す）
- [ ] `write(operation)` のカタログ上限検査を、呼び出し側の手動 `existing.add(...)` に依存しない形（書き込み後の実キー再検証または専用追加ヘルパー経由）へ改め、既存の上限超過 DB に対する設定・調整保存の拒否契約を維持する
- [ ] [io.js](../../hosts/web/src/io.js) 冒頭にストア `"files"` の 3 種キー名前空間を簡潔に記載し、外部 JSON 契約（`saveSource` 引数の `id` 等）を保ったまま内部のファイル名変数を `name` へ整理する
- [ ] [hosts/web/README.md](../../hosts/web/README.md) の保存説明に別タブ更新競合時の保護を反映し、[save.mjs](../../hosts/web/tests/save.mjs) に多タブ stale `update` 競合の回帰テストを追加する
- [ ] Web ビルドおよび実ブラウザー検証（`node hosts/web/tests/run.mjs`）・文書リンク検査・`./tools/Status.ps1 -Check` を通す
