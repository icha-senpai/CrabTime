// Windows, Node 22+. Disposable loopback-only browser exercise. Never accept
// a database URL, bearer or saved browser profile from the caller.
import { spawn, execFileSync, execFile } from "node:child_process";
import { promisify } from "node:util";
import { once } from "node:events";
import { createServer, request } from "node:http";
import net from "node:net";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import assert from "node:assert/strict";

const [web, wasm, out, mode = "ui", legacy] = process.argv.slice(2);
const hive = mode === "hive" || mode === "storm";
if (legacy && mode !== "hive") throw Error("Only hive accepts an optional legacy server WASM");
if (!out || !["ui", "fanout", "latency", "access", "hive", "storm", "ux"].includes(mode))
  throw Error(
    "Usage: node scripts/probe-workbench.mjs WEB_DIR SERVER_WASM NEW_OUTPUT_DIR [ui|fanout|latency|access|hive|storm|ux] [LEGACY_WASM]",
  );
const bin = join(process.env.LOCALAPPDATA, "SpacetimeDB/bin/2.19.0");
const database = "crabtime-faq-test",
  host = "127.0.0.1",
  port = 49523;
const endpoint = `http://${host}:${port}`;
await mkdir(out);
const children = [],
  servers = [],
  sockets = new Set(),
  pages = [];
const results = { mode };
let latency = 0;
const channels = new Map();
const listen = async (server, port = 0) => {
  servers.push(server);
  server.listen(port, host);
  await once(server, "listening");
  return `http://${host}:${server.address().port}`;
};
const run = (exe, args) => {
  const proc = spawn(exe, args, { stdio: "ignore", windowsHide: true });
  children.push(proc);
  return proc;
};
async function until(fn, label, timeout = 20000) {
  const end = Date.now() + timeout;
  do {
    const result = await fn();
    if (result) return result;
    await delay(40);
  } while (Date.now() < end);
  throw Error(`Timeout: ${label}`);
}
const files = hive
  ? null
  : new Map(
      await Promise.all(
        ["index.html", "crabtime.js", "crabtime_bg.wasm"].map(async (name) => [
          name,
          await readFile(join(web, name)),
        ]),
      ),
    );
const dir = await mkdtemp(join(tmpdir(), "crabtime-probe-"));
const baseServer = createServer((req, res) => {
  const name = req.url.split("?")[0].slice(1) || "index.html";
  if (!files.has(name)) return res.writeHead(404).end();
  res
    .writeHead(200, {
      "Content-Type": name.endsWith("wasm")
        ? "application/wasm"
        : name.endsWith("js")
          ? "text/javascript"
          : "text/html",
      "Content-Security-Policy": `connect-src 'self' ${endpoint} ws://${host}:${port}`,
    })
    .end(files.get(name));
});

// Measure WebSocket frame bytes after the HTTP upgrade, not packet headers,
// authentication or web assets. Forward opaque chunks, never log their contents.
function relay(upstream) {
  const proxy = createServer((req, res) => {
    const target = request(upstream + req.url, { method: req.method, headers: req.headers }, (r) => {
      res.writeHead(r.statusCode, r.headers);
      r.pipe(res);
    });
    target.on("error", () => res.destroy());
    req.pipe(target);
  });
  proxy.on("upgrade", (req, down, head) => {
    const id = req.headers["sec-websocket-protocol"]
      ?.split(",")
      .find((s) => s.trim().startsWith("probe-"))
      ?.trim();
    if (!id || !channels.has(id)) return down.destroy();
    const meter = channels.get(id);
    const headers = { ...req.headers };
    headers["sec-websocket-protocol"] = headers["sec-websocket-protocol"]
      .split(",")
      .filter((s) => s.trim() !== id)
      .join(",");
    meter.compression = new URL(req.url, endpoint).searchParams.get("compression");
    const target = request(upstream + req.url, { headers });
    target.on("error", () => down.destroy());
    target.on("response", () => down.destroy());
    target.on("upgrade", (res, up, initial) => {
      meter.cut = () => {
        down.destroy();
        up.destroy();
      };
      meter.connections++;
      meter.connected = true;
      down.on("close", () => {
        meter.connected = false;
      });
      down.write(
        `HTTP/1.1 101 Switching Protocols\r\n${Object.entries(res.headers)
          .map(([k, v]) => `${k}: ${v}\r\n`)
          .join("")}\r\n`,
      );
      function pipe(a, b, first, key) {
        const forward = (data) => {
          meter[key] += data.length;
          if (key === "rx" && meter.hold) return;
          if (latency)
            setTimeout(() => {
              if (!b.destroyed) b.write(data);
            }, latency);
          else b.write(data);
        };
        a.on("error", () => b.destroy());
        a.on("close", () => b.destroy());
        a.on("data", forward);
        if (first.length) forward(first);
      }
      pipe(up, down, initial, "rx");
      pipe(down, up, head, "tx");
    });
    target.end();
  });
  return proxy;
}

