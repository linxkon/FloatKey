// Optional WebView2 regression test. Run from the project root after building.
process.env.NO_PROXY = "127.0.0.1,localhost";
const { chromium } = require(
  require.resolve("playwright-core", { paths: [require("node:path").resolve("target/qa")] }),
);
const { spawn } = require("child_process");
const fs = require("fs"),
  path = require("path"),
  assert = require("node:assert/strict");
const delay = (t) => new Promise((r) => setTimeout(r, t));
const dir = fs.mkdtempSync(path.resolve("target/qa/home-"));
const env = {
  ...process.env,
  FLOATKEY_HOME: dir,
  FLOATKEY_TEST: "1",
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
    "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1",
};
const exe = path.resolve(process.env.FK_BINARY || "target/release/floatkey.exe");
const proc = spawn(exe, ["--editor", "codex"], { env });
console.log("test", proc.pid, dir);
let b, kb;
(async () => {
  try {
    let port;
    for (let i = 0; i < 100; i++) {
      if (proc.exitCode != null) throw Error("exit " + proc.exitCode);
      const file = path.join(dir, "EditorWebView", "EBWebView", "DevToolsActivePort");
      if (fs.existsSync(file)) {
        port = fs.readFileSync(file, "utf8").split("\n")[0];
        break;
      }
      await delay(120);
    }
    if (!port) throw Error("no port");
    b = await chromium.connectOverCDP("http://127.0.0.1:" + port);
    const p = b.contexts()[0].pages()[0];
    p.setDefaultTimeout(3500);
    p.on("console", (m) => console.log("page", m.text()));
    p.on("pageerror", (e) => console.log(e.message));
    p.on("dialog", (d) => d.accept());
    await p.waitForSelector("#layouts .layout");
    const snap = (name) =>
      p.screenshot({ path: "target/" + name + ".png", timeout: 3000, scale: "css" });
    await snap("studio");

    kb = spawn(exe, [], { env: { ...env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "" } });
    await delay(250);
    await exercise(p, snap);
  } finally {
    if (b) await b.close().catch(() => {});
    if (proc.exitCode == null) proc.kill();
    if (kb && kb.exitCode == null) kb.kill();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});

async function exercise(p, snap) {
  const click = (selector) => p.locator(selector).first().click();
  const text = (sel) => p.locator(sel).textContent();
  const fill = (s, v) => p.locator(s).fill(v);
  const key = (r, c) => p.locator('#board .tile[data-r="' + r + '"][data-c="' + c + '"]');
  const doc = () => JSON.parse(fs.readFileSync(path.join(dir, "layouts", "review.json"), "utf8"));
  assert.equal(await p.locator(".layout").count(), 4);
  await click("#create");
  await fill("#newId", "review");
  await fill("#newName", "代码审查");
  await click("#acceptNew");
  await fill("#label", "TTS");
  await click("#key");
  await p.keyboard.type("ctrl");
  assert.equal(await p.locator("#key-options .key-option").count(), 3);
  await snap("search-ctrl");
  await fill("#key", "右 Ctrl");
  await p.keyboard.press("Enter");
  assert.equal(await p.inputValue("#key"), "RCtrl");
  assert.equal(await p.inputValue("#label"), "TTS");
  await fill("#key", "unknown");
  await p.keyboard.press("Escape");
  assert.equal(await p.inputValue("#key"), "RCtrl");
  await fill("#key", "右alt");
  await click("#key-options .key-option");
  assert.equal(await p.inputValue("#key"), "RAlt");
  await click("#record");
  await p.keyboard.press("ControlRight");
  assert.equal(await p.inputValue("#key"), "RCtrl");
  await fill("#key", "回车");
  await p.keyboard.press("Enter");
  await fill("#label", "Esc");
  await fill("#key", "escape");
  await p.keyboard.press("Enter");
  await click("[data-add=combo]");
  await click("#chips button:has-text('RCtrl')");
  assert.match(await text("#record"), /RCtrl \+ C/);
  await fill("#comboKey", "pgdn");
  await p.keyboard.press("Enter");
  assert.equal(await p.inputValue("#comboKey"), "PageDown");
  await click("#record");
  await p.keyboard.press("ControlRight+ShiftLeft+p");
  assert.match(await text("#record"), /RCtrl \+ LShift \+ P/);
  await fill("#label", "命令面板");
  await click('.swatch[title="#7eb6ff"]');
  await fill("#weight", "1.6");
  await p.keyboard.press("Tab");
  await click("#addRow");
  await click("[data-add=text]");
  await fill("#text", "继续开发 🦀");
  await fill("#label", "继续");
  await click("[data-add=action]");
  await p.selectOption("#action", "layout:mini");
  await fill("#label", "小键盘");
  console.log("created keys");
  const from = await key(0, 0).boundingBox(),
    to = await key(1, 2).boundingBox();
  await p.mouse.move(from.x + 18, from.y + 18);
  await p.mouse.down();
  await p.mouse.move(to.x + to.width - 18, to.y + 16, { steps: 9 });
  await p.mouse.up();
  assert.equal(await key(1, 3).innerText(), "Esc");
  await click("#undo");
  assert.equal(await key(0, 0).innerText(), "Esc");
  await click("#redo");
  await click("#copyKey");
  await click("#remove");
  await click("#preview");
  await click("#sample .tile");
  console.log("preview", await text("#demo"));
  await snap("preview04");
  await click("#closePreview");
  await click("#apply");
  await delay(750);
  console.log("save response", await text("#status"));
  assert.match(await text("#status"), /已保存并切换/);
  assert.deepEqual(doc().rows[0][0], {
    label: "命令面板",
    combo: ["RCtrl", "LShift", "P"],
    width: 1.6,
    color: "#7eb6ff",
  });
  assert.equal(doc().rows[1][1].text, "继续开发 🦀");
  assert.equal(doc().rows[1][2].action, "layout:mini");
  const settings = JSON.parse(fs.readFileSync(path.join(dir, "settings.json"), "utf8"));
  assert.equal(Object.values(settings.profiles).at(-1).layout, "review");
  await click("#refresh");
  await delay(100);
  await key(1, 1).click();
  assert.equal(await p.inputValue("#text"), "继续开发 🦀");
  await fill("#label", "前进");
  await click("#save");
  await delay(300);
  assert.equal(doc().rows[1][1].label, "前进");
  const changed = doc();
  changed.name = "新版本";
  fs.writeFileSync(path.join(dir, "layouts", "review.json"), JSON.stringify(changed));
  await fill("#label", "改名");
  await click("#save");
  await delay(200);
  assert.match(await text("#status"), /修改/);
  assert.equal(doc().name, "新版本");
  await click("#clone");
  await click("#acceptNew");
  await click("#save");
  await delay(250);
  console.log("conflict & clone", await text("#status"));
  await p.setInputFiles("#file", path.join(dir, "layouts", "mini.json"));
  await p.locator("#acceptNew").waitFor();
  await fill("#newId", "mini-import");
  await click("#acceptNew");
  await click("#save");
  await delay(250);
  assert.ok(fs.existsSync(path.join(dir, "layouts", "mini-import.json")));
  await p.setViewportSize({ width: 390, height: 840 });
  await delay(200);
  console.log("mobile", await p.evaluate(() => [document.documentElement.scrollWidth, innerWidth]));
  await snap("small04");
  assert.ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  console.log("ALL PASS");
}
