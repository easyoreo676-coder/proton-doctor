// Renders the real interface from ui/ against the demo backend in demo.js and
// saves the README screenshots to docs/screenshots/.
//
//   npm install --no-save playwright   (if it is not installed already)
//   node tools/screenshots/capture.mjs
import { createRequire } from "node:module";
import { readFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const out = join(root, "docs", "screenshots");
mkdirSync(out, { recursive: true });

const fixtures = `window.PD_FIXTURES = { log: ${readFileSync(join(here, "log-report.json"), "utf8")}, frame: ${readFileSync(join(here, "frame-report.json"), "utf8")} };`;
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 820 }, deviceScaleFactor: Number(process.env.SCALE ?? 2), colorScheme: "dark" });
await page.addInitScript({ content: fixtures + readFileSync(join(here, "demo.js"), "utf8") });
await page.goto(pathToFileURL(join(root, "ui", "index.html")).href);
await page.waitForSelector(".findings");
await page.waitForTimeout(1200);

const shot = async name => {
  await page.waitForTimeout(500);
  await page.screenshot({ path: join(out, `${name}.png`) });
  console.log(`saved ${name}.png`);
};
const go = async view => { await page.click(`#nav [data-view="${view}"]`); await page.waitForTimeout(300); };

await shot("overview");

await go("games");

await page.click('.tile[data-app="2350010"]');
await page.waitForSelector(".verdict");
await page.evaluate(() => { const m = document.querySelector("#main"); m.scrollTop = document.querySelector(".page h1").getBoundingClientRect().top + m.scrollTop - 76; });
await shot("diagnosis");

await page.click('.tool[data-kind="prefix-reset"]', { noWaitAfter: true });
await page.waitForSelector("#modal:not([hidden]) .change");
await shot("repair");
await page.keyboard.press("Escape");

await go("perf");
await page.waitForTimeout(5000);
await shot("performance");
await page.click('[data-act="frame-open"]');
await page.waitForSelector(".frame");
await page.evaluate(() => document.querySelector(".frame").scrollIntoView({ block: "start" }));
await shot("frametimes");

await go("logs");
await page.click('[data-act="log-open"]');
await page.waitForSelector(".chips");
await shot("log-analyzer");

await go("system");
await shot("system");

await browser.close();
