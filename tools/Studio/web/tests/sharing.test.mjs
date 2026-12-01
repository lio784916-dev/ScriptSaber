import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { DSL_REFERENCE, VERIFIED_EXAMPLES } from "../src/dsl-reference.ts";
import { executeJson, executeText, StudioHostError, WasmHost } from "../src/host.ts";
import {
  formatFrameCommand,
  formatPasteCommandsCommand,
  formatPasteSourceCommand,
  formatSpeedCommand,
  formatStepCommand,
} from "../src/protocol.ts";
import {
  buildAiPrompt,
  defaultExportFilename,
  extractPastedCommands,
  isSessionTomlFile,
} from "../src/sharing-format.ts";

const wasm = await readFile(new URL("../generated/studio_wasm.wasm", import.meta.url));

const pose = { visible: true, speedMps: 0, positionM: [0, 0, 0], rotationDeg: [0, 0, 0] };
const snapshot = {
  documentName: "etched-saber.scriptsaber",
  source: "\uFEFF// 刃 source fixture\r\nblade { let body = box(12mm, 2mm, 4mm) }\r\n",
  currentRevision: 5,
  diagnostics: [],
  commandContext: {
    cursor: { line: 1, column: 3 },
    stop: 4,
    displayedRevision: 5,
    view: { frameEnabled: true, left: pose, right: { ...pose, speedMps: 7.5 } },
  },
};

