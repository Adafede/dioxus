#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const REPO_ROOT = path.resolve(import.meta.dirname, "..", "..");
const APPS = [
  "index",
  "json-count-rs",
  "mgf-precursor-erro-rs",
  "lipid-selecto-rs",
  "cxsmiles-yoga",
  "smellfish-rs",
];
const RDKIT_URL =
  "https://unpkg.com/@rdkit/rdkit@2026.9.3/dist/RDKit_minimal.js";
const RDKIT_SRI =
  "sha384-A2aVw/9NJmIGkU0hL+6EGZxDfqOTb+jXBHRcms54z2ez3MwsgGng3kaS68KwVNfn";
const OFFLINE = process.env.E2E_OFFLINE === "1";

const MIME_TYPES = new Map([
  [".html", "text/html; charset=utf-8"],
  [".js", "application/javascript; charset=utf-8"],
  [".mjs", "application/javascript; charset=utf-8"],
  [".css", "text/css; charset=utf-8"],
  [".wasm", "application/wasm"],
  [".json", "application/json; charset=utf-8"],
  [".svg", "image/svg+xml"],
  [".txt", "text/plain; charset=utf-8"],
  [".bin", "application/octet-stream"],
  [".png", "image/png"],
  [".ico", "image/x-icon"],
]);

function assert(cond, msg) {
  if (!cond) {
    throw new Error(msg);
  }
}

function findChrome() {
  const candidates = [
    process.env.CHROME_BIN,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "google-chrome",
    "chromium",
    "chromium-browser",
  ].filter(Boolean);

  for (const cand of candidates) {
    if (cand.includes("/")) {
      if (fs.existsSync(cand)) return cand;
      continue;
    }
    try {
      const resolved = execFileSync("which", [cand], {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "ignore"],
      }).trim();
      if (resolved) return resolved;
    } catch {
      // keep searching
    }
  }
  throw new Error(
    "No Chrome/Chromium binary found. Set CHROME_BIN or install Google Chrome.",
  );
}

function verifyBuiltPublicDirs() {
  const dirs = new Map();
  for (const app of APPS) {
    const publicDir = path.join(
      REPO_ROOT,
      "target",
      "dx",
      app,
      "release",
      "web",
      "public",
    );
    if (!fs.existsSync(path.join(publicDir, "index.html"))) {
      throw new Error(
        `Missing built bundle for ${app} at ${publicDir}; run './mk web-build-all' first.`,
      );
    }
    dirs.set(app, publicDir);
  }
  return dirs;
}

function startStaticServer(rootDir) {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const urlPath = (req.url || "/").split("?")[0];
      let rel = decodeURIComponent(urlPath);
      if (rel === "/") rel = "/index.html";
      const filePath = path.resolve(rootDir, `.${rel}`);
      if (!filePath.startsWith(rootDir)) {
        res.writeHead(403).end("Forbidden");
        return;
      }
      const target =
        fs.existsSync(filePath) && fs.statSync(filePath).isFile()
          ? filePath
          : path.join(rootDir, "index.html");
      const ext = path.extname(target).toLowerCase();
      res.writeHead(200, {
        "Content-Type": MIME_TYPES.get(ext) || "application/octet-stream",
        "Cache-Control": "no-store",
        Connection: "close",
      });
      fs.createReadStream(target).pipe(res);
    });
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolve({
        server,
        url: `http://127.0.0.1:${addr.port}`,
      });
    });
  });
}

