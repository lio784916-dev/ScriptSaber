import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { executeJson, executeText, StudioHostError, WasmHost } from "../src/host.ts";

const wasm = await readFile(new URL("../generated/studio_wasm.wasm", import.meta.url));
const source = "\ufeff// 日本語と😀\r\nblade { let core = box(52mm, 32mm, 700mm) }\r\n";

function checkError(code) {
  return error => error instanceof StudioHostError && error.code === code;
}

test("loads the released WASM and runs Studio commands", async t => {
  const host = await WasmHost.fromBytes(wasm);
  t.after(() => host.dispose());

  const examples = await executeJson(host, "examples");
  assert.equal(examples.examples.length, 8);
  assert.ok(examples.examples.includes("etched-saber"));
  const { steps } = await executeJson(host, "steps");
  assert.equal(steps.length, 21);
  await executeJson(host, `step ${steps.length}`);
  const { hands } = await executeJson(host, "scene");
  assert.equal(hands.left.meshes.length, 4);
  assert.equal(hands.right.meshes.length, 4);
  assert.deepEqual(await host.execute("cursor 1 1"), { kind: "empty" });

  const original = await executeText(host, "show");
  const comment = "// 確認 😀\n";
  const replacements = JSON.stringify([{ start: 0, end: 0, text: comment }]);
  await executeJson(host, `replace-text 1 ${replacements}`);
  assert.equal(await executeText(host, "show"), comment + original);
  await assert.rejects(executeJson(host, "replace-text 1 []"), checkError("command-error"));
  await assert.rejects(host.execute("unknown"), checkError("unknown-command"));
  await assert.rejects(executeText(host, "diagnostics"), checkError("invalid-response"));
  await executeJson(host, "undo 2");
  assert.equal(await executeText(host, "show"), original);
  await executeJson(host, "redo 3");
  assert.equal(await executeText(host, "show"), comment + original);
});

test("opens exact file bytes and preserves the active file after an invalid drop", async t => {
  const host = await WasmHost.fromBytes(wasm);
  t.after(() => host.dispose());

  const file = new File([source], "先端.SCRIPTSABER");
  await host.openFile(file);
  const status = await executeJson(host, "status");
  assert.equal(status.name, file.name);
  assert.equal(status.revision, 1);
  assert.equal(await executeText(host, "show"), source);

  await assert.rejects(
    host.openFile(new File([source], "先端.txt")),
    checkError("unsupported-file"),
  );
  await assert.rejects(
    host.openFile(new File([Uint8Array.of(0x80)], "破損.scriptsaber")),
    checkError("invalid-utf8"),
  );
  assert.equal((await executeJson(host, "status")).name, file.name);
  assert.equal(await executeText(host, "show"), source);
});

test("orders file opens, commands, and disposal by invocation", async () => {
  const host = await WasmHost.fromBytes(wasm, "green-prism");
  const pending = Promise.withResolvers();
  const opened = host.openFile({ name: "later.scriptsaber", arrayBuffer: () => pending.promise });
  const show = executeText(host, "show");
  const closed = host.dispose();
  pending.resolve(new TextEncoder().encode(source).buffer);

  await opened;
  assert.equal(await show, source);
  await closed;
  await host.dispose();
  await assert.rejects(host.execute("show"), checkError("closed"));
});
