import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const system = {
  cargo(args, cwd) {
    const stdio = args[0] === "metadata" ? ["ignore", "pipe", "inherit"] : "inherit";
    return execFileSync("cargo", args, { cwd, stdio, encoding: "utf8" });
  },
  isBinary(file) {
    const info = statSync(file, { throwIfNoEntry: false });
    return info?.isFile() && info.size > 0;
  },
  mkdir(dir) {
    mkdirSync(dir, { recursive: true });
  },
  copy: copyFileSync,
};

export function stageHost(root, env = process.env, { cargo, isBinary, mkdir, copy } = system) {
  const target = env.TAURI_ENV_TARGET_TRIPLE || env.CARGO_BUILD_TARGET;
  if (target && !/^[a-zA-Z0-9_-]+$/.test(target)) {
    throw new Error("invalid terminal host target triple");
  }
  const release = env.TAURI_ENV_DEBUG !== "true";
  const metadata = JSON.parse(cargo(["metadata", "--no-deps", "--format-version", "1"], root));
  const args = ["build", "--locked", "-p", "termplex-host", "--bin", "termplex-host"];
  if (release) args.push("--release");
  if (target) args.push("--target", target);
  cargo(args, root);

  const profile = release ? "release" : "debug";
  const binary = path.join(metadata.target_directory, target ?? "", profile, "termplex-host.exe");
  if (!isBinary(binary)) throw new Error(`terminal host binary is missing: ${binary}`);
  const directory = path.join(root, "src-tauri", "host");
  mkdir(directory);
  copy(binary, path.join(directory, "termplex-host.exe"));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  stageHost(fileURLToPath(new URL("../", import.meta.url)));
}