async function launchChrome(chromeBin) {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "dioxus-e2e-"));
  const args = [
    "--headless=new",
    "--remote-debugging-port=0",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-gpu",
    "--disable-background-networking",
    "--disable-sync",
    `--user-data-dir=${userDataDir}`,
    "about:blank",
  ];
  const proc = spawn(chromeBin, args, {
    stdio: ["ignore", "pipe", "pipe"],
  });

  const wsUrl = await new Promise((resolve, reject) => {
    let stderr = "";
    const timer = setTimeout(() => {
      reject(new Error(`Timed out waiting for Chrome DevTools URL:\n${stderr}`));
    }, 15_000);
    proc.stderr.setEncoding("utf8");
    proc.stderr.on("data", (chunk) => {
      stderr += chunk;
      const match = stderr.match(/DevTools listening on (ws:\/\/[^\s]+)/);
      if (match) {
        clearTimeout(timer);
        resolve(match[1]);
      }
    });
    proc.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`Chrome exited early (${code}):\n${stderr}`));
    });
  });

  return { proc, wsUrl, userDataDir };
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener("message", (event) => {
      const msg = JSON.parse(event.data);
      if (msg.id) {
        const entry = this.pending.get(msg.id);
        if (entry) {
          this.pending.delete(msg.id);
          if (msg.error) {
            entry.reject(
              new Error(
                `CDP ${entry.method}: ${msg.error.message} (${msg.error.code})`,
              ),
            );
          } else {
            entry.resolve(msg.result);
          }
        }
      } else if (msg.method) {
        const handlers = this.listeners.get(msg.method);
        if (handlers) {
          for (const h of handlers) h(msg.params, msg.sessionId);
        }
      }
    });
  }

  static connect(wsUrl) {
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(wsUrl);
      const timer = setTimeout(() => {
        ws.close();
        reject(new Error(`Timed out connecting to CDP ${wsUrl}`));
      }, 10_000);
      ws.addEventListener("open", () => {
        clearTimeout(timer);
        resolve(new CdpClient(ws));
      });
      ws.addEventListener("error", (err) => {
        clearTimeout(timer);
        reject(new Error(`CDP WebSocket error: ${err.message || err}`));
      });
    });
  }

  on(method, handler) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(handler);
  }

  send(method, params = {}, sessionId = undefined) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
      const payload = { id, method, params };
      if (sessionId) payload.sessionId = sessionId;
      this.ws.send(JSON.stringify(payload));
    });
  }

  close() {
    this.ws.close();
  }
}

class PageSession {
  constructor(cdp, sessionId, targetId) {
    this.cdp = cdp;
    this.sessionId = sessionId;
    this.targetId = targetId;
    this.exceptions = [];
    this.consoleErrors = [];
  }

  send(method, params = {}) {
    return this.cdp.send(method, params, this.sessionId);
  }

  async eval(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res.exceptionDetails) {
      const text =
        res.exceptionDetails.exception?.description ||
        res.exceptionDetails.text ||
        "evaluation exception";
      throw new Error(`JS error: ${text}`);
    }
    return res.result?.value;
  }

  async waitFor(expression, label, timeoutMs = 15_000) {
    const start = Date.now();
    while (Date.now() - start < timeoutMs) {
      const value = await this.eval(expression);
      if (value) return value;
      await new Promise((r) => setTimeout(r, 80));
    }
    throw new Error(`Timed out waiting for ${label} (${timeoutMs}ms)`);
  }

  async navigate(url) {
    this.exceptions.length = 0;
    this.consoleErrors.length = 0;
    await this.send("Page.navigate", { url });
    await this.waitFor(
      `document.readyState === "complete" && Boolean(document.querySelector("#main-content"))`,
      `#main-content on ${url}`,
      20_000,
    );
    await this.waitFor(
      `Boolean(document.querySelector('script[type="application/ld+json"]') && document.querySelector('meta[property="og:title"]'))`,
      `DocumentHead metadata on ${url}`,
      10_000,
    );
  }

  async close() {
    await Promise.race([
      this.cdp
        .send("Target.closeTarget", { targetId: this.targetId })
        .catch(() => {}),
      new Promise((r) => setTimeout(r, 2_000)),
    ]);
  }
}

async function openTab(cdp) {
  const { targetId } = await cdp.send("Target.createTarget", {
    url: "about:blank",
  });
  const { sessionId } = await cdp.send("Target.attachToTarget", {
    targetId,
    flatten: true,
  });
  const page = new PageSession(cdp, sessionId, targetId);
  cdp.on("Runtime.exceptionThrown", (params, sid) => {
    if (sid !== sessionId) return;
    const desc =
      params.exceptionDetails?.exception?.description ||
      params.exceptionDetails?.text ||
      "uncaught exception";
    page.exceptions.push(desc);
  });
  cdp.on("Runtime.consoleAPICalled", (params, sid) => {
    if (sid !== sessionId || params.type !== "error") return;
    const msg = (params.args || [])
      .map((a) => a.value ?? a.description ?? "")
      .join(" ");
    page.consoleErrors.push(msg);
  });
  await page.send("Page.enable");
  await page.send("Runtime.enable");
  await page.send("DOM.enable");
  return page;
}

