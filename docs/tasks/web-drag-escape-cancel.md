---
phase: now
order: 3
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

- [ ] Web の [input.js](../../hosts/web/src/input.js) と [main.js](../../hosts/web/src/main.js) にまたがる `Esc` の配送判断を一か所に集める。Web 側に編集手段ごとの分岐を設けず、テキストフォーカスがなくても共通ランタイムへ取消を届ける
- [ ] Web 実ブラウザー検証（`node hosts/web/tests/run.mjs`）で、断面制御点を動かしてから `Esc` を一度押すと本文・プレビューが復元され、ポインターを離しても変更が確定せず、Undo・Redo 履歴が保たれることを確認する
- [ ] 入力欄のフォーカス有無、IME 変換中、全画面表示中での優先順を明確にし、一度の `Esc` で共通ランタイムへの二重送信や、編集取消と IME 取消・全画面解除の同時処理が起きないことを確認する
- [ ] Web ビルドおよび実ブラウザー検証・Rust テストを通す
