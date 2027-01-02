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
    await p.setViewportSize({ width: 1280, height: 900 });
    await snap("studio");
    await p.locator("#board .tile").filter({ hasText: "思考" }).click();
    assert.equal(await p.inputValue("#kind"), "sequence");
    assert.equal(await p.inputValue("#text"), "/model");
    await p.mouse.move(2, 2);
    await snap("model-sequence");
    await checkLayoutHover(p);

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

async function checkLayoutHover(p) {
  const geometry = () =>
    p.locator("#layouts .layout, #layouts .more, #create").evaluateAll((buttons) =>
      buttons.map((button) => {
        const { x, y, width, height } = button.getBoundingClientRect();
        return [x, y, width, height];
      }),
    );
  for (const height of [520, 720, 800]) {
    await p.setViewportSize({ width: 1024, height });
    await p.mouse.move(2, 2);
    const before = await geometry();
    for (const button of await p.locator("#layouts .layout, #layouts .more").all()) {
      // Locator.hover() can scroll the sidebar before moving the pointer.
      const box = await button.boundingBox();
      for (const offset of [0, 1, -1]) {
        await p.mouse.move(box.x + box.width / 2 + offset, box.y + box.height / 2);
        if (await button.evaluate((el) => el.matches(":hover"))) break;
      }
      await p.waitForFunction((el) => el.matches(":hover"), await button.elementHandle());
      assert.deepEqual(await geometry(), before, "Layout list moved on hover at height " + height);
    }
  }
  // Keep the desktop drag tests independent of the host window size.
  await p.setViewportSize({ width: 1024, height: 720 });
  console.log("layout hover passed");
}

