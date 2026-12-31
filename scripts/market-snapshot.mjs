import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const OUT_DIR = process.argv[2] ?? "artifacts/market-raw";
const token = process.env.GITHUB_TOKEN ?? process.env.CODECAULDRON_GITHUB_TOKEN ?? "";
const PER_PAGE = 100;

const QUERIES = [
  ["topic:agent-skills", 1],
  ["topic:agent-skills", 2],
  ["topic:claude-skills", 1],
  ["topic:claude-skills", 2],
  ["topic:codex-skills", 1],
  ["topic:claude-code-skills", 1],
  ["topic:cursor-rules", 1],
  ["topic:claude-code-plugin", 1],
  ["topic:agentic-skills", 1],
  ["skill marketplace agent in:name,description", 1],
  ["claude skills in:name,description", 1],
  ["topic:design-skills", 1],
  ["frontend design skill in:name,description", 1],
  ["ui ux skill in:name,description", 1],
  ["image generation skill in:name,description", 1],
  ["topic:ai-image-prompts", 1],
  ["video generation skill in:name,description", 1],
  ["marketing skill in:name,description", 1],
  ["seo copywriting skill in:name,description", 1],
  ["scientific research skill in:name,description", 1],
  ["obsidian notes skill in:name,description", 1],
  ["productivity skill in:name,description", 1],
  ["power bi sql data analysis skill in:name,description", 1],
  ["security audit compliance skill in:name,description", 1],
  ["code review testing skill in:name,description", 1],
  ["documentation devops skill in:name,description", 1],
  ["android react python skill in:name,description", 1],
  ["topic:awesome-claude-skills", 1],
  ["skill in:name topic:claude-code", 1],
];

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function slug(index, query, page) {
  const cleaned = query.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 48);
  return `${String(index + 1).padStart(2, "0")}-${cleaned}-p${page}.json`;
}

async function main() {
  await mkdir(OUT_DIR, { recursive: true });
  const manifest = QUERIES.map(([query, page], index) => ({
    file: slug(index, query, page),
    query,
    page,
  }));
  await writeFile(path.join(OUT_DIR, "manifest.json"), JSON.stringify(manifest, null, 2));

  for (let index = 0; index < manifest.length; index += 1) {
    const entry = manifest[index];
    const target = path.join(OUT_DIR, entry.file);
    const url = new URL("https://api.github.com/search/repositories");
    url.searchParams.set("q", entry.query);
    url.searchParams.set("sort", "stars");
    url.searchParams.set("order", "desc");
    url.searchParams.set("per_page", String(PER_PAGE));
    if (entry.page > 1) url.searchParams.set("page", String(entry.page));

    for (let attempt = 1; attempt <= 5; attempt += 1) {
      const started = Date.now();
      const headers = {
        Accept: "application/vnd.github+json",
        "User-Agent": "CodeCauldron-indexer",
        "X-GitHub-Api-Version": "2022-11-28",
      };
      if (token) headers.Authorization = `Bearer ${token}`;
      let response;
      try {
        response = await fetch(url, { headers, signal: AbortSignal.timeout(60000) });
      } catch (error) {
        console.warn(`[${index + 1}/${manifest.length}] network error ${entry.query}: ${error.message}; retry`);
        await sleep(8000);
        continue;
      }
      const remaining = Number(response.headers.get("x-ratelimit-remaining") ?? "1");
      const reset = Number(response.headers.get("x-ratelimit-reset") ?? "0");
      if (response.ok) {
        const text = await response.text();
        await writeFile(target, text);
        let count = 0;
        try {
          count = JSON.parse(text).items?.length ?? 0;
        } catch {}
        console.log(
          `[${index + 1}/${manifest.length}] ${entry.query} p${entry.page} -> ${count} items, ${Math.round((Date.now() - started) / 100) / 10}s, remaining=${remaining}`,
        );
        if (remaining <= 1 && index < manifest.length - 1) {
          const waitMs = reset > 0 ? Math.max(2000, reset * 1000 - Date.now() + 2000) : 62000;
          console.log(`rate limit reached; sleeping ${Math.ceil(waitMs / 1000)}s`);
          await sleep(Math.min(waitMs, 90000));
        }
        break;
      }
      const body = await response.text();
      const waitMs = reset > 0 ? Math.max(3000, reset * 1000 - Date.now() + 2000) : 62000;
      console.warn(
        `[${index + 1}/${manifest.length}] HTTP ${response.status} for ${entry.query}: ${body.slice(0, 160).replace(/\s+/g, " ")}`,
      );
      if ((response.status === 403 || response.status === 429 || response.status >= 500) && attempt < 5) {
        await sleep(Math.min(waitMs, 90000));
        continue;
      }
      if (response.status === 422) {
        await writeFile(target, JSON.stringify({ items: [], total_count: 0, note: "unprocessable query" }));
        break;
      }
      break;
    }
  }
  console.log("done");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
