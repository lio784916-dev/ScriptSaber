import { execFileSync } from "node:child_process";
import { renderDownloads } from "./release-html.mjs";
import { copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../", import.meta.url));
const output = new URL("../../target/web/dist/", import.meta.url);
const cargo = process.env.CARGO || "cargo";
const args = ["build", "--locked", "--release", "-p", "scriptsaber",
  "--target", "wasm32-unknown-unknown", "--target-dir", "target"];
if (process.argv.includes("--offline")) args.push("--offline");
const home = homedir();
const cargoHome = resolve(process.env.CARGO_HOME || resolve(home, ".cargo"));
const flags = process.env.CARGO_ENCODED_RUSTFLAGS?.split("\x1f")
  ?? (process.env.RUSTFLAGS ?? "").split(/\s+/).filter(Boolean);
flags.push(
  "--remap-path-prefix", `${home}=/home`,
  "--remap-path-prefix", `${cargoHome}=/cargo`,
  "--remap-path-prefix", `${resolve(root)}=/scriptsaber`,
);
execFileSync(cargo, args, {
  cwd: root, stdio: "inherit",
  env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.filter(Boolean).join("\x1f") },
});

rmSync(output, { recursive: true, force: true });
mkdirSync(output, { recursive: true });
const manifest = JSON.parse(readFileSync(new URL("releases.json", import.meta.url), "utf8"));
for (const name of ["index.html", "guide.html"]) {
  const template = readFileSync(new URL(name, import.meta.url), "utf8");
  writeFileSync(new URL(name, output), renderDownloads(template, manifest));
}
for (const name of ["releases.json", "style.css"]) {
  copyFileSync(new URL(name, import.meta.url), new URL(name, output));
}
cpSync(new URL("src/", import.meta.url), new URL("src/", output), { recursive: true });
copyFileSync(new URL("../../target/wasm32-unknown-unknown/release/scriptsaber.wasm", import.meta.url),
  new URL("scriptsaber.wasm", output));
copyFileSync(new URL("../../LICENSE", import.meta.url), new URL("LICENSE", output));
copyFileSync(new URL("../../crates/ui/assets/OFL-1.1.txt", import.meta.url), new URL("OFL-1.1.txt", output));
console.log(fileURLToPath(output));
