import { execFileSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const sphereView = "view front size 512 mode 3d focus blade.ball isolate";
const color = ".texture(texture.noise(scale = 15mm, seed = 7).range(0.3, 1.0))";
const bump = ".normalMap(texture.noise(scale = 15mm, seed = 7).toNormal(height = 3mm))";
export const spheres = [
  ...[0, 1].flatMap(metallic => [0.2, 0.5, 0.8].map(roughness =>
    [`metal-${metallic}-rough-${roughness}`, `.metallic(${metallic}).roughness(${roughness})`])),
  ["unlit", ".unlit()"], ["unlit-grain", ".unlit()" + color],
  ["lit-grain", color], ["lit-bump", bump], ["shared-noise", color + bump],
].map(([name, finish]) => ({
  name,
  source: `let finish = material().color(#6AAC88)${finish}
blade { let ball = sphere(50mm, segments = 64, rings = 32).material(finish) }
grip {}
trail {}
`,
}));

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const target = fileURLToPath(new URL("../../../target/", import.meta.url));
  const root = await mkdtemp(join(target, "desktop-surfaces-"));
  for (const dir of ["fixtures", "spheres", "folder"]) await mkdir(join(root, dir));
  for (const { name, source } of spheres) {
    const path = join(root, "fixtures", name + ".scriptsaber");
    const report = join(root, "spheres", name + ".json");
    await writeFile(path, source);
    execFileSync(join(target, "desktop", "ScriptSaber.exe"), [
      "batch", "--folder", join(root, "folder"), "--size", "1280", "720", "--json", report,
      "studio", "open", path, "--then", "ai", "capture", ...sphereView.split(" "),
      "--out", join(root, "spheres", name + ".png"),
    ], { windowsHide: true, timeout: 40000 });
    const reply = JSON.parse(await readFile(report, "utf8"));
    if (!reply.ok || reply.results[0].result.diagnostics !== 0) throw new Error(`Check ${report}`);
  }
  console.log(root);
}
