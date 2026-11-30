#!/usr/bin/env node
// Đồng bộ phiên bản: nguồn duy nhất là `[workspace.package] version` trong Cargo.toml (DISTRIBUTION §8.4).
//
//   node scripts/sync-version.mjs            ghi version sang src-tauri/tauri.conf.json
//   node scripts/sync-version.mjs --check    chỉ kiểm tra, thoát mã 1 nếu lệch (dùng trong CI)
//   node scripts/sync-version.mjs --tag v0.2.0   kiểm tra tag khớp version (dùng trong release.yml của bookup-release)
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const cargoPath = join(root, "Cargo.toml");
const confPath = join(root, "src-tauri", "tauri.conf.json");

const cargo = readFileSync(cargoPath, "utf8");
const section = cargo.match(/\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/);
const version = section && section[1].match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1];
if (!version) {
  console.error("Không đọc được [workspace.package] version trong Cargo.toml");
  process.exit(2);
}

const args = process.argv.slice(2);
const tagIdx = args.indexOf("--tag");
if (tagIdx >= 0) {
  const tag = (args[tagIdx + 1] || "").replace(/^refs\/tags\//, "");
  if (tag !== `v${version}` && !tag.startsWith(`v${version}-`)) {
    console.error(`Tag "${tag}" không khớp version trong Cargo.toml ("v${version}" hoặc "v${version}-beta.N"). Sửa [workspace.package] version rồi gắn lại tag.`);
    process.exit(1);
  }
}

const conf = readFileSync(confPath, "utf8");
const current = conf.match(/"version"\s*:\s*"([^"]+)"/)?.[1];
if (current === version) {
  console.log(`tauri.conf.json đã ở phiên bản ${version}`);
  process.exit(0);
}
if (args.includes("--check") || tagIdx >= 0) {
  console.error(`tauri.conf.json (${current}) lệch Cargo.toml (${version}). Chạy: node scripts/sync-version.mjs`);
  process.exit(1);
}
writeFileSync(confPath, conf.replace(/("version"\s*:\s*")[^"]+(")/, `$1${version}$2`));
console.log(`Đã đồng bộ tauri.conf.json: ${current} → ${version}`);
