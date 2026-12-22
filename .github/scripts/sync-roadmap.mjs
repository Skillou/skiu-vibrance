// Crée sur GitHub les étiquettes, jalons et tâches de .github/roadmap.json qui n'existent pas encore.
// Une fois créée, une tâche se gère dans GitHub : seule une taille manquante lui est ajoutée.
import { readFileSync } from "node:fs";

const { GITHUB_TOKEN: token, GITHUB_REPOSITORY: repo, GITHUB_API_URL: base = "https://api.github.com" } = process.env;
const dry = process.argv.includes("--dry-run");
const roadmap = JSON.parse(readFileSync(new URL("../roadmap.json", import.meta.url), "utf8"));

/** Préfixe des étiquettes de taille (petite, moyenne, grande). */
const SIZE = "taille : ";

// Vérifie le fichier avant de créer quoi que ce soit.
const names = new Set(roadmap.labels.map((l) => l.name));
const ids = new Set();
for (const m of roadmap.milestones) {
  for (const t of m.tasks) {
    if (!t.id || ids.has(t.id)) throw new Error(`Identifiant absent ou en double : ${t.id ?? t.title}`);
    ids.add(t.id);
    for (const l of [...t.labels, t.size]) if (!names.has(l)) throw new Error(`Étiquette inconnue « ${l} » (${t.id})`);
    if (!t.size?.startsWith(SIZE)) throw new Error(`Taille absente : ${t.id}`);
    if (!t.why || !t.done?.length) throw new Error(`Description incomplète : ${t.id}`);
  }
}
if (dry) {
  for (const m of roadmap.milestones) console.log(`${m.title} : ${m.tasks.length} tâches`);
  process.exit(0);
}

async function gh(method, path, body) {
  const res = await fetch(`${base}/repos/${repo}${path}`, {
    method,
    headers: { Authorization: `Bearer ${token}`, Accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28" },
    body: body && JSON.stringify(body),
  });
  if (!res.ok) throw new Error(`${method} ${path} : ${res.status} ${await res.text()}`);
  return res.json();
}

async function all(path) {
  const out = [];
  for (let page = 1; ; page++) {
    const part = await gh("GET", `${path}${path.includes("?") ? "&" : "?"}per_page=100&page=${page}`);
    out.push(...part);
    if (part.length < 100) return out;
  }
}

const labels = new Set((await all("/labels")).map((l) => l.name.toLowerCase()));
for (const l of roadmap.labels) if (!labels.has(l.name.toLowerCase())) await gh("POST", "/labels", l);

const milestones = new Map((await all("/milestones?state=all")).map((m) => [m.title, m.number]));
// Chaque tâche créée porte son identifiant en commentaire : la renommer ne la duplique pas.
const known = new Map((await all("/issues?state=all")).map((i) => [i.body?.match(/<!-- roadmap:(\S+) -->/)?.[1], i]));
// GitHub limite les écritures trop rapprochées.
const pause = () => new Promise((r) => setTimeout(r, 1000));

for (const m of roadmap.milestones) {
  if (!milestones.has(m.title)) {
    const { number } = await gh("POST", "/milestones", { title: m.title, description: m.description });
    milestones.set(m.title, number);
  }
  for (const t of m.tasks) {
    const existing = known.get(t.id);
    if (existing) {
      if (existing.state === "open" && !existing.labels.some((l) => l.name.startsWith(SIZE))) {
        await gh("POST", `/issues/${existing.number}/labels`, { labels: [t.size] });
        await pause();
      }
      continue;
    }
    const body = `${t.why}\n\n### Terminé quand\n${t.done.map((d) => `- [ ] ${d}`).join("\n")}\n\n<!-- roadmap:${t.id} -->`;
    const issue = await gh("POST", "/issues", { title: t.title, body, labels: [...t.labels, t.size], milestone: milestones.get(m.title) });
    console.log(`#${issue.number} ${t.title}`);
    await pause();
  }
}
