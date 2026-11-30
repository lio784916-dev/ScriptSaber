import { readFile } from "node:fs/promises";
import { DSL_REFERENCE, VERIFIED_EXAMPLES } from "../src/dsl-reference.ts";
import { readStepState, selectStop } from "./stepping-scenarios.mjs";
import { downloadBytes, downloadSource, dragFile, openExample, replaceInLine, selectionState, sourceEditor, waitForEdit } from "./editor-actions.mjs";
import { previewFrame, settlePreview } from "./preview-actions.mjs";

export const sharingScreenshots = {
  "sharing-ai-prompt.png": "share-dialog",
  "sharing-pasted-source.png": "preview-canvas",
  "sharing-partial-commands.png": "share-dialog",
  "sharing-toml-restored.png": "preview-canvas",
  "sharing-mobile.png": "share-dialog",
};

export const sharingGates = {
  "sharing-ai-prompt": "Both reply formats share verified examples and one current source, with editing context only for logical commands",
  "sharing-ai-repair": "Opening and refreshing AI Prompt pairs the current source and diagnostics with a repair request when the request field is blank",
  "sharing-paste-source": "A fenced source changes the exact document and 3D pixels, with one Undo and Redo. An ambiguous reply preserves source, preview and input",
  "sharing-paste-commands": "Fenced and plain commands group edits into one Undo. A line error leaves the successful prefix in the editor and 3D preview",
  "sharing-session-roundtrip": "A downloaded session restores source, stop 13, stale display, controls and pixels by paste and file drop",
  "sharing-session-invalid": "Malformed TOML and invalid UTF-8 report errors and retain document, controls and preview",
  "sharing-mobile": "The toolbar and each sharing tab fit horizontally at 390 × 844",
};

const sourceFile = new URL("../../../../examples/design/etched-saber.scriptsaber", import.meta.url);
const sourceName = "etched-saber.scriptsaber";
const request = "Shorten the blade and retain the etched material.";
const sourceReplyHeading = "Required Reply Format (Updated .scriptsaber)";
const commandReplyHeading = "Required Reply Format (Studio Logical Commands)";
const equal = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const samePixels = frame => frame.comparison?.sameSize && frame.comparison.changedPixels === 0;
const changedPixels = frame => frame.comparison?.sameSize && frame.comparison.changedPixels >= 250;
const fence = (label, body) => "```" + label + "\n" + body + (body.endsWith("\n") ? "" : "\n") + "```";

async function openShare(page, tab) {
  await page.getByTestId("open-share").click();
  if (tab !== "ai") await page.getByTestId("share-tab-" + tab).click();
}

export async function waitForShareNotice(page, state, pattern) {
  const notice = page.getByTestId("share-notice").and(page.locator(`[data-state="${state}"]`))
    .filter({ hasText: pattern });
  await notice.waitFor({ state: "visible" });
  return notice.textContent();
}

