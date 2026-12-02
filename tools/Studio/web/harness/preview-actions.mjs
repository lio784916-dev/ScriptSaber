import { readBrowserProbe } from "./browser-probe.mjs";
import { dragFile } from "./editor-actions.mjs";

export function settlePreview(page) {
  return page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}

export async function previewFrame(page, options) {
  const { gl, silhouettes } = await readBrowserProbe(page, options);
  return { ...gl.frame, frames: gl.frames, uploads: gl.uploads, projection: gl.projection,
    comparison: gl.comparison, backgroundIncrease: gl.backgroundIncrease, silhouettes };
}

export async function nextPreviewFrame(page, frame, options) {
  await page.waitForFunction(previous => {
    const probe = globalThis[Symbol.for("ScriptSaber.WebHarness")];
    const canvas = document.querySelector('[data-testid="preview-canvas"]');
    return probe?.read(canvas).gl?.frames > previous;
  }, frame.frames);
  await settlePreview(page);
  return previewFrame(page, options);
}

export async function dropPreviewSource(page, name, source) {
  await dragFile(page, name, Buffer.from(source));
  await page.waitForFunction(name => {
    const app = document.querySelector('[data-testid="studio-app"]');
    const select = app?.querySelector('[data-testid="example-select"]');
    return app?.dataset.ready === "true" && !app.dataset.example && !select?.disabled &&
      app.querySelector("#document-name")?.textContent === name;
  }, name);
  await settlePreview(page);
}

export async function dragPreview(page, deltaX, deltaY) {
  const canvas = page.getByTestId("preview-canvas");
  await canvas.scrollIntoViewIfNeeded();
  const box = await canvas.boundingBox();
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  try {
    await page.mouse.move(x + deltaX, y + deltaY, { steps: 4 });
    const captured = await canvas.evaluate(element => element.hasPointerCapture(1));
    return { captured, dragging: await canvas.getAttribute("data-dragging") };
  } finally {
    await page.mouse.up();
  }
}

export function fractionRegion(frame, from, to, side = null) {
  const silhouettes = side === null ? frame.silhouettes : [frame.silhouettes[side]];
  const left = side === null ? 0 : side * Math.floor(frame.width / 2);
  const right = side === null ? frame.width : (side + 1) * Math.floor(frame.width / 2);
  const top = Math.min(...silhouettes.map(silhouette => silhouette.top));
  const bottom = Math.max(...silhouettes.map(silhouette => silhouette.bottom));
  return [left, top + (bottom - top) * from, right, top + (bottom - top) * to];
}
