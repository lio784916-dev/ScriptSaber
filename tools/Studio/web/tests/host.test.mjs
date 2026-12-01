import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { VERIFIED_EXAMPLES } from "../src/dsl-reference.ts";
import { createStudioHost, executeJson, executeText, NativeHost, StudioHostError, WasmHost } from "../src/host.ts";

const wasm = await readFile(new URL("../generated/studio_wasm.wasm", import.meta.url));
const source = "\ufeff// 日本語と😀\r\nblade { let core = box(52mm, 32mm, 700mm) }\r\ngrip {}\r\ntrail {}\r\non frame {}\r\n";

function checkError(code) {
  return error => error instanceof StudioHostError && error.code === code;
}

test("loads the released WASM and runs Studio commands", async t => {
  const host = await WasmHost.fromBytes(wasm);
  t.after(() => host.dispose());

  const examples = await executeJson(host, "examples");
  assert.equal(examples.examples.length, 6);
  assert.ok(examples.examples.includes("etched-saber"));
  const { steps } = await executeJson(host, "steps");
  assert.equal(steps.length, 22);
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
  assert.equal(status.revision, 2);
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

test("compiles and renders the exact AI prompt examples", async t => {
  const host = await WasmHost.fromBytes(wasm);
  t.after(() => host.dispose());

  for (const [index, example] of VERIFIED_EXAMPLES.entries()) {
    await t.test(example.title, async () => {
      await host.openFile(new File([example.source], `prompt-example-${index + 1}.scriptsaber`));
      assert.equal(await executeText(host, "show"), example.source);
      const { meshes } = await executeJson(host, "check");
      assert.ok(meshes.some(name => name.startsWith("blade.")));
      assert.deepEqual((await executeJson(host, "diagnostics")).diagnostics, []);

      const { steps } = await executeJson(host, "steps");
      await executeJson(host, `step ${steps.length}`);
      const scene = await executeJson(host, "scene");
      assert.equal(scene.evaluationStopped, null);
      for (const { meshes: rendered } of [scene.hands.left, scene.hands.right]) {
        assert.deepEqual(rendered.map(mesh => mesh.name), meshes);
        for (const mesh of rendered) {
          assert.ok(mesh.positionsM.length > 0);
          assert.ok(mesh.indices.length > 0);
          assert.equal(mesh.indices.length % 3, 0);
          assert.ok(mesh.indices.every(i => Number.isSafeInteger(i) && i >= 0 && i < mesh.positionsM.length));
        }
      }
    });
  }
});

test("keeps simulation across examples and same-name file opens with fresh revisions", async t => {
  const host = await WasmHost.fromBytes(wasm);
  t.after(() => host.dispose());

  await executeJson(host, "camera set -35 10 0 1.4 0 0 0.45");
  await executeJson(host, "pose left set false 0 0.18 -0.03 20 0 0");
  await executeJson(host, "pose right set true -0.02 -0.13 0 0 12 0");
  await executeJson(host, "speed left 0.7");
  await executeJson(host, "speed right 8");
  await executeJson(host, "frame on");
  const readView = async () => {
    const { camera, hands, frameEnabled } = await executeJson(host, "scene");
    return { camera, left: hands.left.pose, right: hands.right.pose, frameEnabled };
  };
  const settings = await readView();

  const example = await executeJson(host, "example compact-prism-core");
  assert.equal(example.revision, 2);
  assert.deepEqual(await readView(), settings);
  const edit = JSON.stringify([{ start: 0, end: 0, text: "// uncommitted example edit\n" }]);
  await executeJson(host, `replace-text 2 ${edit}`);
  const name = "same.scriptsaber";
  for (const [revision, length] of [[4, 700], [5, 400]]) {
    const text = source.replace("700mm", `${length}mm`);
    await host.openFile(new File([text], name));
    const status = await executeJson(host, "status");
    assert.equal(status.name, name);
    assert.equal(status.revision, revision);
    assert.equal(status.dirty, false);
    assert.deepEqual(await readView(), settings);
    assert.equal(await executeText(host, "show"), text);
    const { steps } = await executeJson(host, "steps");
    await executeJson(host, `step ${steps.length}`);
    const { hands, source: sceneSource, frameEnabled, frameProgramAvailable } = await executeJson(host, "scene");
    assert.equal(sceneSource.displayedRevision, revision);
    assert.equal(frameEnabled, true);
    assert.equal(frameProgramAvailable, false);
    assert.equal(hands.left.pose.visible, false);
    assert.equal(hands.right.pose.speedMps, 8);
    assert.equal(hands.left.meshes.length, 1);
    const z = hands.left.meshes[0].positionsM.map(position => position[2]);
    assert.ok(Math.abs(Math.max(...z) - Math.min(...z) - length / 1_000) < 1e-6);
  }
  await assert.rejects(executeJson(host, "undo 5"), checkError("command-error"));
});

test("orders file opens, commands, and disposal by invocation", async () => {
  const host = await WasmHost.fromBytes(wasm, "blade-and-grip");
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

class WebViewChannel extends EventTarget {
  posted = [];

  postMessage(request) {
    this.posted.push({ request });
  }

  postMessageWithAdditionalObjects(request, files) {
    this.posted.push({ request, files });
  }

  reply(data) {
    this.dispatchEvent(new MessageEvent("message", { data }));
  }
}

const waitForRequests = () => new Promise(resolve => setImmediate(resolve));

test("selects the native bridge only at the embedded origin", async t => {
  const bridge = new WebViewChannel();
  const location = { origin: "https://scriptsaber.studio.invalid" };
  Object.defineProperty(globalThis, "window", { configurable: true, value: { chrome: { webview: bridge }, location } });
  t.after(() => { delete globalThis.window; });
  const fetch = t.mock.method(globalThis, "fetch", async () => new Response(wasm));

  const desktop = await createStudioHost("etched-saber");
  assert.ok(desktop instanceof NativeHost);
  assert.equal(fetch.mock.callCount(), 0);
  await desktop.dispose();

  location.origin = "https://example.github.io";
  const web = await createStudioHost("blade-and-grip");
  assert.ok(web instanceof WasmHost);
  assert.equal(fetch.mock.callCount(), 1);
  assert.equal((await executeJson(web, "status")).name, "blade-and-grip.scriptsaber");
  await web.dispose();
});

test("serializes native requests by ID and continues after an error", { timeout: 2000 }, async () => {
  const bridge = new WebViewChannel();
  const host = new NativeHost(bridge);
  const status = executeJson(host, "status");
  const invalid = assert.rejects(host.execute("unknown"), checkError("unknown-command"));
  const show = executeText(host, "show");
  const disposed = host.dispose();

  await waitForRequests();
  assert.deepEqual(bridge.posted, [{ request: { id: 1, method: "execute", params: { command: "status" } } }]);
  bridge.reply({ id: 2, ok: true, result: { kind: "json", value: { dirty: true } } });
  await waitForRequests();
  assert.equal(bridge.posted.length, 1);
  bridge.reply({ id: 1, ok: true, result: { kind: "json", value: { dirty: false } } });
  assert.deepEqual(await status, { dirty: false });
  assert.deepEqual(bridge.posted.at(-1), { request: { id: 2, method: "execute", params: { command: "unknown" } } });
  bridge.reply({ id: 2, ok: false, error: { code: "unknown-command", message: "Unknown command." } });
  await invalid;
  assert.deepEqual(bridge.posted.at(-1), { request: { id: 3, method: "execute", params: { command: "show" } } });
  bridge.reply({ id: 3, ok: true, result: { kind: "text", text: source } });
  assert.equal(await show, source);
  await disposed;
  await host.dispose();
  await assert.rejects(host.execute("status"), checkError("closed"));
});

test("acknowledges live updates independently of native command replies", { timeout: 2000 }, async () => {
  const bridge = new WebViewChannel();
  const host = new NativeHost(bridge);
  bridge.reply({ event: "livePrepare", token: 1 });
  assert.deepEqual(bridge.posted.shift().request, { method: "livePrepared", token: 1, ready: false });

  const released = [];
  host.setLiveUpdates({
    prepare: token => token === 2,
    apply: async (token, change) => {
      assert.equal(token, 2);
      assert.deepEqual(change, { documentChanged: true, cursorChanged: true, cameraMode: "explicit", example: null });
      return await executeText(host, "show") === source;
    },
    release: token => released.push(token),
  });
  assert.deepEqual(bridge.posted.shift().request, { method: "liveReady" });

  const status = executeJson(host, "status");
  await waitForRequests();
  assert.deepEqual(bridge.posted.shift().request, { id: 1, method: "execute", params: { command: "status" } });
  bridge.reply({ event: "livePrepare", token: 2 });
  assert.deepEqual(bridge.posted.shift().request, { method: "livePrepared", token: 2, ready: true });
  bridge.reply({ event: "liveChanged", token: 2, documentChanged: true, cursorChanged: true, cameraMode: "explicit", example: null });
  assert.equal(bridge.posted.length, 0);
  bridge.reply({ id: 1, ok: true, result: { kind: "json", value: { dirty: false } } });
  assert.deepEqual(await status, { dirty: false });
  await waitForRequests();
  assert.deepEqual(bridge.posted.shift().request, { id: 2, method: "execute", params: { command: "show" } });
  bridge.reply({ id: 2, ok: true, result: { kind: "text", text: source } });
  await waitForRequests();
  assert.deepEqual(bridge.posted.shift().request, { method: "liveApplied", token: 2, ok: true });
  bridge.reply({ event: "liveRelease", token: 2 });
  assert.deepEqual(released, [2]);
  await host.dispose();
});

test("routes native file and TOML operations through the bridge", { timeout: 2000 }, async () => {
  const bridge = new WebViewChannel();
  const host = new NativeHost(bridge);
  const file = new File([source], "先端.scriptsaber");
  const opened = host.openFile(file);
  const picker = host.openFile();
  const saved = host.saveFile(file.name);
  const restore = host.restoreSession('format = "1"\n');
  const exported = host.dumpSession("先端.toml");
  const disposed = host.dispose();

  await waitForRequests();
  assert.deepEqual(bridge.posted[0].request, { id: 1, method: "openFile" });
  assert.equal(bridge.posted[0].files[0], file);
  bridge.reply({ id: 1, ok: true, result: { name: file.name, kind: "source" } });
  assert.deepEqual(await opened, { name: file.name, kind: "source" });
  assert.deepEqual(bridge.posted[1], { request: { id: 2, method: "openFile" } });
  bridge.reply({ id: 2, ok: true, result: null });
  assert.equal(await picker, null);
  assert.deepEqual(bridge.posted[2], { request: { id: 3, method: "saveFile", params: { name: file.name } } });
  bridge.reply({ id: 3, ok: true, result: true });
  assert.equal(await saved, "saved");
  assert.deepEqual(bridge.posted[3], { request: { id: 4, method: "restoreSession", params: { toml: 'format = "1"\n' } } });
  bridge.reply({ id: 4, ok: true, result: null });
  await restore;
  assert.deepEqual(bridge.posted[4], { request: { id: 5, method: "dumpSession", params: { name: "先端.toml" } } });
  bridge.reply({ id: 5, ok: true, result: false });
  assert.equal(await exported, false);
  await disposed;
});
