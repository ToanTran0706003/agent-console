import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export function readVersions(root) {
  const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;
  const manifest = readFileSync(join(root, "src-tauri/Cargo.toml"), "utf8");
  const packageSection = manifest.match(/^\[package\][^\S\r\n]*\r?\n([\s\S]*?)(?=^\[|(?![\s\S]))/m)?.[1];
  const cargo = packageSection?.match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1];
  if (!cargo) throw new Error("Missing version in src-tauri/Cargo.toml [package]");
  const tauri = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8")).version;
  return { pkg, cargo, tauri };
}

export function mismatchMessage({ pkg, cargo, tauri }) {
  return pkg === cargo && cargo === tauri ? null
    : `Version mismatch: package.json ${pkg}, src-tauri/Cargo.toml ${cargo}, tauri.conf.json ${tauri}`;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const message = mismatchMessage(readVersions(resolve(dirname(fileURLToPath(import.meta.url)), "..")));
  if (message) {
    console.error(message);
    process.exitCode = 1;
  }
}
