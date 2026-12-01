import { readFile } from "node:fs/promises";
import { openExample } from "./editor-actions.mjs";
import {
  dragPreview, dropPreviewSource, fractionRegion, nextPreviewFrame, previewFrame, settlePreview,
} from "./preview-actions.mjs";

const examples = new URL("../../../../examples/", import.meta.url);

// 柄を持たない固定色の角柱。柄が入ると Blade and Grip では発光 0 の判定に使えないため、ここに置く。
const fixedBlade = `blade {
    let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#40C080).emission(1.5)
}

grip {}

trail {
    let ribbon = plane(bottom = 0mm, top = 700mm, emission = 1.5)
}

on frame {}
`;

export const surfaceScreenshots = {
  "surface.png": "preview-canvas",
  "surface-no-stripes.png": "preview-canvas",
  "surface-matcap-light-one.png": "preview-canvas",
  "surface-matcap-light-two.png": "preview-canvas",
};

export const surfaceGates = {
  "surface-uv-stripes": "Etched Saber has repeated light/dark UV bands inside each grip that disappear with uniform stripe colors",
  "surface-color-noise": "Neutralizing only the color noise brightens interior pixels on the Etched Saber blade and collar",
  "surface-normal-noise": "Removing only the Etched Saber normal map changes interior blade and collar pixels",
  "surface-two-light-matcap": "Each Etched Saber MatCap light independently brightens real foreground pixels at its viewing angle",
  "basic-lighting-emission": "Increasing only emission on the basic-lit fixed-color blade brightens its foreground pixels; all opaque foreground pixels at zero emission are black",
};

function replaceOnce(source, original, replacement) {
  const pieces = source.split(original);
  if (pieces.length !== 2) throw new Error(`Expected one surface fixture declaration: ${original}`);
  return pieces.join(replacement);
}

function sameSilhouette(region) {
  return Boolean(region?.foregroundOverlap && region.foreground === region.referenceForeground &&
    region.foreground === region.foregroundOverlap);
}

function changedRegion(region, pixels, peak = 3) {
  return sameSilhouette(region) && region.significantPixels >= pixels && region.maxChannelDelta >= peak;
}

