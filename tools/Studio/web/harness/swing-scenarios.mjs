import { openExample } from "./editor-actions.mjs";
import { nextPreviewFrame, previewFrame, settlePreview } from "./preview-actions.mjs";

export const swingScreenshots = {
  "preview-swing-trail.png": "preview-canvas",
};

export const swingGates = {
  "preview-swing-trail": "Swing is off by default, and enabling it while paused brightens background pixels where the off frame had none, then restoring the off frame exactly",
};

function restored(frame) {
  return frame.comparison?.sameSize && frame.comparison.changedPixels === 0;
}

export async function runSwingScenario(page, enter, gate, capture) {
  enter("preview-swing-trail");
  await openExample(page, "etched-saber");
  const drawerToggle = page.getByTestId("preview-controls-toggle");
  if (await drawerToggle.getAttribute("aria-expanded") !== "true") await drawerToggle.click();
  const layoutFrame = await previewFrame(page);
  await page.getByTestId("pose-left-reset").click();
  await page.getByTestId("pose-right-reset").click();
  await nextPreviewFrame(page, layoutFrame);
  await drawerToggle.click();
  await page.getByTestId("preview-reset-view").click();
  await settlePreview(page);
  const off = await previewFrame(page, { saveAs: "swing-off", measureSilhouettes: true });
  const toggle = page.getByTestId("swing-enabled-toggle");
  const defaultChecked = await toggle.isChecked();
  await toggle.check();
  const on = await nextPreviewFrame(page, off, {
    compareTo: "swing-off", measureBackgroundIncrease: true,
  });
  await capture("preview-swing-trail.png");
  await toggle.uncheck();
  const restoredFrame = await nextPreviewFrame(page, on, { compareTo: "swing-off" });
  const trail = on.backgroundIncrease;
  gate("preview-swing-trail", { defaultChecked, off, on, restoredFrame, trail },
    !defaultChecked && trail?.sameSize === true && trail.backgroundPixels > 0 &&
    trail.brighterPixels >= 100 && trail.maxIncrease >= 8 && restored(restoredFrame));
}
