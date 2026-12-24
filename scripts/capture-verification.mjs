// Node 22.13+ and Chromium. Fresh profile, no database or release feed.
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const [chrome, web, output, index = join(web ?? ".", "index.html")] = process.argv.slice(2);
if (!output) throw Error("Usage: node scripts/capture-verification.mjs CHROME WEB_DIR NEW_OUTPUT_DIR [INDEX_HTML]");
const suite = JSON.parse(await readFile(new URL("visual-suite.json", import.meta.url)));
const files = new Map([
  ["/", ["text/html", await readFile(index)]],
  ["/crabtime.js", ["text/javascript", await readFile(join(web, "crabtime.js"))]],
  ["/crabtime_bg.wasm", ["application/wasm", await readFile(join(web, "crabtime_bg.wasm"))]],
]);
await mkdir(output);
const server = createServer((req, res) => {
  const file = files.get(req.url);
  if (!file) return res.writeHead(404).end();
  // Block even a compiled-in production endpoint, including WebSockets.
  res.writeHead(200, {"Content-Type":file[0], "Content-Security-Policy":"connect-src 'self'"}).end(file[1]);
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const profile = await mkdtemp(join(tmpdir(), "crabtime-visual-"));
const browser = spawn(chrome, ["--headless=new", "--remote-debugging-port=0", "--no-first-run",
  "--disable-background-networking", "--enable-unsafe-swiftshader", "--force-device-scale-factor=1",
  `--user-data-dir=${profile}`, "about:blank"], {stdio:["ignore","ignore","pipe"]});
const exited = once(browser, "exit").catch(() => {});
const timeout = setTimeout(() => browser.kill(), 90000);
let socket;
try {
  let port;
  const lines = createInterface({input: browser.stderr});
  for await (const line of lines) {
    port = /DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//.exec(line)?.[1];
    if (port) break;
  }
  if (!port) throw Error("Chromium did not start a local debugging session");
  browser.stderr.resume();
  const tabs = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
  const tab = tabs.find(t => t.type === "page");
  socket = new WebSocket(tab.webSocketDebuggerUrl);
  await once(socket,"open");
  let sequence = 0;
  const pending = new Map();
  socket.onmessage = event => {
    const {id,error,result} = JSON.parse(event.data);
    if (!pending.has(id)) return;
    const {resolve,reject} = pending.get(id);
    pending.delete(id);
    if (error || result?.exceptionDetails) reject(Error(JSON.stringify(error || result.exceptionDetails)));
    else resolve(result);
  };
  socket.onclose = () => { for (const p of pending.values()) p.reject(Error("Browser disconnected")); };
  function call(method, params = {}) {
    return new Promise((resolve,reject) => {
      const id = ++sequence;
      pending.set(id,{resolve,reject});
      socket.send(JSON.stringify({id,method,params}));
    });
  }
  const evaluate = async expression => (await call("Runtime.evaluate", {expression,awaitPromise:true,returnByValue:true})).result.value;
  const settle = () => evaluate("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true)))))");
  async function click(x,y) {
    for (const type of ["mouseMoved","mousePressed","mouseReleased"]) {
      await call("Input.dispatchMouseEvent",{type,x,y,button:"left",clickCount:1});
    }
    await settle();
  }
  async function size({width,height}) {
    await call("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:1,mobile:false});
    await settle();
  }
  async function capture({name}) {
    // Do not capture an active hover highlight. Require consecutive stable frames.
    await call("Input.dispatchMouseEvent",{type:"mouseMoved",x:1,y:1});
    let previous;
    for (let i=0;i<12;i++) {
      await settle();
      const {data} = await call("Page.captureScreenshot");
      if (data === previous) {
        await writeFile(join(output,`${name}.png`),Buffer.from(data,"base64"));
        return;
      }
      previous=data;
    }
    throw Error(`${name}: frame did not stabilize`);
  }
  async function verify(expected) {
    await evaluate("window.captureReport='';navigator.clipboard.writeText=async s=>{window.captureReport=s};true");
    await click(983,28);
    await click(1126,100);
    const raw = await evaluate("window.captureReport");
    if (!raw) {
      await capture({name:"failed-verify"});
      throw Error(`${expected}: no report from Verify; check automation targets`);
    }
    const report = JSON.parse(raw);
    if (report.surface !== expected || !report.inspection.painted.length || report.checks.some(c=>c.status==="Failed"))
      throw Error(`${expected}: unexpected report ${raw}`);
    await writeFile(join(output,`${expected.toLowerCase()}.json`),raw);
    await click(976,28);
  }
  await size(suite[0]);
  await call("Page.navigate",{url:`http://127.0.0.1:${server.address().port}/#/lab`});
  for (let i=0;i<600;i++) {
    await settle();
    if (await evaluate("!!document.querySelector('canvas') && !document.querySelector('#boot')")) break;
    if (i===599) throw Error("Application failed to initialize");
  }
  await capture({name:"workspace"});
  await click(927,28);
  await verify("HOME");
  await capture(suite[0]);
  await click(538,124);
  await verify("OPERATIONS");
  for (const entry of suite.slice(1)) {
    await size(entry);
    await capture(entry);
  }
  const inputs = Object.fromEntries([...files].map(([name,[,bytes]]) =>
    [name,createHash("sha256").update(bytes).digest("hex")]));
  await writeFile(join(output,"inputs.json"),JSON.stringify({browser:await evaluate("navigator.userAgent"),inputs},null,2));
} finally {
  clearTimeout(timeout);
  socket?.close();
  server.close();
  browser.kill();
  await exited;
  await rm(profile,{recursive:true,force:true,maxRetries:5,retryDelay:200});
}
