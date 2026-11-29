import assert from "node:assert/strict";
import { test } from "node:test";

import { ChangeSet, Text } from "@codemirror/state";
import { EditorText, normalizeEditorText, scalarEditorChanges } from "../src/editor-text.ts";

function applyUtf8(source, replacements) {
  const bytes = Buffer.from(source);
  const pieces = [];
  let offset = 0;
  for (const { start, end, text } of replacements) {
    pieces.push(bytes.subarray(offset, start), Buffer.from(text));
    offset = end;
  }
  pieces.push(bytes.subarray(offset));
  return Buffer.concat(pieces).toString("utf8");
}

function applyEditorChanges(source, changes) {
  const doc = changes.apply(Text.of(source.editor.split("\n"))).toString();
  const ranges = [];
  changes.iterChanges((fromA, toA, fromB, toB) => ranges.push({ fromA, toA, fromB, toB }));
  return source.apply(scalarEditorChanges(source.editor, doc, ranges));
}

test("maps BOM, Unicode scalars, and normalized CRLF/LF/CR positions", () => {
  const source = new EditorText("\ufeffA😀\r\n猫\rB\n");
  assert.equal(source.editor, "\ufeffA😀\n猫\nB\n");
  for (const [editor, byte] of [[0, 0], [1, 3], [2, 4], [4, 8], [5, 10], [6, 13], [7, 14], [8, 15], [9, 16]]) {
    assert.equal(source.byteAt(editor), byte);
    assert.equal(source.editorAt(byte), editor);
  }
  assert.equal(source.byteAt(3), undefined);
  assert.equal(source.editorAt(6), undefined);
  assert.equal(source.editorAt(9), undefined);
  assert.equal(source.editorAt(9, -1), 4);
  assert.equal(source.editorAt(9, 1), 5);
  assert.equal(source.editorAt(17, -1), undefined);
});

test("normalizes mixed line endings for CodeMirror and retains byte-exact no-op source", () => {
  const raw = "\ufeff// 日本語と😀\r\nfirst\r\n\rsecond\n";
  const source = new EditorText(raw);
  const normalized = normalizeEditorText(raw);
  assert.equal(normalized, "\ufeff// 日本語と😀\nfirst\n\nsecond\n");
  const unchanged = source.apply([{ from: 0, to: normalized.length, insert: normalized }]);
  assert.deepEqual(unchanged.replacements, []);
  assert.equal(unchanged.source.source, raw);
});

test("produces UTF-8 range edits and keeps the line endings outside edited ranges", () => {
  const raw = "\ufeff//😀\r\n猫\r別\nend";
  const source = new EditorText(raw);
  const cat = source.editor.indexOf("猫");
  const end = source.editor.indexOf("end");
  const next = source.apply([
    { from: cat, to: cat + 1, insert: "犬\n新規" },
    { from: end, to: end + 3, insert: "終\n了" },
  ]);
  assert.deepEqual(next.replacements, [
    { start: 11, end: 14, text: "犬\r新規" },
    { start: 19, end: 22, text: "終\n了" },
  ]);
  assert.equal(next.source.source, "\ufeff//😀\r\n犬\r新規\r別\n終\n了");
  assert.equal(applyUtf8(raw, next.replacements), next.source.source);
});

test("keeps neighboring bare CR and LF as separate logical breaks when joined by editing", () => {
  const raw = "A\rX\nB";
  const source = new EditorText(raw);
  const deletion = source.apply([{ from: 2, to: 3, insert: "" }]);
  assert.equal(deletion.source.editor, "A\n\nB");
  assert.equal(applyUtf8(raw, deletion.replacements), "A\r\r\nB");

  const replacement = source.apply([{ from: 1, to: 4, insert: "\n\n" }]);
  assert.equal(replacement.source.editor, "A\n\nB");
  assert.equal(applyUtf8(raw, replacement.replacements), "A\r\r\nB");
});

test("preserves normalized edit semantics across every scalar boundary of mixed sources", () => {
  for (const raw of ["\r\n\r猫\n\r\n", "\ufeff😀\r\nX\rY\n", "\rA\nB\r\n😀", "\n\r", ""]) {
    const source = new EditorText(raw);
    for (let from = 0; from <= source.editor.length; from++) {
      if (source.byteAt(from) === undefined) continue;
      for (let to = from; to <= source.editor.length; to++) {
        if (source.byteAt(to) === undefined) continue;
        for (const insert of ["", "\n", "\n\n猫", "\r\nX\r", "😀X\n"]) {
          const edit = source.apply([{ from, to, insert }]);
          const expected = source.editor.slice(0, from) + normalizeEditorText(insert) + source.editor.slice(to);
          assert.equal(edit.source.editor, expected);
          assert.equal(applyUtf8(raw, edit.replacements), edit.source.source);
        }
      }
    }
  }
});

test("expands single-unit EditContext changes to whole emoji and retains independent edits", () => {
  const raw = "\ufeff// 😀\r\nA\rB\n";
  const source = new EditorText(raw);
  const emoji = source.editor.indexOf("😀");
  const letter = source.editor.indexOf("B");
  for (const [from, nextEmoji] of [[emoji + 1, "😁"], [emoji, String.fromCodePoint(0x1fa00)]]) {
    const actual = applyEditorChanges(source, ChangeSet.of([
      { from, to: from + 1, insert: nextEmoji[from - emoji] },
      { from: letter, to: letter + 1, insert: "C" },
    ], source.editor.length));
    assert.deepEqual(actual.replacements, [
      { start: 6, end: 10, text: nextEmoji },
      { start: 14, end: 15, text: "C" },
    ]);
    assert.equal(actual.source.source, `\ufeff// ${nextEmoji}\r\nA\rC\n`);
    assert.equal(applyUtf8(raw, actual.replacements), actual.source.source);
  }
});

test("joins expanded changes that overlap at surrogate boundaries on either side", () => {
  const splitNew = [
    { fromA: 0, toA: 0, fromB: 0, toB: 1 },
    { fromA: 0, toA: 1, fromB: 1, toB: 2 },
  ];
  const splitOld = splitNew.map(({ fromA, toA, fromB, toB }) => ({ fromA: fromB, toA: toB, fromB: fromA, toB: toA }));
  assert.deepEqual(scalarEditorChanges("a", "😁", splitNew), [{ from: 0, to: 1, insert: "😁" }]);
  assert.deepEqual(scalarEditorChanges("😁", "a", splitOld), [{ from: 0, to: 2, insert: "a" }]);
});

test("rejects incomplete Unicode and accepts a later change that repairs the retained draft", () => {
  const source = new EditorText("\ufeff// 😀\r\n");
  const lowSurrogate = source.editor.indexOf("😀") + 1;
  const incomplete = ChangeSet.of({ from: lowSurrogate, to: lowSurrogate + 1, insert: "x" }, source.editor.length);
  assert.throws(() => applyEditorChanges(source, incomplete), /complete or remove the incomplete Unicode character/i);

  const repair = ChangeSet.of({ from: lowSurrogate, to: lowSurrogate + 1, insert: "😁"[1] }, incomplete.newLength);
  const actual = applyEditorChanges(source, incomplete.compose(repair));
  assert.equal(actual.source.source, "\ufeff// 😁\r\n");
  assert.equal(applyUtf8(source.source, actual.replacements), actual.source.source);
});
