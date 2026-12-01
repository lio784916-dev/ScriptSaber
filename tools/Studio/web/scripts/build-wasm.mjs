import { spawnSync } from "node:child_process";
import { copyFile, mkdir } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const studio = fileURLToPath(new URL("../../", import.meta.url));
const generated = fileURLToPath(new URL("../generated/", import.meta.url));
const target = "wasm32-unknown-unknown";
const targetDir = fileURLToPath(new URL("../../../../target/wasm/", import.meta.url));
const env = { ...process.env };
if (env.CARGO_ENCODED_RUSTFLAGS !== undefined) {
  env.CARGO_ENCODED_RUSTFLAGS = [env.CARGO_ENCODED_RUSTFLAGS, "-Dwarnings"].filter(Boolean).join("\x1f");
} else {
  env.RUSTFLAGS = [env.RUSTFLAGS, "-Dwarnings"].filter(Boolean).join(" ");
}

const build = spawnSync("cargo", [
  "build", "--locked", "--release", "-p", "studio-wasm", "--target", target, "--target-dir", targetDir,
], { cwd: studio, env, stdio: "inherit" });
if (build.error) throw build.error;
if (build.status !== 0) process.exit(build.status ?? 1);

const filename = "studio_wasm.wasm";
await mkdir(generated, { recursive: true });
await copyFile(join(targetDir, target, "release", filename), join(generated, filename));