async function exercise(p, snap) {
  const click = (selector) => p.locator(selector).first().click();
  const text = (sel) => p.locator(sel).textContent();
  const fill = (s, v) => p.locator(s).fill(v);
  const key = (r, c) => p.locator('#board .tile[data-r="' + r + '"][data-c="' + c + '"]');
  const doc = () => JSON.parse(fs.readFileSync(path.join(dir, "layouts", "review.json"), "utf8"));
  assert.equal(await p.locator(".layout").count(), 2);
  const file = (id) => path.join(dir, "layouts", id + ".json");
  const row = (id) => p.locator('.layoutRow:has(.layout[title="' + id + '.json"])');
  const menu = async (id, context = false) => {
    if (context) await row(id).locator(".layout").click({ button: "right" });
    else await row(id).locator(".more").click();
    await p.locator("#layoutMenu").waitFor();
    assert.match(await text("#menuName"), new RegExp(id + "[.]json"));
  };
  const waitStatus = (fragment) =>
    p.waitForFunction(
      (str) => document.querySelector("#status").textContent.includes(str),
      fragment,
    );
  assert.equal(await text("#filename"), "codex.json");
  assert.equal(await p.locator("#board .tile").count(), 17);
  // Add user layouts to exercise imports and cross-layout deletion checks.
  const fixture = (name, button) => JSON.stringify({
    name, width: 0.6, opacity: 1, rows: [[button]],
  });
  fs.writeFileSync(file("mini"), fixture("Mini", { label: "Esc", key: "Escape" }));
  fs.writeFileSync(file("custom"), fixture("Custom", { label: "Go", action: "layout:classic" }));
  await click("#refresh");
  await row("custom").waitFor();
  await menu("classic", true);
  await snap("layout-menu");
  await click("#deleteLayout");
  await waitStatus("custom.json");
  assert.equal(await p.locator("#deleteDialog").isVisible(), false);
  assert.ok(fs.existsSync(file("classic")));
  await menu("mini");
  await click("#deleteLayout");
  await p.locator("#deleteDialog").waitFor();
  assert.match(await text("#deleteHelp"), /手势/);
  await p.keyboard.press("Escape");
  assert.ok(fs.existsSync(file("mini")));
  await click("#create");
  await fill("#newId", "scratch");
  await click("#acceptNew");
  await menu("scratch");
  await click("#deleteLayout");
  await p.locator("#deleteDialog").waitFor();
  assert.match(await text("#deleteTitle"), /草稿/);
  await click("#acceptDelete");
  assert.equal(await p.locator(".layout").count(), 4);
  assert.ok(!fs.existsSync(file("scratch")));
  await row("codex").locator(".layout").click();
  await menu("custom");
  await click("#renameLayout");
  await fill("#renameName", "快捷操作");
  await p.keyboard.press("Enter");
  await waitStatus("已重命名");
  assert.equal(JSON.parse(fs.readFileSync(file("custom"), "utf8")).name, "快捷操作");
  assert.equal(await text("#filename"), "codex.json");
  await menu("custom", true);
  await click("#duplicateLayout");
  assert.equal(await p.inputValue("#newId"), "custom-copy");
  await click("#acceptNew");
  await menu("custom-copy");
  await click("#renameLayout");
  await fill("#renameName", "待保存");
  await click("#acceptRename");
  assert.equal(await p.inputValue("#name"), "待保存");
  assert.ok(!fs.existsSync(file("custom-copy")));
  await click("#save");
  await waitStatus("已保存 custom-copy.json");
  await menu("custom-copy");
  await click("#deleteLayout");
  await snap("layout-delete");
  await click("#cancelDelete");
  assert.ok(fs.existsSync(file("custom-copy")));
  await menu("custom-copy");
  await click("#deleteLayout");
  await p.locator("#deleteDialog").waitFor();
  const external = fs.readFileSync(file("custom-copy"), "utf8") + "\n";
  fs.writeFileSync(file("custom-copy"), external);
  await click("#acceptDelete");
  await waitStatus("外部修改");
  assert.equal(fs.readFileSync(file("custom-copy"), "utf8"), external);
  await click("#refresh");
  await menu("custom-copy");
  await click("#deleteLayout");
  await click("#acceptDelete");
  await waitStatus("已移除并备份");
  assert.ok(!fs.existsSync(file("custom-copy")));
  assert.equal(await p.locator(".layout").count(), 4);
  assert.equal(await text("#filename"), "codex.json");
  const backups = path.join(dir, "layout-backups");
  const deleted = fs.readdirSync(backups).find((name) => name.startsWith("deleted-"));
  assert.equal(fs.readFileSync(path.join(backups, deleted, "custom-copy.json"), "utf8"), external);
  console.log("layout management passed");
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
  await click("[data-add=sequence]");
  const step = (i) => p.locator(".sequence-row button").nth(i);
  assert.equal(await p.inputValue("#text"), "/model");
  assert.equal(await p.inputValue("#label"), "模型");
  await snap("sequence");
  await fill("#text", "/status");
  await step(1).click();
  await fill("#delay", "0");
  await click("#save");
  await waitStatus("延时范围");
  assert.equal(await text("#state"), "未保存");
  await fill("#delay", "350");
  await step(2).click();
  await click("#addStep");
  await p.selectOption("#stepKind", "combo");
  await click("#record");
  await p.keyboard.press("ControlLeft+k");
  assert.equal(await p.inputValue("#label"), "模型");
  assert.match(await step(3).innerText(), /LCtrl \+ K/);
  await click("#stepUp");
  assert.match(await step(2).innerText(), /LCtrl/);
  await click("#removeStep");
  assert.match(await step(2).innerText(), /Enter$/);
  await click("#undo");
  await p.locator(".step-list").scrollIntoViewIfNeeded();
  const handle = await p.locator(".step-grip").nth(2).boundingBox();
  const dest = await step(3).boundingBox();
  await p.mouse.move(handle.x + 8, handle.y + 12);
  await p.mouse.down();
  await p.mouse.move(dest.x + 8, dest.y + 12, { steps: 5 });
  await p.locator(".sequence-row:nth-child(4).below").waitFor();
  await p.mouse.up();
  assert.match(await step(3).innerText(), /LCtrl/);
  await click("#preview");
  await click("#sample .tile[data-c='1']");
  assert.match(await text("#demo"), /\/status → 等待 350 ms → Enter → LCtrl \+ K/);
  await click("#closePreview");
  await click("#save");
  await p.waitForFunction(() => document.getElementById("state").textContent === "已保存");
  assert.deepEqual(JSON.parse(fs.readFileSync(file("mini-import"), "utf8")).rows[0][1].sequence, [
    { text: "/status" },
    { delay: 350 },
    { key: "Enter" },
    { combo: ["LCtrl", "K"] },
  ]);
  await click("#refresh");
  await p.waitForFunction(() => document.querySelector("#kind").value === "key");
  await key(0, 1).click();
  assert.equal(await p.inputValue("#text"), "/status");
  console.log("sequence editor passed");
  await p.setViewportSize({ width: 390, height: 840 });
  await delay(200);
  console.log("mobile", await p.evaluate(() => [document.documentElement.scrollWidth, innerWidth]));
  await snap("small04");
  assert.ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await fill("#label", "保留未保存修改");
  await menu("custom");
  await snap("layout-menu-small");
  const box = await p.locator("#layoutMenu").boundingBox();
  assert.ok(box.x >= 0 && box.x + box.width <= 390 && box.y >= 0 && box.y + box.height <= 840);
  await click("#deleteLayout");
  await click("#acceptDelete");
  await waitStatus("已移除并备份 custom.json");
  assert.equal(await p.inputValue("#label"), "保留未保存修改");
  assert.equal(await text("#state"), "未保存");
  assert.ok(!fs.existsSync(file("custom")));
  console.log("ALL PASS");
}
