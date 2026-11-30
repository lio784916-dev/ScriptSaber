import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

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

test("builds instruction-first AI prompts for source and command replies", () => {
  const aiContext = "# ScriptSaber Studio session\n\n## Current source\n```scriptsaber\nblade {}\n```\n";

  const sourcePrompt = buildAiPrompt({
    aiContext,
    request: "Make the tip narrower.",
    replyFormat: "source",
    currentRevision: 3,
    documentName: "etched-saber.scriptsaber",
  });
  assert.match(sourcePrompt, /Make the tip narrower\./);
  assert.match(sourcePrompt, /exactly one.*`scriptsaber`/i);
  assert.match(sourcePrompt, /Do NOT invent unsupported syntax/);
  assert.match(sourcePrompt, /# ScriptSaber Studio session/);

  const commandPrompt = buildAiPrompt({
    aiContext,
    request: "",
    replyFormat: "commands",
    currentRevision: 5,
    documentName: "etched-saber.scriptsaber",
  });
  assert.match(commandPrompt, /Current base revision is `5`/);
  assert.match(commandPrompt, /replace-text 5/);
  assert.match(commandPrompt, /\[ここにやりたい変更や相談内容を記入してください/);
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
  await executeJson(host, "example green-prism");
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
