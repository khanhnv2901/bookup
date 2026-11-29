#!/usr/bin/env node
// In ghi chú phát hành của một phiên bản từ CHANGELOG.md (dạng Keep a Changelog, tiếng Việt).
//   node scripts/changelog-notes.mjs 0.1.0 > notes.md
// Nếu chưa có mục riêng cho phiên bản (kể cả bản beta), dùng mục "Chưa phát hành".
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const version = (process.argv[2] || "").replace(/^v/, "");
const text = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "..", "CHANGELOG.md"), "utf8");
const sections = text.split(/^## /m).slice(1);
const base = version.replace(/-.*$/, ""); // 0.1.0-beta.1 → 0.1.0
const pick = (name) => sections.find((s) => s.split("\n")[0].trim().startsWith(name));
const found = pick(`[${version}]`) || pick(`[${base}]`) || pick("[Chưa phát hành]");
if (!found) {
  console.log(`BookUp ${version}`);
} else {
  console.log(found.split("\n").slice(1).join("\n").trim());
}