const definition = (count) => ({
  version: 2,
  home: 1,
  screens: [
    {
      id: 1,
      title: "Inventory",
      sections: [{ id: 1, layout: "stack", nodes: [{ id: 1, component: { kind: "text", label: "Probe" } }] }],
    },
  ],
  project: {
    version: 1,
    source: "inventory",
    dock: {
      root: { Tabs: { items: ["Editor"], active: "Editor" } },
      hidden: ["Layers", "Library", "Inspector", "Activity"],
      floating: null,
      position: [0, 0],
    },
    tools: {
      navigator: false,
      commands: false,
      inspector: false,
      table: false,
      modules: Array.from({ length: count }, (_, i) => ({
        version: 1,
        key: `item-${i}`,
        screen: 1,
        title: `Inventory ${i}`,
        defaults: { Name: { Text: "" }, Stock: { Number: 0 } },
        flows: [
          {
            name: "Create",
            event: "Create",
            admin: true,
            steps: [{ Set: ["Name", { Input: "Name" }] }, { Set: ["Stock", { Input: "Stock" }] }],
          },
          {
            name: "Issue",
            event: "Update",
            admin: false,
            steps: [{ Set: ["Stock", { Add: [{ Current: "Stock" }, { Literal: { Number: -1 } }] }] }],
          },
          { name: "Save", event: "Update", admin: false, steps: [{ Set: ["Name", { Input: "Name" }] }] },
        ],
      })),
    },
  },
});
let debuggerURL, origin, db, admin, operators, server;
async function rpc(route, body, who = admin) {
  const r = await fetch(`${db}/call/${route}`, {
    method: "POST",
    headers: { "Content-Type": "application/json", Authorization: `Bearer ${who.token}` },
    body: JSON.stringify(body),
  });
  if (!r.ok) throw Error(`${route}: ${r.status} ${(await r.text()).slice(0, 160)}`);
}
const workflow = (rev, m, expected, create = false, who = admin) =>
  rpc(
    "run_app_workflow",
    [
      rev,
      JSON.stringify({
        module: `item-${m}`,
        flow: create ? "Create" : "Issue",
        expected,
        record: create ? 0 : 1,
        input: create ? { Name: { Text: "x".repeat(64) }, Stock: { Number: 999 } } : {},
      }),
    ],
    who,
  );