const normalizeLineEndings = text => text.replace(/\r\n?/g, "\n");
const sourceBlocks = text => Array.from(text.matchAll(/^(`{3,})scriptsaber\n([\s\S]*?)^\1$/gm), match => match[2]);

function readPrompt(prompt, source, replyFormat, withDiagnostics = false) {
  const text = normalizeLineEndings(prompt);
  const normalizedSource = normalizeLineEndings(source);
  const fencedSource = normalizedSource.endsWith("\n") ? normalizedSource : normalizedSource + "\n";
  const headings = Array.from(text.matchAll(/^## (.+)$/gm));
  const sections = new Map(headings.map((heading, index) => [
    heading[1], text.slice(heading.index + heading[0].length + 1, headings[index + 1]?.index).trim(),
  ]));
  const requiredReply = replyFormat === "source" ? sourceReplyHeading : commandReplyHeading;
  const expectedHeadings = [
    "Request", requiredReply,
    ...(withDiagnostics ? ["Current Diagnostics"] : []),
    "ScriptSaber DSL Reference", "Verified Examples",
    ...(replyFormat === "commands" ? ["Studio Command Context"] : []),
    "Current Source",
  ];
  const reference = sections.get("ScriptSaber DSL Reference") ?? "";
  const examples = sections.get("Verified Examples") ?? "";
  const exampleSources = sourceBlocks(examples);
  const currentSource = sourceBlocks(sections.get("Current Source") ?? "");
  const reply = sections.get(requiredReply) ?? "";
  const context = sections.get("Studio Command Context")?.match(/^```json\n([\s\S]*)\n```$/)?.[1];
  let commandContext = null;
  if (context) {
    try {
      commandContext = JSON.parse(context);
    } catch (error) {
      if (!(error instanceof SyntaxError)) throw error;
    }
  }
  return {
    instructionFirst: text.startsWith("You are assisting with editing the ScriptSaber file") &&
      text.slice(0, headings[0]?.index).includes(sourceName),
    sections: headings.map(heading => heading[1]),
    sectionOrder: equal(headings.map(heading => heading[1]), expectedHeadings),
    request: sections.get("Request") ?? "",
    reply: replyFormat === "source"
      ? reply.includes("exactly one") && reply.includes("`scriptsaber`") && reply.includes("complete")
      : reply.includes("one command per line") && reply.includes("Current base revision is `" + commandContext?.currentRevision + "`") &&
        reply.includes("`sourceByteLength`"),
    reference: reference === DSL_REFERENCE &&
      ["XY", "Z = 0", "−Z", ".rotate(...)", "saber.speed", "20,000", "512"].every(term => reference.includes(term)),
    exampleCount: exampleSources.length,
    examples: equal(exampleSources, VERIFIED_EXAMPLES.slice(0, 2).map(example => example.source)),
    source: equal(currentSource, [fencedSource]) && text.split(normalizedSource).length === 2,
    rawSource: prompt.includes(source),
    noSessionDump: !text.includes("## Restore session") && !text.includes("scriptsaber-studio-state"),
    sourceByteLength: Buffer.byteLength(source),
    commandContext,
    diagnosticText: sections.get("Current Diagnostics") ?? "",
  };
}

function promptIsComplete(prompt, expectedRequest = request) {
  return prompt.instructionFirst && prompt.sectionOrder && prompt.request === expectedRequest && prompt.reply &&
    prompt.reference && prompt.examples && prompt.source && prompt.noSessionDump;
}

function matchesCommandContext({ commandContext: context, sourceByteLength }, step, controls) {
  const view = context?.view;
  return equal(Object.keys(context ?? {}).sort(), ["currentRevision", "cursor", "displayedRevision", "sourceByteLength", "stop", "view"]) &&
    context.sourceByteLength === sourceByteLength &&
    context.currentRevision === step.revision && context.displayedRevision === step.displayedRevision &&
    context.stop === step.stop && equal(Object.keys(view ?? {}).sort(), ["frameEnabled", "left", "right"]) &&
    view.frameEnabled === controls.frame && ["left", "right"].every((side, index) => {
      const hand = view[side];
      const [visible, x, y, z, rx, ry, rz] = controls.poses[index];
      return equal(Object.keys(hand ?? {}).sort(), ["positionM", "rotationDeg", "speedMps", "visible"]) &&
        hand.speedMps === controls.speeds[index] && hand.visible === visible &&
        equal(hand.positionM, [x, y, z]) && equal(hand.rotationDeg, [rx, ry, rz]);
    });
}

async function runPrompt(page, capture, source) {
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  const windowsSource = "\ufeff// Keep the Markdown delimiter ``` in this comment.\r\n" +
    normalizeLineEndings(source).replace(/\n$/, "").replaceAll("\n", "\r\n");
  await dragFile(page, sourceName, Buffer.from(windowsSource));
  await page.getByTestId("file-notice").filter({ hasText: "Opened " + sourceName }).waitFor();
  const step = await readStepState(page);
  const controls = await previewControls(page);
  await openShare(page, "ai");
  await page.getByTestId("ai-request-input").fill(request);
  const output = page.getByTestId("ai-prompt-output");
  const copy = page.getByTestId("copy-ai-prompt");
  await copy.click();
  const copied = await waitForShareNotice(page, "success", /copied to clipboard/i);
  const sourcePrompt = await output.inputValue();
  const clipboardMatches = normalizeLineEndings(await page.evaluate(() => navigator.clipboard.readText())) === sourcePrompt;
  const sourceExport = await downloadBytes(page, "download-ai-prompt");
  const sourceExportText = sourceExport.bytes.toString("utf8");
  const sourceResult = readPrompt(sourceExportText, windowsSource, "source");
  await capture("sharing-ai-prompt.png");
  await page.evaluate(() => Object.defineProperty(navigator.clipboard, "writeText", {
    configurable: true,
    value: () => Promise.reject(new Error("Harness clipboard refusal")),
  }));
  let copyError;
  try {
    await copy.click();
    copyError = await waitForShareNotice(page, "error", /could not copy.*Harness clipboard refusal/i);
  } finally {
    await page.evaluate(() => { delete navigator.clipboard.writeText; });
  }
  await page.getByTestId("ai-reply-format").selectOption("commands");
  const commandPrompt = await output.inputValue();
  const commandExport = await downloadBytes(page, "download-ai-prompt");
  const commandExportText = commandExport.bytes.toString("utf8");
  const commandResult = readPrompt(commandExportText, windowsSource, "commands");
  await page.getByTestId("share-close").click();
  return {
    step, controls, clipboardMatches, copied, copyError, sourceResult, commandResult,
    sourceDownload: { filename: sourceExport.filename, identical: normalizeLineEndings(sourceExportText) === sourcePrompt },
    commandDownload: { filename: commandExport.filename, identical: normalizeLineEndings(commandExportText) === commandPrompt },
  };
}

async function documentState(page, source, options) {
  const downloaded = await downloadSource(page, sourceName, source);
  await settlePreview(page);
  return {
    source: downloaded,
    frame: await previewFrame(page, options),
    undo: await page.getByTestId("undo").isEnabled(),
    redo: await page.getByTestId("redo").isEnabled(),
  };
}

async function editorMatches(page, source) {
  const editor = sourceEditor(page);
  await editor.press("ControlOrMeta+a");
  await editor.press("ControlOrMeta+c");
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  await editor.press("ArrowLeft");
  return copied.replaceAll("\r\n", "\n") === source.replaceAll("\r\n", "\n");
}

async function moveHistory(page, action, source, compareTo) {
  const { revision } = await readStepState(page);
  await page.getByTestId(action).click();
  await waitForEdit(page, revision);
  return documentState(page, source, { compareTo });
}

async function runSourcePaste(page, gate, capture, source) {
  const sourceReply = source.replace("section.extrude(700mm", "section.extrude(475mm");
  const original = await previewFrame(page, { saveAs: "sharing-source-original" });
  const ambiguous = fence("scriptsaber", sourceReply) + "\n\n" + fence("scriptsaber", source);
  await openShare(page, "paste");
  const field = page.getByTestId("paste-input");
  const apply = page.getByTestId("apply-paste");
  await field.fill(ambiguous);
  await apply.click();
  const rejection = await waitForShareNotice(page, "error", /multiple candidate code blocks/i);
  const retained = await field.inputValue() === ambiguous;
  await page.getByTestId("share-close").click();
  const rejectedSource = await downloadSource(page, sourceName, source);
  const rejectedFrame = await previewFrame(page, { compareTo: "sharing-source-original" });
  await openShare(page, "paste");
  await field.fill("Here is the updated file.\n\n" + fence("scriptsaber", sourceReply));
  await apply.click();
  await page.getByTestId("share-dialog").waitFor({ state: "hidden" });
  const applied = await documentState(page, sourceReply, { compareTo: "sharing-source-original", saveAs: "sharing-source-applied" });
  await capture("sharing-pasted-source.png");
  const undone = await moveHistory(page, "undo", source, "sharing-source-original");
  const redone = await moveHistory(page, "redo", sourceReply, "sharing-source-applied");
  gate("sharing-paste-source", { original, rejection, retained, rejectedSource, rejectedFrame, applied, undone, redone },
    original.foregroundPixels >= 250 && retained && rejectedSource.identical && samePixels(rejectedFrame) &&
    applied.source.identical && applied.undo && changedPixels(applied.frame) &&
    undone.source.identical && undone.redo && !undone.undo && samePixels(undone.frame) &&
    redone.source.identical && redone.undo && !redone.redo && samePixels(redone.frame));
  return sourceReply;
}

function replaceText(source, before, after, revision) {
  const index = source.indexOf(before);
  if (index < 0) throw new Error("Source does not contain " + before);
  const start = Buffer.byteLength(source.slice(0, index));
  return "replace-text " + revision + " " + JSON.stringify([{ start, end: start + Buffer.byteLength(before), text: after }]);
}

async function runCommandPaste(page, gate, capture, source) {
  await previewFrame(page, { saveAs: "sharing-command-original" });
  const firstOld = "section.extrude(475mm";
  const secondOld = "path2(-20mm";
  const panel = page.getByTestId("share-dialog");
  const mode = page.getByTestId("paste-mode");
  const input = page.getByTestId("paste-input");
  const apply = page.getByTestId("apply-paste");

  async function prepareCommands(firstNew, secondNew) {
    const { revision } = await readStepState(page);
    const first = source.replace(firstOld, firstNew);
    await openShare(page, "paste");
    await mode.selectOption("commands");
    return {
      text: [replaceText(source, firstOld, firstNew, revision), replaceText(first, secondOld, secondNew, revision + 1)],
      expected: first.replace(secondOld, secondNew),
    };
  }

  const fenced = await prepareCommands("section.extrude(630mm", "path2(-30mm");
  await input.fill(fence("text", [...fenced.text, "cursor 2 7"].join("\n")));
  await apply.click();
  await panel.waitFor({ state: "hidden" });
  await sourceEditor(page).focus();
  const commandCursor = await selectionState(page);
  const applied = await documentState(page, fenced.expected, { compareTo: "sharing-command-original" });
  const undone = await moveHistory(page, "undo", source, "sharing-command-original");

  const plain = await prepareCommands("section.extrude(810mm", "path2(-35mm");
  const commands = [...plain.text, "invalid-command", "speed left 12"].join("\n");
  await input.fill(commands);
  await apply.click();
  const rejection = await waitForShareNotice(page, "error", /line 3.*invalid-command/i);
  const retained = await input.inputValue() === commands;
  await capture("sharing-partial-commands.png");
  await page.getByTestId("share-close").click();
  const partial = await documentState(page, plain.expected, { compareTo: "sharing-command-original" });
  const partialEditorMatches = await editorMatches(page, plain.expected);
  const speed = await page.getByTestId("speed-left-input").inputValue();
  const partialUndone = await moveHistory(page, "undo", source, "sharing-command-original");
  gate("sharing-paste-commands", { applied, commandCursor, undone, rejection, retained, partial, partialEditorMatches, speed, partialUndone },
    commandCursor?.line === fenced.expected.split("\n")[1] && commandCursor.column === 7 &&
    applied.source.identical && applied.undo && changedPixels(applied.frame) &&
    undone.source.identical && undone.redo && samePixels(undone.frame) && retained &&
    partial.source.identical && partialEditorMatches && partial.undo && changedPixels(partial.frame) && speed === "0" &&
    partialUndone.source.identical && partialUndone.redo && samePixels(partialUndone.frame));
}

async function previewControls(page) {
  return page.getByTestId("studio-app").evaluate(app => {
    const byId = id => app.querySelector(`[data-testid="${id}"]`);
    return {
      frame: byId("frame-enabled-toggle").checked,
      speeds: ["left", "right"].map(side => byId(`speed-${side}-input`).valueAsNumber),
      poses: ["left", "right"].map(side => [
        byId(`pose-${side}-visible`).checked,
        ...["pos", "rot"].flatMap(kind => ["x", "y", "z"].map(axis => byId(`pose-${side}-${kind}-${axis}`).valueAsNumber)),
      ]),
    };
  });
}

async function setSpeed(page, side, value) {
  await page.getByTestId(`speed-${side}-input`).evaluate((input, value) => {
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }, String(value));
}

async function sessionState(page, source, options) {
  const document = await documentState(page, source, options);
  await sourceEditor(page).focus();
  const selection = await selectionState(page);
  return { ...document, cursor: { line: selection?.line, column: selection?.column },
    step: await readStepState(page), controls: await previewControls(page) };
}

async function runToml(page, enter, gate, capture, source, prompt) {
  await selectStop(page, 13);
  await page.getByTestId("frame-enabled-toggle").uncheck();
  await setSpeed(page, "left", 5);
  await setSpeed(page, "right", 11);
  const drawer = page.getByTestId("preview-controls-toggle");
  await drawer.click();
  const rotation = page.getByTestId("pose-left-rot-x");
  await rotation.fill("22");
  await rotation.press("Tab");
  await drawer.click();
  const draft = source.replace("let grain", "??? grain");
  await replaceInLine(page, source, "let grain", "??? grain");
  const editor = sourceEditor(page);
  await editor.press("ControlOrMeta+Home");
  await editor.press("ArrowDown");
  await editor.press("End");
  const expectedCursor = { line: 2, column: Array.from(draft.split("\n")[1]).length + 1 };
  const original = await sessionState(page, draft, { saveAs: "sharing-toml" });
  const diagnosticRows = await page.getByTestId("diagnostic-row").allTextContents();
  const diagnostics = diagnosticRows.map(text => text.match(/^(\d+):(\d+)\s+(.+)$/));

  await openShare(page, "ai");
  const copy = page.getByTestId("copy-ai-prompt").and(page.locator(":enabled"));
  await copy.waitFor({ state: "visible" });
  const output = page.getByTestId("ai-prompt-output");
  const reopened = readPrompt(await output.inputValue(), draft, "commands", true);
  const format = page.getByTestId("ai-reply-format");
  await format.selectOption("source");
  const reopenedSource = readPrompt(await output.inputValue(), draft, "source", true);
  const draftLines = draft.split("\n");
  const diagnosticMatches = diagnostics.length > 0 && diagnostics.every(diagnostic => diagnostic != null &&
    reopened.diagnosticText.includes(`Line ${diagnostic[1]}, column ${diagnostic[2]}: ${diagnostic[3]}\n`) &&
    reopened.diagnosticText.includes(`${diagnostic[1]} | ${draftLines[Number(diagnostic[1]) - 1]}`)) &&
    reopenedSource.diagnosticText === reopened.diagnosticText;
  const downloadMatches = download => download.filename === "etched-saber-ai-prompt.md" && download.identical;
  gate("sharing-ai-prompt", { ...prompt, reopened, reopenedSource, diagnosticRows, diagnosticMatches },
    promptIsComplete(prompt.sourceResult) && prompt.sourceResult.rawSource &&
    prompt.sourceResult.commandContext == null && promptIsComplete(prompt.commandResult) &&
    prompt.commandResult.rawSource && matchesCommandContext(prompt.commandResult, prompt.step, prompt.controls) &&
    prompt.clipboardMatches && downloadMatches(prompt.sourceDownload) && downloadMatches(prompt.commandDownload) &&
    promptIsComplete(reopenedSource) && promptIsComplete(reopened) &&
    matchesCommandContext(reopened, original.step, original.controls) &&
    reopened.commandContext.cursor?.line === expectedCursor.line &&
    reopened.commandContext.cursor.column === expectedCursor.column && reopened.commandContext.stop === 13 &&
    reopened.commandContext.currentRevision > prompt.commandResult.commandContext.currentRevision && diagnosticMatches);

  enter("sharing-ai-repair");
  const requestInput = page.getByTestId("ai-request-input");
  await requestInput.fill("");
  const blankRequest = await requestInput.inputValue();
  await page.getByTestId("share-tab-paste").click();
  await page.getByTestId("share-tab-ai").click();
  await copy.waitFor({ state: "visible" });
  const repair = readPrompt(await output.inputValue(), draft, "source", true);
  await format.selectOption("commands");
  const refresh = page.getByTestId("refresh-ai-prompt");
  await refresh.click();
  await copy.waitFor({ state: "visible" });
  const refreshed = readPrompt(await output.inputValue(), draft, "commands", true);
  const repairIntent = "Fix all diagnostics below and preserve the intended shape and materials.";
  gate("sharing-ai-repair", { blankRequest, repair, refreshed, diagnosticRows },
    blankRequest === "" && promptIsComplete(reopenedSource) && diagnosticMatches &&
    promptIsComplete(repair, repairIntent + " Return the complete valid .scriptsaber file.") &&
    promptIsComplete(refreshed, repairIntent + " Return only the Studio logical commands that repair the source.") &&
    repair.diagnosticText === reopenedSource.diagnosticText && refreshed.diagnosticText === repair.diagnosticText &&
    matchesCommandContext(refreshed, original.step, original.controls) &&
    equal(refreshed.commandContext, reopened.commandContext));

  enter("sharing-session-roundtrip");
  await page.getByTestId("share-tab-toml").click();
  const download = await downloadBytes(page, "download-toml");
  const toml = download.bytes.toString("utf8");
  const exportMatches = toml === await page.getByTestId("toml-export-output").inputValue();
  await page.getByTestId("share-close").click();

  const panel = page.getByTestId("share-dialog");
  const restoreField = page.getByTestId("toml-restore-input");
  const restore = page.getByTestId("restore-toml");
  async function restoreText(text) {
    await openShare(page, "toml");
    await restoreField.fill(text);
    await restore.click();
  }
  await openExample(page, "compact-prism-core");
  await settlePreview(page);
  const different = await previewFrame(page, { compareTo: "sharing-toml" });
  await restoreText(toml);
  await panel.waitFor({ state: "hidden" });
  const pasted = await sessionState(page, draft, { compareTo: "sharing-toml" });

  // A second restore can reuse every Engine revision and stop for different meshes.
  const oldGuide = "box(40mm";
  const widerGuide = "box(90mm";
  await restoreText(toml.replaceAll(oldGuide, widerGuide));
  await panel.waitFor({ state: "hidden" });
  const alternate = await sessionState(page, draft.replace(oldGuide, widerGuide), { compareTo: "sharing-toml" });

  await openExample(page, "compact-prism-core");
  const acceptedDrop = await dragFile(page, download.filename, download.bytes);
  const fileNotice = page.getByTestId("file-notice");
  await fileNotice.filter({ hasText: /restored session from/i }).waitFor();
  const dropped = await sessionState(page, draft, { compareTo: "sharing-toml" });
  await capture("sharing-toml-restored.png");
  const staleAt13 = ({ step }) => step.stop === 13 && step.selectedStop === 13 && step.stale &&
    step.displayedRevision !== step.revision && Boolean(step.banner) && step.canvasVisible;
  const restored = state => state.source.identical && staleAt13(state) && samePixels(state.frame) &&
    equal(state.controls, original.controls) && equal(state.cursor, original.cursor);
  gate("sharing-session-roundtrip", { filename: download.filename, exportMatches, original, different, pasted, alternate, acceptedDrop, dropped },
    download.filename === "etched-saber-session.toml" && exportMatches && toml.includes("displayed_stop = 13") &&
    original.source.identical && original.frame.foregroundPixels >= 250 && staleAt13(original) &&
    original.cursor.line === draft.split("\n")[1] && original.cursor.column === expectedCursor.column &&
    original.controls.frame === false && equal(original.controls.speeds, [5, 11]) && original.controls.poses[0][4] === 22 &&
    different.foregroundPixels >= 250 && different.hash !== original.frame.hash &&
    acceptedDrop && restored(pasted) && restored(dropped) &&
    alternate.source.identical && equal(alternate.step, pasted.step) && changedPixels(alternate.frame));

  enter("sharing-session-invalid");
  const invalid = "[document\nname = ";
  await restoreText(invalid);
  const rejectedPaste = await waitForShareNotice(page, "error", /could not restore session TOML/i);
  const retained = await restoreField.inputValue() === invalid;
  await page.getByTestId("share-close").click();
  const afterInvalidPaste = await sessionState(page, draft, { compareTo: "sharing-toml" });
  const badDrop = await dragFile(page, "invalid.toml", Buffer.from([0xff]));
  const rejectedDrop = fileNotice.and(page.locator('[data-state="error"]')).filter({ hasText: /UTF-8/i });
  await rejectedDrop.waitFor();
  const dropMessage = await rejectedDrop.textContent();
  const afterInvalidDrop = await sessionState(page, draft, { compareTo: "sharing-toml" });
  gate("sharing-session-invalid", { rejectedPaste, retained, afterInvalidPaste, badDrop, rejectedDrop: dropMessage, afterInvalidDrop },
    retained && badDrop && [afterInvalidPaste, afterInvalidDrop].every(state =>
      restored(state) && equal(state.step, dropped.step) && state.undo === dropped.undo && state.redo === dropped.redo));
}

export async function runSharingScenarios(page, enter, gate, capture) {
  const source = await readFile(sourceFile, "utf8");
  enter("sharing-ai-prompt");
  const prompt = await runPrompt(page, capture, source);
  await openExample(page, "etched-saber");
  await settlePreview(page);
  enter("sharing-paste-source");
  const edited = await runSourcePaste(page, gate, capture, source);
  enter("sharing-paste-commands");
  await runCommandPaste(page, gate, capture, edited);
  enter("sharing-session-roundtrip");
  await runToml(page, enter, gate, capture, edited, prompt);
}

export async function runMobileSharingScenario(page, enter, gate, capture) {
  enter("sharing-mobile");
  await openShare(page, "ai");
  const layouts = {};
  for (const tab of ["ai", "paste", "toml"]) {
    await page.getByTestId(`share-tab-${tab}`).click();
    layouts[tab] = await page.evaluate(tab => {
      const targets = ["studio-toolbar", "share-dialog", "share-tabs", "share-panel-" + tab];
      const widths = Object.fromEntries(targets.map(testId => {
        const element = document.querySelector(`[data-testid="${testId}"]`);
        const { left, right } = element.getBoundingClientRect();
        return [testId, { left, right, client: element.clientWidth, scroll: element.scrollWidth }];
      }));
      const fields = [...document.querySelectorAll(`[data-testid="share-panel-${tab}"] :is(button, select, textarea)`)]
        .map(element => {
          const { left, right } = element.getBoundingClientRect();
          return { left, right };
        });
      return { width: innerWidth, height: innerHeight, rootScroll: document.documentElement.scrollWidth, widths, fields };
    }, tab);
  }
  await capture("sharing-mobile.png");
  await page.getByTestId("share-close").click();
  gate("sharing-mobile", { layouts }, Object.values(layouts).every(({ width, height, rootScroll, widths, fields }) =>
    width === 390 && height === 844 && rootScroll <= width && fields.length > 0 &&
    Object.values(widths).every(box => box.client > 0 && box.left >= 0 && box.right <= width && box.scroll <= box.client + 1) &&
    fields.every(box => box.left >= 0 && box.right > box.left && box.right <= width)));
}