export async function runSurfaceScenarios(page, enter, gate, capture) {
  const etched = await readFile(new URL("etched-saber.scriptsaber", examples), "utf8");
  const reset = page.getByTestId("preview-reset-view");
  async function openEtched() {
    await openExample(page, "etched-saber");
    await reset.click();
    await settlePreview(page);
  }
  async function compareSource(name, source, compareTo, regions, saveAs) {
    await dropPreviewSource(page, `${name}.scriptsaber`, source);
    return (await previewFrame(page, { compareTo, regions, saveAs })).comparison;
  }

  enter("surface-uv-stripes");
  await openEtched();
  const mode = await page.locator("#renderer-mode").textContent();
  const etchedFrame = await previewFrame(page, { saveAs: "surface-etched", measureSilhouettes: true });
  const grips = {
    left: fractionRegion(etchedFrame, 0.85, 0.98, 0),
    right: fractionRegion(etchedFrame, 0.85, 0.98, 1),
  };
  await capture("surface.png");
  // Keep the stripe shader active and equalize its two colors for the control.
  const uniformWrap = replaceOnce(etched, "#FFFFFF, #808080", "#FFFFFF, #FFFFFF");
  const unstriped = await compareSource("surface-uniform-wrap", uniformWrap, "surface-etched", grips, "surface-uniform-wrap");
  await capture("surface-no-stripes.png");
  await openEtched();
  const striped = (await previewFrame(page, { compareTo: "surface-uniform-wrap", regions: grips })).comparison;
  gate("surface-uv-stripes", { mode, unstriped, striped }, mode === "WebGL2 · Surface" &&
    Object.values(striped?.regions ?? {}).length === 2 &&
    Object.values(striped.regions).every(region => changedRegion(region, 100, 15) && region.darkerBands >= 6) &&
    Object.values(unstriped?.regions ?? {}).every(region => region.darkerBands === 0));

  const steelRegions = {
    blade: fractionRegion(etchedFrame, 0.06, 0.78),
    collar: fractionRegion(etchedFrame, 0.813, 0.842),
    grip: fractionRegion(etchedFrame, 0.86, 0.98),
  };
  enter("surface-color-noise");
  const neutralNoise = replaceOnce(etched, ".range(0.82, 1.0)", ".range(1.0, 1.0)");
  const color = await compareSource("surface-neutral-noise", neutralNoise, "surface-etched", steelRegions);
  gate("surface-color-noise", color, changedRegion(color?.regions?.blade, 60) &&
    changedRegion(color?.regions?.collar, 12) && color.regions.grip.changedPixels === 0 &&
    [color.regions.blade, color.regions.collar].every(region => region.channelDelta.every(delta => delta > 0)));

  async function compareLight(name, drag, light) {
    await openEtched();
    const before = await previewFrame(page);
    await dragPreview(page, 0, drag);
    const saveAs = `surface-light-${name}`;
    const angled = await nextPreviewFrame(page, before, { saveAs });
    await capture(`surface-matcap-light-${name}.png`);
    const control = replaceOnce(etched, light, "");
    const regions = { full: [0, 0, angled.width, angled.height] };
    const comparison = await compareSource(`surface-no-light-${name}`, control, saveAs, regions);
    return { light: name, saveAs, regions, comparison };
  }

  enter("surface-two-light-matcap");
  const firstLight = await compareLight("one", 48,
    "\n    .light(angle = 135deg, tilt = 35deg, intensity = 1.0, color = #FFFFFF, width = 12deg)");

  enter("surface-normal-noise");
  // At the first light's angle the perturbed normals modulate the light. Give each part
  // the same material with only its normal map removed, so a pixel change identifies that part.
  const steelDeclaration = etched.slice(etched.indexOf("let etchedSteel"), etched.indexOf("let wrapStripes"));
  const flatDeclaration = replaceOnce(steelDeclaration, "let etchedSteel", "let flatSteel");
  const flatSteel = replaceOnce(flatDeclaration, "\n    .normalMap(grain.toNormal(height = 0.08mm))", "");
  const withFlatSteel = replaceOnce(etched, steelDeclaration, steelDeclaration + flatSteel);
  const normal = {};
  for (const [part, fixture] of [
    ["blade", "endScale = 0.15).material(etchedSteel)"],
    ["collar", ".move(z = -6mm)\n        .material(etchedSteel)"],
  ]) {
    const control = replaceOnce(withFlatSteel, fixture, fixture.replace("etchedSteel", "flatSteel"));
    normal[part] = await compareSource(`surface-flat-${part}`, control, firstLight.saveAs, firstLight.regions);
  }
  gate("surface-normal-noise", normal, changedRegion(normal.blade?.regions?.full, 100, 8) &&
    changedRegion(normal.collar?.regions?.full, 10, 8));

  enter("surface-two-light-matcap");
  const secondLight = await compareLight("two", -81,
    "\n    .light(angle = 310deg, tilt = 55deg, intensity = 0.4, color = #A3CFFF, width = 25deg)");
  const lights = [firstLight, secondLight].map(({ light, comparison }) => ({ light, comparison }));
  gate("surface-two-light-matcap", lights, lights.every(({ comparison }) => {
    const region = comparison?.regions?.full;
    return changedRegion(region, 20, 8) && region.channelDelta.every(delta => delta < 0);
  }));

  enter("basic-lighting-emission");
  await dropPreviewSource(page, "fixed-blade.scriptsaber", fixedBlade);
  await reset.click();
  await settlePreview(page);
  const lit = await previewFrame(page, { saveAs: "surface-fixed-lit" });
  const full = { full: [0, 0, lit.width, lit.height] };
  const unit = await compareSource("basic-unit-emission", replaceOnce(fixedBlade, ".emission(1.5)", ".emission(1)"),
    "surface-fixed-lit", full);
  const zero = await compareSource("basic-zero-emission", replaceOnce(fixedBlade, ".emission(1.5)", ".emission(0)"),
    "surface-fixed-lit", full);
  const unitRegion = unit?.regions?.full;
  const zeroRegion = zero?.regions?.full;
  gate("basic-lighting-emission", { unit, zero },
    changedRegion(unitRegion, 250, 8) && unitRegion.channelDelta[1] < 0 &&
    changedRegion(zeroRegion, 250, 8) && zeroRegion.blackForeground === zeroRegion.foreground &&
    zeroRegion.referenceBlackForeground === 0);
  await openEtched();
}
