import { createHash } from "node:crypto";
import { readBrowserProbe } from "./browser-probe.mjs";

export function sourceEditor(page) {
  return page.getByTestId("source-editor").locator('.cm-content[contenteditable="true"]');
}

export async function editorState(page) {
  return page.getByTestId("studio-app").evaluate(app => ({
    revision: Number(app.dataset.revision),
    ready: app.dataset.ready,
    activeExample: app.dataset.example ?? null,
    name: app.querySelector("#document-name")?.textContent ?? null,
    canvas: app.querySelector('[data-testid="preview-canvas"]')?.dataset.renderState ?? null,
  }));
}

export async function waitForEdit(page, previousRevision) {
  await page.waitForFunction(revision => {
    const app = document.querySelector('[data-testid="studio-app"]');
    return app?.dataset.ready === "true" && Number(app.dataset.revision) > revision;
  }, previousRevision);
  return editorState(page);
}

export async function openExample(page, example) {
  await page.getByTestId("example-select").selectOption(example);
  await page.waitForFunction(example => {
    const app = document.querySelector('[data-testid="studio-app"]');
    const select = document.querySelector('[data-testid="example-select"]');
    return app?.dataset.ready === "true" && app.dataset.example === example &&
      select?.value === example && !select.disabled;
  }, example);
  return editorState(page);
}

export async function selectionState(page) {
  return page.evaluate(() => {
    const editor = document.querySelector('[data-testid="source-editor"] .cm-content');
    const selected = getSelection();
    const node = selected?.anchorNode;
    const element = node instanceof Element ? node : node?.parentElement;
    const line = element?.closest(".cm-line");
    if (!editor || !line || !editor.contains(line)) return null;

    const prefix = document.createRange();
    prefix.selectNodeContents(line);
    prefix.setEnd(node, selected.anchorOffset);
    return {
      focused: document.activeElement === editor,
      text: selected.toString(),
      line: line.textContent,
      column: Array.from(prefix.toString()).length + 1,
      visibleLineIndex: Array.from(editor.querySelectorAll(".cm-line")).indexOf(line),
    };
  });
}

export async function replaceInLine(page, source, before, after) {
  const offset = source.indexOf(before);
  if (offset < 0 || source.indexOf(before, offset + before.length) !== -1 || /[\r\n]/.test(before)) {
    throw new Error(`Expected one occurrence on a single source line: ${before}`);
  }
  const linesAbove = source.slice(0, offset).split(/\r\n|\r|\n/).length - 1;
  const lineSuffix = source.slice(offset + before.length).split(/\r\n|\r|\n/, 1)[0];

  await sourceEditor(page).focus();
  await page.keyboard.press(process.platform === "darwin" ? "Meta+ArrowUp" : "Control+Home");
  for (let line = 0; line < linesAbove; line += 1) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("End");
  for (const _ of lineSuffix) await page.keyboard.press("ArrowLeft");
  for (const _ of before) await page.keyboard.press("Shift+ArrowLeft");
  const selection = await selectionState(page);
  if (!selection?.focused || selection.text !== before) {
    throw new Error(`Could not select ${JSON.stringify(before)} by keyboard: ${JSON.stringify(selection)}`);
  }

  const { revision } = await editorState(page);
  await page.keyboard.insertText(after.replace(/\r\n|\r/g, "\n"));
  return waitForEdit(page, revision);
}

function digest(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

export async function downloadBytes(page, buttonId) {
  const [download] = await Promise.all([
    page.waitForEvent("download"), page.getByTestId(buttonId).click(),
  ]);
  const stream = await download.createReadStream();
  const chunks = [];
  for await (const chunk of stream) chunks.push(chunk);
  return { filename: download.suggestedFilename(), bytes: Buffer.concat(chunks) };
}

export async function downloadSource(page, name, source) {
  const { filename, bytes: actual } = await downloadBytes(page, "download-source");
  const expected = Buffer.from(source, "utf8");
  return {
    name: filename,
    expectedName: name,
    bytes: actual.length,
    expectedBytes: expected.length,
    sha256: digest(actual),
    expectedSha256: digest(expected),
    identical: filename === name && actual.equals(expected),
  };
}

export async function frameState(page, options) {
  const gl = (await readBrowserProbe(page, options))?.gl;
  if (!gl) return null;
  return { state: await page.getByTestId("preview-canvas").getAttribute("data-render-state"),
    draws: gl.draws, ...gl.frame, comparison: gl.comparison };
}

export function drewSaber(frame) {
  return frame?.state === "drawn" && frame.draws > 0 && frame.foregroundPixels >= 250;
}

export async function dragFile(page, name, bytes, whileDragging) {
  const zone = page.getByTestId("drop-zone");
  const dataTransfer = await page.evaluateHandle(({ name, bytes }) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([new Uint8Array(bytes)], name));
    return transfer;
  }, { name, bytes: Array.from(bytes) });

  try {
    await zone.dispatchEvent("dragenter", { dataTransfer });
    await zone.dispatchEvent("dragover", { dataTransfer });
    const indicator = await page.getByTestId("drop-indicator").isVisible();
    await whileDragging?.();
    await zone.dispatchEvent("drop", { dataTransfer });
    return indicator;
  } finally {
    await dataTransfer.dispose();
  }
}