function assertCommonA11yAndHead(meta, app) {
  assert(meta.hasSkipLink, `${app}: missing skip link a[href="#main-content"]`);
  assert(meta.hasMainLandmark, `${app}: missing #main-content landmark`);
  assert(meta.title.length > 0, `${app}: empty document.title`);
  assert(meta.lang === "en", `${app}: expected lang="en", got ${meta.lang}`);
  assert(meta.hasJsonLd, `${app}: missing BioSchemas JSON-LD <script>`);
  assert(meta.hasOgTitle, `${app}: missing og:title meta tag`);
}

function filterAllowedOfflineErrors(app, errors) {
  if (!OFFLINE) return errors;
  return errors.filter(
    (msg) =>
      !(app === "smellfish-rs" && msg.includes("RDKit_minimal.js")) &&
      !msg.includes("simpleanalyticscdn.com") &&
      !msg.includes("simpleanalyticsbadges.com"),
  );
}

async function readCommonMetadata(page) {
  return page.eval(`(() => ({
    hasSkipLink: Boolean(document.querySelector('a[href="#main-content"]')),
    hasMainLandmark: Boolean(document.querySelector('main#main-content, #main-content')),
    title: document.title || "",
    lang: document.documentElement.lang || "",
    hasJsonLd: Boolean(document.querySelector('script[type="application/ld+json"]')),
    hasOgTitle: Boolean(document.querySelector('meta[property="og:title"]')),
  }))()`);
}

async function verifyIndex(page) {
  const linkCount = await page.eval(
    `document.querySelectorAll('#main-content a[href]').length`,
  );
  assert(linkCount >= 5, `index: expected >= 5 app links, got ${linkCount}`);
}

async function verifyCxsmiles(page) {
  await page.eval(`(() => {
    const btn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('biphenyl'));
    if (!btn) throw new Error('missing biphenyl example button');
    btn.click();
  })()`);
  await page.waitFor(
    `document.querySelector('#smiles-input')?.value.includes('Clc1ccccc1')`,
    "example SMILES populated",
  );
  await page.eval(`(() => {
    const gen = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Generate');
    if (!gen || gen.disabled) throw new Error('Generate button unavailable');
    gen.click();
  })()`);
  await page.waitFor(
    `document.body.innerText.includes('Generated CX-SMILES') && document.body.innerText.includes('|m:')`,
    "Generated CX-SMILES output",
  );
  await page.eval(`(() => {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText: async () => {} },
    });
    const copyBtn = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Copy');
    if (!copyBtn) throw new Error('Copy button missing');
    copyBtn.click();
  })()`);
  await page.waitFor(
    `[...document.querySelectorAll('button')].some(b => b.textContent.trim() === 'Copied!')`,
    "Copy button transitioning to Copied!",
  );
}

async function verifyLipidSelecto(page) {
  await page.eval(`(() => {
    const btn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('Load Example SMILES'));
    if (!btn) throw new Error('Load Example SMILES button missing');
    btn.click();
  })()`);
  await page.waitFor(
    `document.body.innerText.includes('items matching filters')`,
    "lipid-selecto-rs results summary",
    20_000,
  );
  const initialCount = await page.eval(`(() => {
    const m = document.body.innerText.match(/(\\d+)\\s+items matching filters/);
    return m ? Number(m[1]) : -1;
  })()`);
  assert(
    initialCount > 0,
    `lipid-selecto-rs: expected >0 matching items, got ${initialCount}`,
  );

  await page.eval(`(() => {
    const lbl = [...document.querySelectorAll('label')].find(l => l.textContent.includes('Select All'));
    const cb = lbl?.querySelector('input[type="checkbox"]');
    if (!cb) throw new Error('Select All checkbox missing');
    cb.click();
  })()`);
  await page.waitFor(
    `(() => {
      const m = document.body.innerText.match(/(\\d+)\\s+items matching filters/);
      return m && Number(m[1]) === 0;
    })()`,
    "count dropping to 0 after unchecking Select All",
  );

  await page.eval(`(() => {
    const lbl = [...document.querySelectorAll('label')].find(l => l.textContent.includes('Select All'));
    lbl?.querySelector('input[type="checkbox"]')?.click();
  })()`);
  await page.waitFor(
    `(() => {
      const m = document.body.innerText.match(/(\\d+)\\s+items matching filters/);
      return m && Number(m[1]) === ${initialCount};
    })()`,
    "count restoring after re-checking Select All",
  );
}

