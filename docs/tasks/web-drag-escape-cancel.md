---
phase: now
owner: pr
---

# T148: Web でテキスト非フォーカス時の `Esc` 取消が届かない不具合の修正

## 目的

Web Studio で断面の制御点ドラッグ中などテキストエディタにフォーカスがない状態でも `Esc` キーが共通ランタイムへ届き、Desktop と同じくドラッグ取消（本文・プレビュー・Undo 履歴を元に戻す）が機能するようにする。

## 背景と現状の事実

- 共通 Studio の [lib.rs](../../crates/studio/src/lib.rs) は、断面制御点のドラッグ開始時に `self.change_focus(None)` でテキストフォーカスを外し、ドラッグ中の `Key::Escape` で `self.cancel_pointer()` を呼ぶ。
- Desktop の [main.cpp](../../hosts/desktop/main.cpp) はウィンドウ全体の `Esc` を共通ランタイムへ送るため取消が動作する。
- 一方、Web の [input.js](../../hosts/web/src/input.js) は `keydown` リスナーを `textarea` にのみ付けており、`focus(false)` で `textarea.blur()` されたドラッグ中は `Esc` がランタイムへ届かない。[main.js](../../hosts/web/src/main.js) の `window` 側 `keydown` リスナーは全画面解除専用になっている。
- [T01: ソースエディタのインライン・リテラル編集小窓](inline-literal-popover.md) でも `Esc` 取消と Desktop / Web 同一挙動を前提とするため、先に経路を揃えておく必要がある。

## やること・受け入れ条件

- [ ] Web の [input.js](../../hosts/web/src/input.js) と [main.js](../../hosts/web/src/main.js) の `Esc` 経路を整理し、テキスト非フォーカス時（制御点ドラッグ中・ポップオーバー操作中など）でも共通ランタイムへ `Esc` が届くようにする（IME 変換中や全画面解除との優先順・競合も整理する）
- [ ] Web 実ブラウザー検証（`node hosts/web/tests/run.mjs`）に、断面制御点ドラッグ中の `Esc` 取消で本文・プレビュー・Undo 履歴が変わらないことを確認するテストを追加する
- [ ] Web ビルドおよび実ブラウザー検証・Rust テストを通す
