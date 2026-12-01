import { readBrowserProbe } from "./browser-probe.mjs";
import { openExample } from "./editor-actions.mjs";
import { settlePreview } from "./preview-actions.mjs";

export const bloomScreenshots = {
  "bloom-compact-prism.png": "preview-canvas",
  "bloom-blade-and-grip.png": "preview-canvas",
  "bloom-etched-saber.png": "preview-canvas",
};

export const bloomGates = {
  "bloom-player-color": "At least 100 background pixels near each Compact Prism silhouette brighten by four or more RGB levels",
  "bloom-fixed-color": "Blade and Grip preserves opaque sRGB face colors and changes no background channel by more than one level",
  "bloom-frame-color": "Etched Saber with on frame enabled preserves opaque sRGB face colors and changes no background channel by more than one level",
};

function hasBothSilhouettes(bloom) {
  return bloom?.outsidePixels >= 250 && bloom.hands.every(hand =>
    hand.fullyCoveredPixels >= 250 && hand.opaquePixels === hand.fullyCoveredPixels);
}

function preservesFacesAndBackground(bloom) {
  return hasBothSilhouettes(bloom) && bloom.maxOutsideDelta <= 1 &&
    bloom.hands.every(hand => hand.maxFaceColorDelta <= 1);
}

export async function runBloomScenarios(page, enter, gate, capture) {
  const reset = page.getByTestId("preview-reset-view");
  async function measure(example, image) {
    await openExample(page, example);
    await reset.click();
    await settlePreview(page);
    const { gl } = await readBrowserProbe(page, { measureBloom: true });
    await capture(image);
    return gl.bloom;
  }

  enter("bloom-player-color");
  const player = await measure("compact-prism-core", "bloom-compact-prism.png");
  gate("bloom-player-color", player, hasBothSilhouettes(player) &&
    player.hands.every(hand => hand.brighterNearPixels >= 100));

  enter("bloom-fixed-color");
  const fixed = await measure("blade-and-grip", "bloom-blade-and-grip.png");
  gate("bloom-fixed-color", fixed, preservesFacesAndBackground(fixed));

  enter("bloom-frame-color");
  const etched = await measure("etched-saber", "bloom-etched-saber.png");
  const frameEnabled = await page.getByTestId("frame-enabled-toggle").isChecked();
  gate("bloom-frame-color", { frameEnabled, ...etched }, frameEnabled && preservesFacesAndBackground(etched));
}