async function verifyJsonCount(page, tmpDir) {
  const samplePath = path.join(tmpDir, "sample.json");
  fs.writeFileSync(
    samplePath,
    JSON.stringify([
      { a: 1, b: "", c: null },
      { a: 2, b: "ok" },
    ]),
  );
  const { root } = await page.send("DOM.getDocument", { depth: -1 });
  const { nodeId } = await page.send("DOM.querySelector", {
    nodeId: root.nodeId,
    selector: 'input[type="file"]',
  });
  assert(nodeId > 0, "json-count-rs: missing file input");
  await page.send("DOM.setFileInputFiles", {
    nodeId,
    files: [samplePath],
  });
  await page.waitFor(
    `Boolean(document.querySelector('#results-heading'))`,
    "json-count-rs results table",
  );
  const rows = await page.eval(`(() => {
    const out = {};
    for (const tr of document.querySelectorAll('tbody tr')) {
      const cells = [...tr.querySelectorAll('td')].map(td => td.textContent.trim());
      if (cells.length === 2) out[cells[0]] = Number(cells[1]);
    }
    return out;
  })()`);
  assert(
    rows.a === 2 && rows.b === 1 && rows.c === 0,
    `json-count-rs: unexpected counts ${JSON.stringify(rows)}`,
  );
}

async function verifyMgfPrecursor(page) {
  await page.eval(`(() => {
    const btn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('Load example MGF'));
    if (!btn) throw new Error('Load example MGF button missing');
    btn.click();
  })()`);
  await page.waitFor(
    `document.body.innerText.includes('Summary') && document.body.innerText.includes('Processed')`,
    "mgf-precursor-erro-rs summary",
    20_000,
  );
  await page.waitFor(
    `document.body.innerText.includes('MS2 fragment recalibration') && document.body.innerText.includes('Precursor recalibration estimate') && (document.body.innerText.includes('Fitted fragment error:') || document.body.innerText.includes('Too few annotated fragments')) && document.querySelectorAll('svg').length >= 4`,
    "mgf-precursor-erro-rs fragment recalibration panel and SVG charts",
    20_000,
  );
  const mgfState = await page.eval(`(() => ({
    hasFit: document.body.innerText.includes('Fitted fragment error:'),
    hasDownload: [...document.querySelectorAll('button')].some(b => b.textContent.includes('Download recalibrated MGF')),
    hasRetentionNotice: document.body.innerText.includes('Recalibrated MGF export is disabled for files larger than 64 MiB'),
    svgCount: document.querySelectorAll('svg').length,
  }))()`);
  assert(
    !mgfState.hasFit || mgfState.hasDownload || mgfState.hasRetentionNotice,
    "mgf-precursor-erro-rs: fitted fragment error shown without Download recalibrated MGF button or retention-cap notice",
  );
  assert(
    mgfState.svgCount >= 4,
    `mgf-precursor-erro-rs: expected >=4 SVG charts, got ${mgfState.svgCount}`,
  );
}