async function seed(rev, count) {
  const app = definition(count);
  if (mode === "access") {
    app.screens[0].sections[0].nodes = [
      {
        id: 1,
        component: {
          kind: "button",
          label: "Open detail",
          action: { kind: "present", parameters: { screen: 2, appearance: { default: "separate_window" } } },
        },
      },
    ];
    app.screens.push({
      id: 2,
      title: "Detail",
      sections: [{ id: 2, layout: "stack", nodes: [{ id: 2, component: { kind: "counter", label: "Count" } }] }],
    });
  }
  await rpc("publish_dynamic_lab", [rev - 1, JSON.stringify(app)]);
  for (let i = rev === 1 ? 0 : 1; i < count; i++) for (let j = 0; j < 32; j++) await workflow(rev, i, j, true);
}
async function page(index, identity) {
  const id = `probe-${index}`;
  const meter = { rx: 0, tx: 0, connections: 0 };
  channels.set(id, meter);
  const browserURL = debuggerURL;
  const tab = await (await fetch(`${browserURL}/json/new?about:blank`, { method: "PUT" })).json();
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  sockets.add(ws);
  await once(ws, "open");
  let seq = 0;
  const pending = new Map();
  ws.onmessage = (e) => {
    const { id, result, error } = JSON.parse(e.data);
    if (!pending.has(id)) return;
    const { resolve, reject, method } = pending.get(id);
    pending.delete(id);
    if (error || result?.exceptionDetails) reject(Error(`${method}: ${error?.message || "evaluation failed"}`));
    else resolve(result);
  };
  function cdp(method, params = {}) {
    return new Promise((resolve, reject) => {
      pending.set(++seq, { resolve, reject, method });
      ws.send(JSON.stringify({ id: seq, method, params }));
    });
  }
  const evaluate = async (expression) =>
    (await cdp("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.value;
  const size = (width = 1384, height = 899, deviceScaleFactor = 1) =>
    cdp("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor, mobile: false });
  const click = async (x, y) => {
    for (const type of ["mouseMoved", "mousePressed", "mouseReleased"])
      await cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    await delay(100);
  };
  const shot = async (name) =>
    writeFile(join(out, `${name}.png`), Buffer.from((await cdp("Page.captureScreenshot")).data, "base64"));
  const key = async (key, code, windowsVirtualKeyCode, modifiers = 0) => {
    for (const type of ["rawKeyDown", "keyUp"])
      await cdp("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode, modifiers });
    await delay(80);
  };
  const mark = (prefix, from = 0) =>
    evaluate(`window.marks?.find(([s,t])=>s.startsWith(${JSON.stringify(prefix)})&&t>${from})?.[1]`);
  const seen = (prefix, from) => until(() => mark(prefix, from), `${id} ${prefix}`);
  const p = {
    id,
    ws,
    meter,
    cdp,
    evaluate,
    click,
    shot,
    key,
    size,
    mark,
    seen,
    close: async () => {
      await fetch(`${browserURL}/json/close/${tab.id}`);
      ws.close();
      sockets.delete(ws);
    },
  };
  pages.push(p);
  await size();
  await cdp("Page.enable");
  // Each tab reads its own disposable bearer at startup, then the SDK
  // retains it in memory for automatic resubscription.
  await cdp("Page.addScriptToEvaluateOnNewDocument", {
    source: `if(location.origin===${JSON.stringify(origin)}&&top===window){
    if(${mode === "ui"})Object.defineProperty(navigator,"gpu",{value:undefined});
    const read=Storage.prototype.getItem;
    Storage.prototype.getItem=function(k){return k==="crabtime:v1:${endpoint}/${database}"?${JSON.stringify(identity.token)}:read.call(this,k)};
    const Native=WebSocket;
    window.WebSocket=class extends Native{constructor(url,protocols){
      super(url,[...[protocols].flat().filter(Boolean),"${id}"]);
    }};
    window.marks=[];
    const open=window.open;
    window.open=(...args)=>window.lastPopup=open.apply(window,args);
    window.framesSeen=[];
    requestAnimationFrame(function tick(t){framesSeen.push(performance.timeOrigin+t);requestAnimationFrame(tick)});
    window.contexts=[];
    const context=HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext=function(type,...args){
      const result=context.call(this,type,...args);
      if(result)contexts.push(type);
      return result;
    };
    const log=console.log;
    console.log=(...args)=>{
      const m=/^crabtime ((?:module_dispatch|module_update|module_paint|lab_ack|modules|status|retry)=.*)$/.exec(args[0]);
      if(m)marks.push([m[1],performance.timeOrigin+performance.now()]);
      else if(!String(args[0]).startsWith("crabtime "))log(...args);
    };
  }`,
  });
  const nav = await cdp("Page.navigate", { url: `${origin}/?trace=1#/lab` });
  if (nav.errorText) throw Error(`Probe navigation failed: ${nav.errorText}`);
  await until(
    () => evaluate(`location.origin===${JSON.stringify(origin)} && !!window.marks`),
    "probe initialization",
  );
  await seen("status=Live");
  return p;
}
async function openApp(p, revision, expected) {
  await p.seen(`module_update=0:${revision}:${expected}`);
  await delay(180);
  await p.click(180, 100);
  await p.seen(`module_paint=0:${revision}:${expected}`);
}
function resources() {
  return JSON.parse(
    execFileSync(
      "pwsh",
      [
        "-NoProfile",
        "-Command",
        `$p=Get-Process -Id ${server.pid};@{cpuMs=$p.TotalProcessorTime.TotalMilliseconds;peakRss=$p.PeakWorkingSet64}|ConvertTo-Json -Compress`,
      ],
      { encoding: "utf8" },
    ),
  );
}

async function fanout() {
  results.runs = [];
  let revision = 32;
  for (const modules of [1, 8]) {
    const layout = modules === 1 ? 1 : 2;
    if (layout === 2) await seed(layout, modules);
    for (const count of [1, 4, 12]) {
      const before = resources();
      const peers = [];
      const snapshot = () => peers.map(({ meter: m }) => [m.tx, m.rx]);
      const phase = () => {
        const data = snapshot();
        for (const { meter: m } of peers) m.tx = m.rx = 0;
        return data;
      };
      for (let i = 0; i < count; i++) {
        const p = await page(i, operators[i]);
        await p.seen(`modules=${modules}`);
        await p.seen(`module_update=0:${layout}:${revision}`);
        peers.push(p);
      }
      await delay(200);
      const cold = phase();
      await workflow(layout, 0, revision++);
      await Promise.all(peers.map((p) => p.seen(`module_update=0:${layout}:${revision}`)));
      await delay(200);
      const update = phase();
      for (const p of peers) p.meter.cut();
      await Promise.all(
        peers.map(async (p) => {
          await until(() => p.meter.connections >= 2, "socket replay");
          const t = await p.seen("retry=");
          await p.seen(`module_update=0:${layout}:${revision}`, t);
        }),
      );
      await delay(200);
      const replay = phase(),
        after = resources();
      const totals = (rows) => rows.reduce(([a, b], [tx, rx]) => [a + tx, b + rx], [0, 0]);
      const summary = {
        modules,
        count,
        compression: peers[0].meter.compression,
        cold: totals(cold),
        update: totals(update),
        replay: totals(replay),
        cpuMs: after.cpuMs - before.cpuMs,
        peakRss: after.peakRss,
      };
      results.runs.push({ ...summary, perClient: { cold, update, replay } });
      console.log(summary);
      for (const p of peers) await p.close();
      await until(() => peers.every((p) => !p.meter.connected), "close old peers");
    }
  }
}
async function measure(p) {
  debuggerURL = await browser("peer");
  const peer = await page(1, operators[1]);
  await openApp(peer, 1, 32);
  let revision = 32,
    attempt = 0;
  results.samples = [];
  for (const ms of [0, 75]) {
    latency = ms;
    const samples = [];
    const begin = await peer.evaluate("performance.timeOrigin+performance.now()");
    for (let i = 0; i < 20; i++) {
      await p.click(62, 248);
      await p.click(147, 433);
      if (i === 0) await p.shot(`confirmation-${ms}`);
      await p.click(460, 115);
      const start = await p.seen(`module_dispatch=${++attempt}:1:${revision}`);
      const token = `0:1:${++revision}`;
      const [ack, received, paint] = await Promise.all([
        p.seen(`lab_ack=${attempt}:confirmed`),
        peer.seen(`module_update=${token}`),
        peer.seen(`module_paint=${token}`),
      ]);
      assert(start <= received && received <= paint && start <= ack);
      const sample = {
        attempt,
        revision,
        delay: ms,
        ack: ack - start,
        received: received - start,
        paint: paint - start,
      };
      samples.push(sample);
      results.samples.push(sample);
    }
    const gaps = await peer.evaluate(
      `(()=>{const a=framesSeen.filter(t=>t>${begin});return a.slice(1).map((t,i)=>t-a[i])})()`,
    );
    results.frames ??= [];
    results.frames.push({
      delay: ms,
      intervals: gaps.length,
      over33ms: gaps.filter((n) => n > 33.34).length,
      max: Math.max(...gaps),
    });
    for (const key of ["ack", "received", "paint"]) {
      const a = samples.map((s) => s[key]).sort((a, b) => a - b);
      console.log(ms, key, "median", (a[9] + a[10]) / 2, "p95", a[18]);
    }
  }
  // Drop only the caller's inbound stream. A separate peer must see the
  // commit before we close the socket, so this is not a pre-send disconnect.
  latency = 0;
  await p.click(62, 248);
  await p.click(147, 433);
  p.meter.hold = true;
  await p.click(460, 115);
  const start = await p.seen(`module_dispatch=${++attempt}:1:${revision}`);
  await peer.seen(`module_paint=0:1:${++revision}`);
  assert(!(await p.mark(`lab_ack=${attempt}:confirmed`)));
  p.meter.cut();
  p.meter.hold = false;
  await p.seen("retry=", start);
  await p.seen(`module_update=0:1:${revision}`, start);
  const fresh = await page(2, operators[2]);
  await fresh.seen(`module_update=0:1:${revision}`);
  await assert.rejects(workflow(1, 0, revision - 1), /Stale module/);
  await delay(500);
  assert(!(await fresh.mark(`module_update=0:1:${revision + 1}`)));
  results.lostReply = {
    attempt,
    revision,
    unknown: !!(await p.mark(`lab_ack=${attempt}:unknown`)),
    connections: p.meter.connections,
  };
  assert(results.lostReply.unknown, "uncertain write must be surfaced");
  await p.shot("reconnected");
  console.log(results.lostReply);
}

async function access(p, publish) {
  debuggerURL = await browser("peer");
  const linked = await page(3, operators[0]);
  await linked.seen("module_update=0:1:32");
  await delay(200);
  await linked.click(77, 232);
  await delay(600);
  await linked.shot("opener");
  const inspect = () =>
    linked.evaluate(`(()=>{
    const wire=window.lastPopup?.__crabtimeLayoutRead?.();
    if(!wire)return null;
    const data=JSON.parse(wire);
    return {operator:data.mode.can_operate,privateRows:wire.includes("xxxxxxxxxxxxxxxx"),canvas:!!window.lastPopup.document.querySelector("iframe")?.contentDocument?.querySelector("canvas")};
  })()`);
  results.before = await until(async () => {
    const s = await inspect();
    return s?.canvas && s;
  }, "linked view");
  assert(results.before.operator && !results.before.privateRows);
  await openApp(linked, 1, 32);
  await p.click(62, 248);
  await p.click(600, 309);
  await p.cdp("Input.insertText", { text: "UNSAVED" });
  await p.click(192, 433);
  await p.shot("pending");
  assert(
    await p.evaluate("document.querySelector('#controls [role=status]').textContent.includes('Confirm change')"),
  );
  const t = await p.evaluate("performance.timeOrigin+performance.now()");
  publish(true);
  await p.seen("modules=0", t);
  await linked.seen("modules=0", t);
  results.after = await inspect();
  assert(results.after && !results.after.operator && !results.after.privateRows);
  await delay(400);
  await p.shot("revoked");
  assert(await p.evaluate("!document.querySelector('#controls input, #controls [aria-label=Confirm]')"));
  await linked.shot("peer-revoked");
  await assert.rejects(workflow(1, 0, 32, false, operators[0]), /operator/);
  const sdk = await promisify(execFile)(
    "cargo",
    [
      "test",
      "--offline",
      "--locked",
      "--release",
      "--quiet",
      "-p",
      "crabtime-stdb-client",
      "--test",
      "dynamic_lab",
      "revoked_operator_cannot_write",
      "--",
      "--ignored",
      "--exact",
    ],
    {
      env: {
        ...process.env,
        CRABTIME_LAB_OPERATOR_TOKEN: operators[0].token,
        CRABTIME_DATABASE: database,
        CRABTIME_SPACETIME_URI: `http://${host}:49524`,
      },
      encoding: "utf8",
    },
  );
  assert.match(sdk.stdout, /1 passed/);
  p.meter.cut();
  const retry = await p.seen("retry=", t);
  await p.seen("status=Live", retry);
  await p.seen("modules=0", retry);
  const fresh = await page(1, operators[0]);
  await fresh.seen("modules=0");
  assert(!(await fresh.mark("module_update=")));
  const authorized = await page(2, operators[1]);
  await authorized.seen("module_update=0:1:32");
  await workflow(1, 0, 32, false, operators[1]);
  await authorized.seen("module_update=0:1:33");
  await delay(300);
  assert(!(await p.mark("module_update=", t)));
  assert(!(await linked.mark("module_update=", t)));
  assert(!(await fresh.mark("module_update=")));
  results.revoked = { connections: p.meter.connections, authorizedRevision: 33 };
}

async function ui(p) {
  results.contexts = await p.evaluate("Array.from(new Set(contexts))");
  results.agent = await p.evaluate("navigator.userAgent");
  const ax = async () => {
    const { nodes } = await p.cdp("Accessibility.getFullAXTree");
    const roles = {};
    for (const n of nodes)
      if (!n.ignored) {
        const role = n.role.value;
        roles[role] = (roles[role] || 0) + 1;
      }
    return roles;
  };
  await p.cdp("Accessibility.enable");
  const activate = (label) =>
    p.evaluate(`document.querySelector('#controls [aria-label="${label}"]').click();true`);
  await activate("#1 · Open");
  await delay(200);
  await p.shot("form");
  results.formRoles = await ax();
  const fields = async () =>
    (await p.cdp("Accessibility.getFullAXTree")).nodes.filter(
      (n) => !n.ignored && n.role.value === "textbox" && ["Name", "Stock"].includes(n.name?.value),
    );
  assert(results.formRoles.button > 0, "No Workbench buttons in the accessibility tree");
  assert.equal((await fields()).find((n) => n.name.value === "Stock")?.value?.value, "999");
  await p.key("a", "KeyA", 65, 2);
  const ime = (text) =>
    p.cdp("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length });
  await ime("にほ");
  await ime("日本");
  await p.cdp("Input.insertText", { text: "日本 中文 한글" });
  await p.cdp("Input.insertText", { text: " café 🦀" });
  await delay(200);
  await p.evaluate("window.copied='';navigator.clipboard.writeText=async s=>{window.copied=s};true");
  await p.key("a", "KeyA", 65, 2);
  await p.key("c", "KeyC", 67, 2);
  results.imeRoundTrip = await p.evaluate("window.copied==='日本 中文 한글 café 🦀'");
  await p.shot("composition");
  await p.key("Tab", "Tab", 9);
  await p.key("a", "KeyA", 65, 2);
  await p.cdp("Input.insertText", { text: "777" });
  await delay(160);
  results.forward = (await fields()).find((n) => n.name.value === "Stock")?.value?.value === "777";
  await p.shot("tab");
  await p.evaluate("window.copied='';true");
  await p.key("Tab", "Tab", 9, 8);
  await p.key("a", "KeyA", 65, 2);
  await p.key("c", "KeyC", 67, 2);
  results.reverse = await p.evaluate("window.copied==='日本 中文 한글 café 🦀'");
  await p.shot("reverse");
  assert(results.forward && results.reverse);
  await activate("Save");
  await delay(150);
  assert(
    await p.evaluate("document.querySelector('#controls [role=status]').textContent.includes('Confirm change')"),
  );
  await p.key("Escape", "Escape", 27);
  await p.evaluate("window.copied='';true");
  await p.key("a", "KeyA", 65, 2);
  await p.key("c", "KeyC", 67, 2);
  results.restored = await p.evaluate("window.copied==='日本 中文 한글 café 🦀'");
  assert(results.restored, "cancel did not restore focus");
  await p.size(1280, 820, 2);
  await delay(450);
  results.dpi = await p.evaluate(
    "[devicePixelRatio,document.querySelector('canvas').width,document.querySelector('canvas').height]",
  );
  await p.shot("dpi");
  assert.deepEqual(results.dpi, [2, 2560, 1640]);
  await p.size();
  await delay(250);
  await p.click(64, 433);
  await p.click(1310, 22);
  await p.click(72, 99);
  await p.shot("home");
  await p.key("k", "KeyK", 75, 2);
  await p.cdp("Input.insertText", { text: "settings" });
  await p.key("Enter", "Enter", 13);
  await p.shot("keyboard");
  results.settingsRoles = await ax();
  await p.click(35, 59);
  await activate("Sample workspace");
  await delay(200);
  await p.shot("design");
  await p.evaluate("window.nativeOpen=window.open;window.blocked=0;window.open=()=>{blocked++;return null};true");
  await activate("Open window");
  await delay(200);
  await p.shot("blocked");
  results.popupCalls = await p.evaluate("window.open=window.nativeOpen;blocked");
  assert.equal(results.popupCalls, 1);
  assert(results.imeRoundTrip);
  assert(results.contexts.includes("webgl2"));
  await activate("Open window");
  await delay(1200);
  const targets = await p.cdp("Target.getTargets");
  results.windows = targets.targetInfos.filter((t) => t.type === "page").length;
  try {
    const { screenInfo } = await p.cdp("Emulation.addScreen", { left: 1920, top: 0, width: 1600, height: 1000 });
    const popup = targets.targetInfos.find((t) => t.type === "page" && t.url === "about:blank" && t.openerId);
    assert(popup, "missing popup");
    const win = await p.cdp("Browser.getWindowForTarget", { targetId: popup.targetId });
    await p.cdp("Browser.setWindowBounds", { windowId: win.windowId, bounds: { left: 1980, top: 75 } });
    results.beforeRemoval = (await p.cdp("Browser.getWindowBounds", { windowId: win.windowId })).bounds;
    await p.cdp("Emulation.removeScreen", { screenId: screenInfo.id });
    await delay(1500);
    results.afterRemoval = (await p.cdp("Browser.getWindowBounds", { windowId: win.windowId })).bounds;
    assert(results.beforeRemoval.left >= 1920 && results.afterRemoval.left < 1920);
    await p.cdp("Target.closeTarget", { targetId: popup.targetId });
    await p.click(149, 58);
    await p.shot("recovery");
  } catch (e) {
    results.screenError = e.message;
    throw e;
  }
  console.log(results);
}

async function experience(p) {
  const inventory = (results.surfaces = []);
  async function capture(name) {
    await delay(250);
    await p.shot(name);
    const { nodes } = await p.cdp("Accessibility.getFullAXTree");
    const roles = nodes.filter((n) => !n.ignored).map((n) => n.role.value);
    inventory.push({
      name,
      buttons: roles.filter((r) => r === "button").length,
      fields: roles.filter((r) => r === "textbox").length,
    });
  }
  const activate = async (label) => {
    const ms = await p.evaluate(`(async()=>{
      const b=[...document.querySelectorAll("#controls button")].find(b=>!b.disabled&&b.ariaLabel===${JSON.stringify(label)});
      if(!b)return null;
      const start=performance.now();
      b.click();
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
      return performance.now()-start;
    })()`);
    assert(ms !== null, `Missing enabled control: ${label}`);
    (results.feedback ??= []).push({ label, ms });
    await delay(120);
  };
  await p.cdp("Accessibility.enable");
  await p.seen("module_update=0:1:32");
  for (const label of [
    "Workspace",
    "Components",
    "Builder",
    "Shared draft",
    "Sandbox",
    "Horizon OS",
    "Workspace",
  ]) {
    await activate(label);
    await capture(`lab-${label.replaceAll(" ", "-")}`);
  }
  await activate("Open application");
  await capture("live");
  await activate("#1 · Open");
  await p.cdp("Input.insertText", { text: "unsaved" });
  await workflow(1, 0, 32);
  await p.seen("module_update=0:1:33");
  await capture("conflict");
  await activate("Reload record…");
  await activate("Cancel");
  await activate("Reload record…");
  await activate("Confirm");
  assert(await p.evaluate(`document.querySelector('#controls [aria-label=Stock]')?.value==='998'`));
  await activate("Discard form");
  await activate("Exit application");
  await activate("Workbench");
  await capture("home");
  await activate("Blank layout");
  await activate("+ Text");
  await capture("blank");
  await activate("Home");
  await activate("Inventory");
  if (await p.evaluate(`!!document.querySelector('#controls button[aria-label="Confirm"]')`))
    await activate("Confirm");
  const has = (label) =>
    p.evaluate(
      `Array.from(document.querySelectorAll('#controls button')).some(b=>b.ariaLabel===${JSON.stringify(label)}&&!b.disabled)`,
    );
  for (const name of ["Design", "Data", "Logic", "Style", "Verify", "Monitor", "Publish", "Settings", "Design"]) {
    await activate(name);
    await capture(`desk-${name}`);
    if (name === "Verify") {
      await activate("Experience");
      await capture("experience");
    }
    if (name === "Settings") {
      await activate("Paper");
      await capture("paper");
      await activate("Contrast");
      await capture("contrast");
      await activate("Graphite");
      await activate("Workspace");
      await activate("Save arrangement");
      await activate("Restore saved");
    }
    if (name === "Logic") {
      await activate("Issue unit");
      await activate("Branch graph");
      await activate("Trace sample");
      await activate("Next step");
      await capture("workflow");
    }
    if (name === "Data") {
      await activate("Enter a name");
      await p.cdp("Input.insertText", { text: "Points" });
      await delay(180);
      await activate("Number");
      assert(await has("Points"));
      await activate("Undo module edit");
      await activate("Stock");
      assert(await has("Open Issue unit"));
      await activate("Enter replacement name");
      await p.cdp("Input.insertText", { text: "Quantity" });
      await delay(200);
      await activate("Rename Stock → Quantity…");
      await activate("Confirm");
      assert(await has("Quantity"));
      await activate("Undo module edit");
      assert(await has("Stock"));
      await activate("Redo module edit");
      assert(await has("Quantity"));
      await activate("Undo module edit");
    }
  }
  await activate("1   Issue one unit at a time. Stock cannot be negative.");
  await p.key("F2", "F2", 113);
  assert(await has("Cancel edit"), "F2 did not open the editor");
  await capture("rename");
  await p.cdp("Input.insertText", { text: "Warehouse" });
  await p.key("Enter", "Enter", 13);
  await delay(180);
  assert(await has("1   Warehouse"), "F2 rename did not apply");
  await p.key("d", "KeyD", 68, 2);
  await p.key("a", "KeyA", 65, 2);
  await capture("selection");
  await activate("Grid");
  await activate("Undo");
  await activate("Redo");
  await activate("Phone");
  await capture("phone");
  await activate("Fit");
  await activate("Focus");
  await capture("focus");
  await activate("Restore panels");
  await activate("Home");
  await activate("Guided");
  await capture("guided");
  await activate("Resume design");
  await activate("End guide");
  await p.size(760, 670);
  await capture("narrow");
  await p.size();
  await activate("Run application");
  await capture("simulation");
  await activate("Exit application");
  await activate("Journal");
  for (const [name, hash] of [
    ["journal", "/"],
    ["archive", "/archive"],
    ["article", "/article/00000000000000000000000000000001"],
    ["library", "/studio/library"],
    ["studio", "/studio"],
  ]) {
    await p.evaluate(`location.hash=${JSON.stringify(hash)}`);
    await capture(name);
  }
  await activate("New post");
  await capture("studio-editor");
  const ordered = results.feedback.map((v) => v.ms).sort((a, b) => a - b);
  results.feedbackP95 = ordered[Math.ceil(ordered.length * 0.95) - 1];
  assert(
    inventory.every((screen) => screen.buttons > 0),
    "A captured surface has no accessible buttons",
  );
}

async function exercise(publish) {
  if (mode === "fanout") return fanout();
  const p = await page(0, operators[0]);
  if (mode === "ux") return experience(p);
  await openApp(p, 1, 32);
  if (mode === "latency") return measure(p);
  if (mode === "access") return access(p, publish);
  return ui(p);
}

const activePeers = new Set();
function hiveRelay() {
  results.users = [];
  return net.createServer((down) => {
    const i = results.users.length;
    activePeers.add(down);
    down.on("close", () => activePeers.delete(down));
    const meter = {
      user: i,
      role:
        i < 100
          ? ["studio", "reader", "sandbox", "inventory"][Math.floor(i / 25)]
          : mode === "storm" && i < 200
            ? "reconnect"
            : "verification",
      tx: 0,
      rx: 0,
    };
    results.users.push(meter);
    const up = net.connect(49524, host);
    up.on("data", (b) => (meter.rx += b.length));
    down.on("data", (b) => (meter.tx += b.length));
    for (const [a, b] of [
      [down, up],
      [up, down],
    ]) {
      a.on("close", () => b.destroy());
      a.on("error", () => b.destroy());
      a.pipe(b);
    }
  });
}

async function swarm(publish) {
  const before = resources();
  const env = { ...process.env };
  delete env.CRABTIME_STORM;
  if (mode === "storm") env.CRABTIME_STORM = "1";
  const child = spawn(
    "cargo",
    [
      "test",
      "--locked",
      "--offline",
      "--quiet",
      "--release",
      "-p",
      "crabtime-stdb-client",
      "--test",
      "dynamic_lab",
      "hive::swarm",
      "--",
      "--ignored",
      "--exact",
      "--nocapture",
    ],
    {
      env: {
        ...env,
        CRABTIME_DATABASE: database,
        CRABTIME_SPACETIME_URI: endpoint,
        TOKIO_WORKER_THREADS: "2",
      },
      stdio: ["pipe", "pipe", "inherit"],
      windowsHide: true,
    },
  );
  const done = once(child, "close");
  child.stdin.write(JSON.stringify(operators.map((o) => o.token)) + "\n" + admin.token + "\n");
  if (mode !== "storm") child.stdin.end();
  let text = "";
  child.stdout.on("data", (b) => {
    text += b;
    if (mode === "storm" && !results.cut && text.includes("CUT_ALL")) {
      results.cut = activePeers.size;
      for (const socket of activePeers) socket.destroy();
    }
    if (mode === "storm" && !results.revoked && text.includes("REVOKE_EDITOR")) {
      try {
        publish(true);
        results.revoked = true;
        child.stdin.end("revoked\n");
      } catch {
        child.stdin.end("failed\n");
      }
    }
  });
  assert.equal((await done)[0], 0, "hive failed");
  const after = resources();
  results.cpuMs = after.cpuMs - before.cpuMs;
  results.peakRss = after.peakRss;
  if (mode === "storm") {
    assert.equal(results.cut, 100);
    assert(results.revoked);
    results.recovery = text.match(/restored=100 drain_ms=\d+/)?.[0];
    assert(results.recovery);
    console.log(results.recovery);
  }
  assert.equal(results.users.length, mode === "storm" ? 201 : 101);
  results.summary = text.match(/hive users=.*/)?.[0];
  assert(results.summary);
  console.log(results.summary);
  for (const role of new Set(results.users.slice(0, -1).map((r) => r.role))) {
    const rows = results.users.filter((r) => r.role === role);
    console.log(role, ...["tx", "rx"].map((k) => rows.reduce((n, r) => n + r[k], 0)));
  }
}

try {
  const upstream = `http://${host}:49524`;
  // Reserve both ports before creating identities. No probe may attach to a
  // previously running database, even if its name happens to match.
  const reservation = createServer();
  await listen(reservation, 49524);
  await listen(hive ? hiveRelay() : relay(upstream), port);
  await new Promise((r) => reservation.close(r));
  server = run(join(bin, "spacetimedb-standalone.exe"), [
    "start",
    "--listen-addr",
    `${host}:49524`,
    "--in-memory",
    "--data-dir",
    dir,
    "--jwt-pub-key-path",
    join(dir, "jwt.pub"),
    "--jwt-priv-key-path",
    join(dir, "jwt.key"),
    "--non-interactive",
  ]);
  await until(async () => {
    if (server.exitCode !== null) throw Error("Disposable server exited");
    return fetch(`${upstream}/v1/ping`)
      .then((r) => r.ok)
      .catch(() => false);
  }, "start");
  execFileSync("pwsh", [
    "-NoProfile",
    "-Command",
    `if(!(Get-NetTCPConnection -LocalPort 49524 -State Listen -OwningProcess ${server.pid} -ErrorAction SilentlyContinue)){exit 1}`,
  ]);
  const identity = async () => (await fetch(`${upstream}/v1/identity`, { method: "POST" })).json();
  admin = await identity();
  operators = await Promise.all(Array.from({ length: hive ? 100 : 12 }, identity));
  const config = join(dir, "cli.toml");
  await writeFile(config, `spacetimedb_token = ${JSON.stringify(admin.token)}\n`, { mode: 0o600 });
  const publish = (revoke = false, binary = wasm) => {
    const env = {
      ...process.env,
      CRABTIME_LAB_ADMIN: admin.identity,
      CRABTIME_LAB_OPERATORS: operators
        .slice(revoke ? 1 : 0)
        .map((o) => o.identity)
        .join(","),
    };
    delete env.CRABTIME_BLOG_ADMIN;
    delete env.CRABTIME_BLOG_EDITORS;
    if (mode === "ux") env.CRABTIME_BLOG_EDITORS = operators[0].identity;
    if (hive) {
      env.CRABTIME_BLOG_EDITORS = operators
        .slice(revoke ? 1 : 0, 25)
        .map((o) => o.identity)
        .join(",");
      env.CRABTIME_LAB_OPERATORS = operators
        .slice(75)
        .map((o) => o.identity)
        .join(",");
    }
    execFileSync(
      join(bin, "spacetimedb-cli.exe"),
      [
        "--config-path",
        config,
        "publish",
        database,
        "--server",
        upstream,
        "--no-config",
        "--yes=skip-login",
        ...(revoke ? ["--env-only"] : ["--bin-path", binary, "--delete-data=never"]),
      ],
      { env, stdio: "ignore" },
    );
  };
  publish(false, legacy ?? wasm);
  db = `${upstream}/v1/database/${database}`;
  await seed(1, 1);
  if (mode === "ux")
    await rpc(
      "write_post",
      [
        1,
        0,
        "Field notes",
        JSON.stringify({
          blocks: [{ kind: "paragraph", spans: [{ text: "A shared workspace for the field team." }] }],
        }),
        true,
      ],
      operators[0],
    );
  if (legacy) publish();
  if (hive) await swarm(publish);
  else {
    origin = await listen(baseServer);
    debuggerURL = await browser("profile");
    await exercise(publish);
  }
} catch (error) {
  for (const p of pages)
    if (sockets.has(p.ws)) {
      await Promise.race([p.shot(`failure-${p.id}`).catch(() => {}), delay(1000)]);
      console.error(
        p.id,
        p.meter.connections,
        await Promise.race([
          p.evaluate("[location.origin,document.readyState,window.marks?.slice(-4)]").catch(() => {}),
          delay(1000),
        ]),
      );
    }
  console.error(error.message);
  process.exitCode = 1;
} finally {
  await writeFile(join(out, "results.json"), JSON.stringify(results, null, 2));
  for (const s of sockets) s.close();
  for (const socket of activePeers) socket.destroy();
  for (const m of channels.values()) m.cut?.();
  for (const s of servers) {
    s.close();
    s.closeAllConnections?.();
  }
  for (const proc of children.reverse())
    if (proc.exitCode === null) {
      const done = once(proc, "exit");
      proc.kill();
      await done;
    }
  await rm(dir, { recursive: true, force: true, maxRetries: 8, retryDelay: 250 });
}
async function browser(name) {
  const profile = join(dir, name);
  run("target/tools/chrome-win64/chrome.exe", [
    "--headless=new",
    "--remote-debugging-port=0",
    "--no-first-run",
    "--disable-background-networking",
    "--enable-unsafe-swiftshader",
    "--disable-background-timer-throttling",
    "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
    ...(mode === "ui" ? ["--disable-features=WebGPU", "--disable-webgpu"] : []),
    `--user-data-dir=${profile}`,
    "about:blank",
  ]);
  return until(async () => {
    const file = await readFile(join(profile, "DevToolsActivePort"), "utf8").catch(() => "");
    if (file) {
      const url = `http://${host}:${Number(file.split("\n")[0])}`;
      const targets = await fetch(`${url}/json/list`)
        .then((r) => r.json())
        .catch(() => []);
      if (targets.some((t) => t.type === "page" && t.url === "about:blank")) return url;
    }
  }, "Chromium");
}