test("builds an instruction-first source prompt with verified examples and one exact source block", () => {
  const sourcePrompt = buildAiPrompt({
    snapshot,
    request: "Make the tip narrower.",
    replyFormat: "source",
  });
  assert.match(sourcePrompt, /^You are assisting.*`etched-saber\.scriptsaber`/);
  assert.deepEqual(sourcePrompt.match(/^## .+$/gm), [
    "## Request",
    "## Required Reply Format (Updated .scriptsaber)",
    "## ScriptSaber DSL Reference",
    "## Verified Examples",
    "## Current Source",
  ]);
  assert.match(sourcePrompt, /## Request\n\nMake the tip narrower\./);
  assert.match(sourcePrompt, /exactly one.*`scriptsaber`/i);
  assert.match(sourcePrompt, /Return no text outside the code block\./);
  assert.ok(sourcePrompt.includes(`## ScriptSaber DSL Reference\n\n${DSL_REFERENCE}`));
  for (const { title, source } of VERIFIED_EXAMPLES.slice(0, 2)) {
    assert.ok(sourcePrompt.includes(`### ${title}\n\n\`\`\`scriptsaber\n${source}\`\`\``));
  }
  assert.ok(sourcePrompt.endsWith(`## Current Source\n\n\`\`\`scriptsaber\n${snapshot.source}\`\`\`\n`));
  assert.equal(sourcePrompt.split(snapshot.source).length, 2);
  assert.doesNotMatch(sourcePrompt, /Restore session|canUndo|canRedo|yawDeg|currentRevision|sourceByteLength|speedMps|```toml/);
});

test("selects other verified examples when the current source matches one", () => {
  for (const fixture of VERIFIED_EXAMPLES.slice(0, 2)) {
    const source = `\uFEFF${fixture.source.replaceAll("\n", "\r\n")}`;
    const prompt = buildAiPrompt({ snapshot: { ...snapshot, source }, request: "", replyFormat: "source" });
    const exampleBodies = prompt.slice(prompt.indexOf("## Verified Examples"), prompt.indexOf("## Current Source"));
    assert.equal(exampleBodies.match(/^### /gm).length, 2);
    assert.ok(!exampleBodies.includes(fixture.source));
    for (const other of VERIFIED_EXAMPLES.filter(example => example !== fixture)) {
      assert.ok(exampleBodies.includes(other.source));
    }
    assert.ok(prompt.endsWith(`## Current Source\n\n\`\`\`scriptsaber\n${source}\`\`\`\n`));
  }
});

test("keeps only the live command context in the logical-command prompt", () => {
  const commandPrompt = buildAiPrompt({ snapshot, request: "", replyFormat: "commands" });
  assert.match(commandPrompt, /Current base revision is `5`/);
  assert.match(commandPrompt, /replace-text 5/);
  assert.match(commandPrompt, /\[ここにやりたい変更や相談内容を記入してください/);
  const state = commandPrompt.match(/## Studio Command Context\n\n```json\n([\s\S]+?)\n```/);
  assert.deepEqual(JSON.parse(state[1]), {
    currentRevision: 5,
    sourceByteLength: Buffer.byteLength(snapshot.source, "utf8"),
    ...snapshot.commandContext,
  });
  assert.equal(commandPrompt.split(snapshot.source).length, 2);
  assert.doesNotMatch(commandPrompt, /Restore session|canUndo|canRedo|yawDeg|```toml/);
});

test("reports different UTF-8 EOF offsets when fenced sources differ only in the final LF", () => {
  const withoutFinalLf = "\uFEFF// 刃😀\r\nblade { let body = box(12mm, 2mm, 4mm) }";
  const sources = [withoutFinalLf, `${withoutFinalLf}\n`];
  const prompts = sources.map(source =>
    buildAiPrompt({ snapshot: { ...snapshot, source }, request: "Add a comment.", replyFormat: "commands" }));
  for (const [index, prompt] of prompts.entries()) {
    assert.match(prompt, /Exclude that LF from byte offsets\./);
    assert.match(prompt, new RegExp(`"sourceByteLength": ${Buffer.byteLength(sources[index], "utf8")},`));
    assert.ok(prompt.endsWith(`## Current Source\n\n\`\`\`scriptsaber\n${withoutFinalLf}\n\`\`\`\n`));
  }
});

test("formats diagnostic locations and excerpts from the same source with safe Markdown fences", () => {
  const source = "\uFEFFunknown ``````\r\n// 刃😀\r  missing";
  const diagnostics = [
    { line: 1, column: 1, message: "unexpected top-level statement" },
    { line: 3, column: 3, message: "unknown name" },
  ];
  const prompt = buildAiPrompt({
    snapshot: { ...snapshot, documentName: "file `` name.scriptsaber", source, diagnostics },
    request: "Keep the finish.",
    replyFormat: "source",
  });
  assert.match(prompt, /file ``` file `` name\.scriptsaber ``` in ScriptSaber Studio/);
  assert.deepEqual(prompt.match(/^## .+$/gm), [
    "## Request",
    "## Required Reply Format (Updated .scriptsaber)",
    "## Current Diagnostics",
    "## ScriptSaber DSL Reference",
    "## Verified Examples",
    "## Current Source",
  ]);
  assert.match(prompt, /## Request\n\nKeep the finish\./);
  assert.match(prompt, /## Current Diagnostics\n\n```````text\nLine 1, column 1: unexpected top-level statement\n  1 \| unknown ``````\n\nLine 3, column 3: unknown name\n  3 \|   missing\n```````/);
  assert.ok(prompt.endsWith(`## Current Source\n\n\`\`\`\`\`\`\`scriptsaber\n${source}\n\`\`\`\`\`\`\`\n`));
});

test("uses a repair request for blank input only when the current source has diagnostics", () => {
  const invalid = {
    ...snapshot,
    source: "blade {\n    delete missing\n}\n",
    diagnostics: [{ line: 2, column: 12, message: "unknown mesh `missing`" }],
  };
  for (const [replyFormat, expectedReply] of [
    ["source", "Return the complete valid .scriptsaber file."],
    ["commands", "Return only the Studio logical commands that repair the source."],
  ]) {
    const repair = buildAiPrompt({ snapshot: invalid, request: " \n ", replyFormat });
    assert.ok(repair.includes(`## Request\n\nFix all diagnostics below and preserve the intended shape and materials. ${expectedReply}\n\n`));
    assert.ok(repair.includes("Line 2, column 12: unknown mesh `missing`\n  2 |     delete missing"));

    const custom = buildAiPrompt({ snapshot: invalid, request: "Keep the brass finish.", replyFormat });
    assert.ok(custom.includes("## Request\n\nKeep the brass finish.\n\n"));
    assert.match(custom, /## Current Diagnostics/);
    assert.doesNotMatch(custom, /Fix all diagnostics below/);

    const clean = buildAiPrompt({ snapshot, request: "", replyFormat });
    assert.match(clean, /Describe your request here/);
    assert.doesNotMatch(clean, /Fix all diagnostics below|## Current Diagnostics/);
  }
});

test("reads a coherent prompt snapshot through WASM when the visible mesh is from an older revision", async t => {
  const host = await WasmHost.fromBytes(wasm, "etched-saber");
  t.after(() => host.dispose());
  await executeJson(host, "step 4");
  const { editId } = await executeJson(host, "begin-drag 1 1 4 4 control1");
  await assert.rejects(executeJson(host, "ai-prompt-snapshot"), /commit or cancel the active edit/);
  await executeJson(host, `cancel-edit ${editId}`);

  const source = "\uFEFF// 刃😀\r\nblade {\r\n    delete missing\r\n}\r\n";
  await executeJson(host, formatPasteSourceCommand(1, source));
  assert.equal((await host.execute("cursor 1 4")).kind, "empty");
  await executeJson(host, "frame on");
  await executeJson(host, "speed right 7.5");
  const current = await executeJson(host, "ai-prompt-snapshot");
  const diagnostics = await executeJson(host, "diagnostics");
  assert.equal(current.documentName, "etched-saber.scriptsaber");
  assert.equal(current.source, source);
  assert.equal(current.currentRevision, 2);
  assert.equal(current.currentRevision, diagnostics.revision);
  assert.deepEqual(current.diagnostics, diagnostics.diagnostics);
  assert.match(current.diagnostics[0].message, /unknown mesh `missing`/);
  assert.equal(current.commandContext.displayedRevision, 1);
  assert.equal(current.commandContext.stop, 4);
  assert.deepEqual(current.commandContext.cursor, { line: 1, column: 4 });
  assert.equal(current.commandContext.view.frameEnabled, true);
  assert.equal(current.commandContext.view.right.speedMps, 7.5);

  const repairedSource = source.replace("delete missing", "let body = box(52mm, 32mm, 700mm)")
    + "grip {}\r\ntrail {}\r\non frame {}\r\n";
  await executeJson(host, formatPasteSourceCommand(current.currentRevision, repairedSource));
  const refreshed = await executeJson(host, "ai-prompt-snapshot");
  assert.equal(refreshed.currentRevision, current.currentRevision + 1);
  assert.equal(refreshed.source, repairedSource);
  assert.deepEqual(refreshed.diagnostics, []);
  const refreshedPrompt = buildAiPrompt({ snapshot: refreshed, request: "", replyFormat: "source" });
  assert.ok(refreshedPrompt.includes(repairedSource));
  assert.doesNotMatch(refreshedPrompt, /Fix all diagnostics below|## Current Diagnostics|delete missing/);
});

test("extracts logical commands from plain text or a single fenced block", () => {
  assert.equal(extractPastedCommands("frame on\nspeed right 6\n"), "frame on\nspeed right 6");
  assert.equal(
    extractPastedCommands("Here are the commands:\n```text\r\nframe on\r\nstep 13\r\n```\r\n"),
    "frame on\nstep 13",
  );
  assert.equal(extractPastedCommands("\nframe on\n"), "\nframe on");
  assert.throws(() => extractPastedCommands("frame on\n```text\nstep 13"), /missing a closing fence/);
  assert.throws(() => extractPastedCommands("```text\nstep 13\n```\n```text\nstep 14\n```"), /multiple command blocks/);
  assert.equal(isSessionTomlFile("session.TOML"), true);
  assert.equal(isSessionTomlFile("saber.scriptsaber"), false);
  assert.equal(defaultExportFilename("etched-saber.scriptsaber", ".md"), "etched-saber-ai-prompt.md");
  assert.equal(defaultExportFilename("etched-saber.scriptsaber", ".toml"), "etched-saber-session.toml");
  assert.equal(defaultExportFilename("刀身.SCRIPTSABER", ".png"), "刀身-preview.png");
});

test("runs ai-context, paste-source, paste-commands, and session TOML restore via WASM", async t => {
  const host = await WasmHost.fromBytes(wasm, "etched-saber");
  t.after(() => host.dispose());

  const original = await executeText(host, "show");
  const initialStatus = await executeJson(host, "status");
  assert.equal(initialStatus.canUndo, false);
  assert.equal(initialStatus.canRedo, false);

  const aiContext = await executeText(host, "ai-context");
  assert.match(aiContext, /## Current source/);
  assert.match(aiContext, /## Restore session/);

  // Paste Markdown-fenced source -> single undo restores exact original bytes.
  const updated = `// AI edit\n${original}`;
  const reply = `Updated blade:\n\n\`\`\`scriptsaber\n${updated}\`\`\`\n`;
  await executeJson(host, formatPasteSourceCommand(initialStatus.revision, reply));
  assert.equal(await executeText(host, "show"), updated);

  const afterPaste = await executeJson(host, "status");
  assert.equal(afterPaste.canUndo, true);
  assert.equal(afterPaste.canRedo, false);

  await executeJson(host, `undo ${afterPaste.revision}`);
  assert.equal(await executeText(host, "show"), original);
  const afterUndo = await executeJson(host, "status");
  assert.equal(afterUndo.canUndo, false);
  assert.equal(afterUndo.canRedo, true);

  // Paste logical commands -> applies step + view changes and preserves history.
  const commands = [
    formatStepCommand(13),
    formatFrameCommand(true),
    formatSpeedCommand("right", 7.5),
  ].join("\n");
  await executeJson(host, formatPasteCommandsCommand(commands));
  const beforeDumpScene = await executeJson(host, "scene");
  assert.equal(beforeDumpScene.source.stop, 13);
  assert.equal(beforeDumpScene.frameEnabled, true);
  assert.equal(beforeDumpScene.hands.right.pose.speedMps, 7.5);

  const dumped = await executeText(host, "dump");

  // Switch to another example, then restore the dumped TOML session.
  await executeJson(host, "example blade-and-grip");
  assert.notEqual(await executeText(host, "show"), original);

  await host.restoreSession(dumped);
  assert.equal(await executeText(host, "show"), original);
  const restoredScene = await executeJson(host, "scene");
  assert.equal(restoredScene.source.stop, 13);
  assert.equal(restoredScene.frameEnabled, true);
  assert.equal(restoredScene.hands.right.pose.speedMps, 7.5);

  // Invalid TOML must fail cleanly without disturbing the active restored session.
  await assert.rejects(
    host.restoreSession("format = \"broken\"\nversion = 99\n"),
    error => error instanceof StudioHostError && error.code === "command-error",
  );
  assert.equal(await executeText(host, "show"), original);
});