async function verifySmellfish(page) {
  const headCheck = await page.eval(`(() => {
    const script = [...document.querySelectorAll('head script')].find(s => s.src.includes('@rdkit/rdkit@'));
    return {
      src: script?.getAttribute('src') || '',
      integrity: script?.getAttribute('integrity') || '',
    };
  })()`);
  assert(
    headCheck.src === RDKIT_URL,
    `smellfish-rs: unexpected RDKit script src ${headCheck.src}`,
  );
  assert(
    headCheck.integrity === RDKIT_SRI,
    `smellfish-rs: unexpected RDKit SRI ${headCheck.integrity}`,
  );

  const legacyMotifsType = await page.eval(`typeof window.__SMELLFISH_MOTIFS`);
  assert(
    legacyMotifsType === "undefined",
    `smellfish-rs: legacy window.__SMELLFISH_MOTIFS should be absent (motifs run in Rust), got ${legacyMotifsType}`,
  );

  if (OFFLINE) {
    return;
  }

  const rdkitCheck = await page.eval(`(async () => {
    await window.__smilesRdkit.ready;
    const diag = await window.__smilesRdkit.diagnostics();
    const res = await window.__smilesRdkit.inspect("CN1C=NC2=C1C(=O)N(C(=O)N2C)C");
    const modelBytes = await window.__smilesRdkit.getNpModelBytes();
    return {
      diag,
      res,
      modelByteLength: modelBytes ? modelBytes.byteLength : 0,
    };
  })()`);
  assert(
    rdkitCheck.diag.modelLoadError === null,
    `smellfish-rs: np_model.bin load error: ${rdkitCheck.diag.modelLoadError}`,
  );
  assert(
    rdkitCheck.diag.modelLoaded === true,
    "smellfish-rs: np_model.bin failed to load",
  );
  assert(
    rdkitCheck.modelByteLength > 0 && rdkitCheck.modelByteLength % 8 === 0,
    `smellfish-rs: expected non-empty 8-byte aligned np_model.bin, got ${rdkitCheck.modelByteLength} bytes`,
  );
  assert(
    rdkitCheck.res.inchikey === "RYYVLZVUVIJVGH-UHFFFAOYSA-N",
    `smellfish-rs: unexpected caffeine InChIKey ${rdkitCheck.res.inchikey}`,
  );
  assert(
    typeof rdkitCheck.res.svg === "string" && rdkitCheck.res.svg.includes("<svg"),
    "smellfish-rs: invalid caffeine SVG",
  );
  assert(
    Number.isFinite(rdkitCheck.res.descriptors?.amw) &&
      rdkitCheck.res.descriptors.amw > 190 &&
      rdkitCheck.res.descriptors.amw < 200,
    `smellfish-rs: invalid caffeine amw ${rdkitCheck.res.descriptors?.amw}`,
  );
  assert(
    rdkitCheck.res.motifs === undefined,
    `smellfish-rs: JS bridge must delegate motifs to Rust, got ${JSON.stringify(rdkitCheck.res.motifs)}`,
  );
  assert(
    rdkitCheck.res.np_score === undefined,
    `smellfish-rs: JS bridge must delegate np_score to Rust, got ${rdkitCheck.res.np_score}`,
  );
}

async function main() {
  const publicDirs = verifyBuiltPublicDirs();
  const chromeBin = findChrome();
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "dioxus-e2e-data-"));
  const servers = [];
  let chrome = null;
  let cdp = null;

  try {
    const urls = new Map();
    for (const [app, dir] of publicDirs) {
      const srv = await startStaticServer(dir);
      servers.push(srv.server);
      urls.set(app, srv.url);
    }

    chrome = await launchChrome(chromeBin);
    cdp = await CdpClient.connect(chrome.wsUrl);

    for (const app of APPS) {
      const url = urls.get(app);
      const page = await openTab(cdp);
      try {
        await page.navigate(url);
        const meta = await readCommonMetadata(page);
        assertCommonA11yAndHead(meta, app);

        if (app === "index") await verifyIndex(page);
        else if (app === "cxsmiles-yoga") await verifyCxsmiles(page);
        else if (app === "lipid-selecto-rs") await verifyLipidSelecto(page);
        else if (app === "json-count-rs") await verifyJsonCount(page, tmpDir);
        else if (app === "mgf-precursor-erro-rs") await verifyMgfPrecursor(page);
        else if (app === "smellfish-rs") await verifySmellfish(page);

        assert(
          page.exceptions.length === 0,
          `${app}: uncaught exceptions: ${page.exceptions.join("; ")}`,
        );
        const errors = filterAllowedOfflineErrors(app, page.consoleErrors);
        assert(
          errors.length === 0,
          `${app}: console errors: ${errors.join("; ")}`,
        );
        console.log(`PASS ${app}`);
      } finally {
        await page.close();
      }
    }
  } finally {
    if (cdp) {
      await Promise.race([
        cdp.send("Browser.close").catch(() => {}),
        new Promise((r) => setTimeout(r, 1_500)),
      ]);
      cdp.close();
    }
    if (chrome) {
      chrome.proc.kill("SIGKILL");
      chrome.proc.unref();
      try {
        fs.rmSync(chrome.userDataDir, {
          recursive: true,
          force: true,
          maxRetries: 5,
          retryDelay: 50,
        });
      } catch {
        // best-effort temp cleanup
      }
    }
    for (const srv of servers) {
      srv.closeAllConnections?.();
      srv.close();
    }
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

main()
  .then(() => process.exit(0))
  .catch((err) => {
    console.error(`FAIL: ${err.stack || err.message}`);
    process.exit(1);
  });
