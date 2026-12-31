import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import path from "node:path";

const SNAPSHOT_PATH =
  process.argv[2] ?? "src-tauri/resources/market/skills-index.json";
const OUTPUT_PATH = process.argv[3] ?? "artifacts/market-zh.json";
const BASE_URL = (process.env.MAGPIE_BASE_URL ?? "http://127.0.0.1:3425/v1").replace(
  /\/+$/,
  "",
);
const MODEL = process.env.MAGPIE_MODEL ?? "opencode-zen/mimo-v2.6-flash-free";
const BATCH_SIZE = Number(process.env.MARKET_TRANSLATE_BATCH ?? 12);
const CONCURRENCY = Number(process.env.MARKET_TRANSLATE_CONCURRENCY ?? 3);

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function sanitizeChinese(value) {
  return String(value ?? "")
    .replace(/\p{Extended_Pictographic}/gu, "")
    .replace(/[\u200d\ufe0f]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

function isAcceptable(value) {
  return (
    value.length >= 8 &&
    value.length <= 220 &&
    !/方向的 Agent 技能仓库|^Agent 技能仓库。?$|^这是一个.*仓库。?$/.test(value)
  );
}

function parseArray(content) {
  const text = String(content ?? "")
    .trim()
    .replace(/^```(?:json)?\s*/i, "")
    .replace(/\s*```$/i, "");
  const start = text.indexOf("[");
  const end = text.lastIndexOf("]");
  if (start < 0 || end <= start) throw new Error("response did not contain a JSON array");
  const parsed = JSON.parse(text.slice(start, end + 1));
  if (!Array.isArray(parsed)) throw new Error("response JSON was not an array");
  return parsed;
}

function responseText(payload) {
  const content = payload?.choices?.[0]?.message?.content;
  if (typeof content === "string") return content;
  if (Array.isArray(content)) {
    return content
      .map((part) => (typeof part === "string" ? part : part?.text ?? ""))
      .join("");
  }
  return "";
}

async function translateBatch(batch) {
  const input = batch.map((item) => ({
    id: item.repo,
    description: String(item.descriptionEn ?? "").slice(0, 520),
  }));
  const prompt = [
    "把下面每个 GitHub 项目的英文简介翻译成简洁、准确、自然的中文。",
    "每项用一句话说明具体作用和适用场景，长度 15 到 90 个汉字。",
    "不要保留 emoji，不要使用“方向的 Agent 技能仓库”这类空泛说明。",
    "只输出 JSON 数组，格式 [{\"id\":\"repo\",\"zh\":\"中文\"}]，不要 Markdown。",
    JSON.stringify(input),
  ].join("\n");
  const response = await fetch(`${BASE_URL}/chat/completions`, {
    method: "POST",
    headers: { "Content-Type": "application/json; charset=utf-8" },
    body: JSON.stringify({
      model: MODEL,
      temperature: 0.2,
      max_tokens: 2200,
      messages: [
        {
          role: "system",
          content: "你只输出严格可解析的 JSON 数组，不解释，不使用代码块。",
        },
        { role: "user", content: prompt },
      ],
    }),
    signal: AbortSignal.timeout(120_000),
  });
  if (!response.ok) {
    throw new Error(`Magpie HTTP ${response.status}: ${(await response.text()).slice(0, 200)}`);
  }
  const payload = await response.json();
  const items = parseArray(responseText(payload));
  const map = new Map();
  for (const entry of items) {
    if (typeof entry?.id !== "string") continue;
    const zh = sanitizeChinese(entry.zh);
    if (isAcceptable(zh)) map.set(entry.id, zh);
  }
  return map;
}

async function translateWithRetry(batch, attemptLimit = 4) {
  let lastError;
  for (let attempt = 1; attempt <= attemptLimit; attempt += 1) {
    try {
      const map = await translateBatch(batch);
      if (map.size > 0) return map;
      lastError = new Error("model returned no usable translations");
    } catch (error) {
      lastError = error;
      console.warn(`batch retry ${attempt}/${attemptLimit}: ${error.message}`);
      await sleep(1500 * attempt);
    }
  }
  console.warn(`batch failed after retries: ${lastError?.message ?? "unknown error"}`);
  return new Map();
}

async function writeAtomic(target, value) {
  await mkdir(path.dirname(target), { recursive: true });
  const temp = `${target}.tmp`;
  await writeFile(temp, `${JSON.stringify(value, null, 2)}\n`, "utf8");
  await rename(temp, target);
}

async function main() {
  const snapshot = JSON.parse(await readFile(SNAPSHOT_PATH, "utf8"));
  let translations = {};
  try {
    translations = JSON.parse(await readFile(OUTPUT_PATH, "utf8"));
  } catch (error) {
    if (error?.code !== "ENOENT") throw error;
  }

  const pending = (snapshot.items ?? []).filter(
    (item) =>
      !item.curated &&
      typeof item.repo === "string" &&
      !Object.hasOwn(translations, item.repo),
  );
  console.log(
    `snapshot=${snapshot.items?.length ?? 0} cached=${Object.keys(translations).length} pending=${pending.length}`,
  );

  let cursor = 0;
  let completed = 0;
  let saveChain = Promise.resolve();
  const queueSave = () => {
    saveChain = saveChain
      .then(() => writeAtomic(OUTPUT_PATH, translations))
      .catch((error) => console.warn(`save failed: ${error.message}`));
    return saveChain;
  };

  async function worker() {
    while (true) {
      const start = cursor;
      cursor += BATCH_SIZE;
      if (start >= pending.length) return;
      const batch = pending.slice(start, start + BATCH_SIZE);
      const translated = await translateWithRetry(batch);
      for (const [repo, zh] of translated) translations[repo] = zh;
      completed += batch.length;
      console.log(
        `processed ${Math.min(completed, pending.length)}/${pending.length} translated=${Object.keys(translations).length}`,
      );
      await queueSave();
    }
  }

  await Promise.all(
    Array.from({ length: Math.max(1, Math.min(CONCURRENCY, 6)) }, () => worker()),
  );
  await queueSave();
  console.log(`done translated=${Object.keys(translations).length} output=${OUTPUT_PATH}`);
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
