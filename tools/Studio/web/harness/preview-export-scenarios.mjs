import { waitForShareNotice } from "./sharing-scenarios.mjs";
import { downloadBytes, openExample } from "./editor-actions.mjs";
import { dragPreview, previewFrame, settlePreview } from "./preview-actions.mjs";

export const previewExportArtifact = "preview-export.png";

export const previewExportGates = {
  "preview-export-save-png": "The downloaded PNG is opaque and matches the live 3D view, with no geometry uploads",
  "preview-export-copy-image": "Copy image writes a matching PNG and directs clipboard-denied and unsupported browsers to Save PNG",
};

async function comparePreviewImage(page, screenshot, downloaded) {
  return page.evaluate(async ({ reference, candidate }) => {
    const pngBlob = encoded => new Blob([Uint8Array.from(atob(encoded), character => character.charCodeAt(0))],
      { type: "image/png" });
    const clipboard = candidate == null ? await navigator.clipboard.read() : [];
    const item = clipboard.find(entry => entry.types.includes("image/png"));
    const blob = candidate == null ? await item?.getType("image/png") : pngBlob(candidate);
    if (!blob || blob.type !== "image/png") return null;
    const [image, screen] = await Promise.all([createImageBitmap(blob), createImageBitmap(pngBlob(reference))]);
    try {
      const { width, height } = image;
      const canvas = new OffscreenCanvas(width, height);
      const context = canvas.getContext("2d", { willReadFrequently: true });
      context.drawImage(image, 0, 0);
      const data = context.getImageData(0, 0, width, height).data;
      context.clearRect(0, 0, width, height);
      context.drawImage(screen, 0, 0, width, height);
      const visible = context.getImageData(0, 0, width, height).data;
      let nonOpaque = 0;
      let differentPixels = 0;
      let totalMaxChannelDelta = 0;
      const hands = [{ foreground: 0, reference: 0, overlap: 0 }, { foreground: 0, reference: 0, overlap: 0 }];
      for (let offset = 0; offset < data.length; offset += 4) {
        const hand = hands[Number((offset / 4) % width >= width / 2)];
        // The dark grid is well below this value; either illuminated blade is above it.
        const foreground = Math.max(data[offset], data[offset + 1], data[offset + 2]) >= 96;
        const expected = Math.max(visible[offset], visible[offset + 1], visible[offset + 2]) >= 96;
        hand.foreground += Number(foreground);
        hand.reference += Number(expected);
        hand.overlap += Number(foreground && expected);
        nonOpaque += Number(data[offset + 3] !== 255);
        const delta = Math.max(Math.abs(data[offset] - visible[offset]),
          Math.abs(data[offset + 1] - visible[offset + 1]), Math.abs(data[offset + 2] - visible[offset + 2]));
        totalMaxChannelDelta += delta;
        differentPixels += Number(delta > 12);
      }
      const pixels = width * height;
      return { width, height, visibleWidth: screen.width, visibleHeight: screen.height, bytes: blob.size,
        nonOpaque, meanMaxChannelDelta: totalMaxChannelDelta / pixels, differentPixels, hands };
    } finally {
      image.close();
      screen.close();
    }
  }, { reference: screenshot.toString("base64"), candidate: downloaded?.toString("base64") ?? null });
}

function matchesPreview(image, frame) {
  return image != null && image.bytes > 24 && image.width === frame.width && image.height === frame.height &&
    Math.abs(image.visibleWidth - frame.width) <= 1 && Math.abs(image.visibleHeight - frame.height) <= 1 &&
    image.nonOpaque === 0 && image.meanMaxChannelDelta <= 3 &&
    image.differentPixels <= image.width * image.height * 0.02 && image.hands.every(hand =>
      hand.foreground >= 250 && hand.reference >= 250 &&
      hand.overlap >= 0.95 * Math.max(hand.foreground, hand.reference));
}

function redrewWithoutUploads(before, after) {
  return after.frames > before.frames && after.hash === before.hash &&
    after.uploads.vertex === before.uploads.vertex && after.uploads.index === before.uploads.index;
}

export async function runPreviewExportScenarios(page, enter, gate, saveArtifact) {
  enter("preview-export-save-png");
  await openExample(page, "compact-prism-core");
  await settlePreview(page);
  const initial = await previewFrame(page);
  await dragPreview(page, 58, 21);
  await settlePreview(page);
  const frame = await previewFrame(page);
  const visible = await page.getByTestId("preview-canvas").screenshot({ animations: "disabled" });
  await page.getByTestId("open-share").click();

  const save = page.getByTestId("save-preview-png");
  const download = await downloadBytes(page, "save-preview-png");
  saveArtifact(download.bytes);
  const signature = download.bytes.subarray(0, 8).toString("hex") === "89504e470d0a1a0a";
  const image = signature ? await comparePreviewImage(page, visible, download.bytes) : null;
  const afterSave = await previewFrame(page);
  gate("preview-export-save-png", { filename: download.filename, signature, image, initial, frame, afterSave },
    download.filename === "compact-prism-core-preview.png" && signature && frame.hash !== initial.hash &&
    matchesPreview(image, frame) && redrewWithoutUploads(frame, afterSave));

  enter("preview-export-copy-image");
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  const copy = page.getByTestId("copy-preview-image");
  await copy.click();
  const copied = await waitForShareNotice(page, "success", /3D preview image copied to clipboard/i);
  const copiedImage = await comparePreviewImage(page, visible);
  const afterCopy = await previewFrame(page);
  await page.evaluate(() => Object.defineProperty(navigator.clipboard, "write", {
    configurable: true,
    value: () => Promise.reject(new DOMException("Harness denied access", "NotAllowedError")),
  }));
  let denied;
  try {
    await copy.click();
    denied = await waitForShareNotice(page, "error", /could not be written.*Use Save PNG/i);
  } finally {
    await page.evaluate(() => { delete navigator.clipboard.write; });
  }

  const clipboardItem = await page.evaluateHandle(() => window.ClipboardItem);
  let unavailable;
  try {
    await page.evaluate(() => { window.ClipboardItem = undefined; });
    await copy.click();
    unavailable = await waitForShareNotice(page, "error", /clipboard is unavailable.*Use Save PNG/i);
  } finally {
    try {
      await page.evaluate(original => { window.ClipboardItem = original; }, clipboardItem);
    } finally {
      await clipboardItem.dispose();
    }
  }
  const saveAvailable = await save.isEnabled();
  const afterFallback = await previewFrame(page);
  await page.getByTestId("share-close").click();
  await page.getByTestId("preview-reset-view").click();
  gate("preview-export-copy-image", { copied, copiedImage, afterCopy, afterFallback, denied, unavailable, saveAvailable },
    matchesPreview(copiedImage, frame) && redrewWithoutUploads(afterSave, afterCopy) &&
    afterFallback.uploads.vertex === frame.uploads.vertex && afterFallback.uploads.index === frame.uploads.index &&
    Boolean(denied && unavailable) && saveAvailable);
}
