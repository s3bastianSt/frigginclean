import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
const read = (f) => fs.readFileSync(f, "utf8").replace(/\r/g, "").trim();
const pkg = JSON.parse(read("package.json"));
const lock = JSON.parse(read("package-lock.json")).packages;
const cargo = JSON.parse(
  execFileSync(
    "cargo",
    [
      "metadata",
      "--locked",
      "--format-version",
      "1",
      "--manifest-path",
      "src-tauri/Cargo.toml",
      "--filter-platform",
      "x86_64-pc-windows-msvc",
      "--features",
      "tauri/custom-protocol",
    ],
    { maxBuffer: 32e6 },
  ),
);
const texts = new Map(),
  index = [],
  sources = [];
const mpl = cargo.packages.find((p) => p.name === "option-ext");
function add(p, dir, type) {
  const id = type + " / " + p.name + " " + p.version;
  if (!p.license || /\b(?:AGPL|GPL|LGPL|SSPL)-/.test(p.license))
    throw Error("Review license: " + id);
  const files = fs
    .readdirSync(dir, { withFileTypes: true })
    .filter(
      (f) =>
        f.isFile() && /^(licen[cs]e|copying|notice|copyright)/i.test(f.name),
    )
    .map((f) => path.join(dir, f.name));
  if (p.name === "alloc-stdlib" && p.version === "0.3.0")
    files.push("alloc-stdlib-license.txt");
  if (/^webview2-com(-sys|-macros)?$/.test(p.name))
    files.push("webview2-license.txt");
  if (p.license.includes("MPL-2.0")) {
    sources.push(
      id +
        " — MPL-2.0\nhttps://static.crates.io/crates/" +
        p.name +
        "/" +
        p.name +
        "-" +
        p.version +
        ".crate",
    );
    if (!files.length)
      files.push(path.join(path.dirname(mpl.manifest_path), "LICENSE.txt"));
  }
  if (!files.length) throw Error("No license file: " + id);
  const refs = files.sort().map((file) => {
    const t = read(file);
    if (!t || t.includes("\uFFFD")) throw Error(file);
    if (!texts.has(t)) texts.set(t, texts.size + 1);
    return "#" + texts.get(t);
  });
  index.push(id + " • " + p.license + " • " + refs.join(", "));
}
for (const p of cargo.packages)
  if (p.source) add(p, path.dirname(p.manifest_path), "Rust");
for (const [name, info] of Object.entries(lock)) {
  if (!name || (info.optional && !fs.existsSync(name))) continue;
  const p = JSON.parse(read(name + "/package.json"));
  if (p.version !== info.version) throw Error("Run npm ci: " + name);
  const parent = p.name.startsWith("@esbuild/")
    ? "node_modules/esbuild"
    : p.name.startsWith("@tauri-apps/cli-win32-")
      ? "node_modules/@tauri-apps/cli"
      : name;
  if (JSON.parse(read(parent + "/package.json")).version !== p.version)
    throw Error(name);
  add(p, parent, "npm");
}
const output = [
  "FrigginClean " + pkg.version,
  read("LICENSE"),
  "Third-party notices\nIncludes development tools and build dependencies. Numbers refer to the license texts below.",
  "MPL-2.0 source code\nThe following components are governed by the Mozilla Public License 2.0. Copy the URLs to download the corresponding source archives. Extract with tar -xzf. The license is reproduced below and at https://mozilla.org/MPL/2.0/.",
  ...sources,
  index.sort().join("\n"),
  ...[...texts].map(([t, i]) => "#" + i + "\n" + t),
];
fs.writeFileSync("THIRD_PARTY_NOTICES.txt", output.join("\n\n") + "\n");
console.log(
  index.length,
  "packages,",
  texts.size,
  "texts,",
  sources.length,
  "MPL archives",
);
