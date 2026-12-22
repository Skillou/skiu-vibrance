// Version du projet, en un seul endroit.
//   node scripts/version.mjs 0.9.0     écrit la version partout et ouvre sa section du changelog
//   node scripts/version.mjs --check   échoue si les fichiers ne portent pas tous la même version
//   node scripts/version.mjs --notes   affiche les nouveautés de la version actuelle
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);
const file = (path) => fileURLToPath(new URL(path, root));
const read = (path) => readFileSync(file(path), "utf8");
const fail = (message) => {
  console.error(message);
  process.exit(1);
};

const SEMVER = String.raw`\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?`;
/** Chaque motif capture ce qui précède la version, puis la version. */
const TARGETS = [
  ["package.json", new RegExp(`^(  "version": ")(${SEMVER})`, "m")],
  ["package-lock.json", new RegExp(`^(  "version": ")(${SEMVER})`, "m")],
  ["package-lock.json", new RegExp(`("packages": \\{\\s*"": \\{\\s*"name": "skiu-vibrance",\\s*"version": ")(${SEMVER})`)],
  ["src-tauri/tauri.conf.json", new RegExp(`^(  "version": ")(${SEMVER})`, "m")],
  ...["", "crates/skiu-core/", "crates/skiu-win/"].map((d) => [`src-tauri/${d}Cargo.toml`, new RegExp(`^(version = ")(${SEMVER})`, "m")]),
  ...["skiu-core", "skiu-vibrance", "skiu-win"].map((n) => ["src-tauri/Cargo.lock", new RegExp(`(name = "${n}"\\nversion = ")(${SEMVER})`)]),
];

function current() {
  const found = TARGETS.map(([path, re]) => [path, read(path).match(re)?.[2] ?? "introuvable"]);
  if (new Set(found.map(([, v]) => v)).size !== 1) {
    fail(`Versions différentes :\n${found.map(([p, v]) => `  ${v}  ${p}`).join("\n")}`);
  }
  return found[0][1];
}

function notes(version) {
  const section = read("CHANGELOG.md")
    .split(/^## /m)
    .find((s) => s.startsWith(`[${version}]`));
  const body = section?.slice(section.indexOf("\n")).trim();
  if (!body) fail(`Aucune nouveauté pour ${version} dans CHANGELOG.md`);
  return body;
}

const arg = process.argv[2];
if (arg === "--check") {
  console.log(current());
} else if (arg === "--notes") {
  console.log(notes(current()));
} else if (new RegExp(`^${SEMVER}$`).test(arg ?? "")) {
  for (const [path, re] of TARGETS) {
    const text = read(path);
    if (!re.test(text)) fail(`Version introuvable dans ${path}`);
    writeFileSync(file(path), text.replace(re, `$1${arg}`));
  }
  const log = read("CHANGELOG.md");
  if (!log.includes(`## [${arg}]`)) {
    const date = new Date().toISOString().slice(0, 10);
    // Ce qui attendait sous « À venir » devient le contenu de la version.
    writeFileSync(file("CHANGELOG.md"), log.replace("## [À venir]\n", `## [À venir]\n\n## [${arg}] - ${date}\n`));
  }
  console.log(`Version ${current()}. Relis CHANGELOG.md, puis : git commit, git tag v${arg}, git push origin main v${arg}`);
} else {
  fail("Usage : node scripts/version.mjs <x.y.z> | --check | --notes");
}
