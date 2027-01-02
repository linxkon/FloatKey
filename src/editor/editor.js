"use strict";
// The only native bridge handles layout files. Preview never invokes SendInput.
const $ = (id) => document.getElementById(id);
const make = (tag, text, cls) => {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (cls) node.className = cls;
  return node;
};
const art = {
  eye: "M2 12Q12 -3 22 12Q12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  save: "M4 3h13l4 4v14H3V3h1M8 3v6h8V3M7 21v-8h10v8",
  check: "M4 12l5 5L20 6",
  plus: "M12 5v14M5 12h14",
  close: "M5 5l14 14M19 5L5 19",
  refresh: "M20 10a8 8 0 1 0-1 7M20 4v6h-6",
  import: "M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5",
  export: "M12 15V3M7 8l5-5 5 5M4 16v5h16v-5",
  more: "M5 12h.2m6.8 0h.2m6.8 0h.2",
  edit: "M4 16 16 4q2-2 4 0t0 4L8 20l-5 1zM14 6l4 4",
  copy: "M8 8h13v13H8ZM4 16H3V3h13v1",
  undo: "M9 4 3 10l6 6M4 10h10q7 0 7 9",
  redo: "M15 4l6 6-6 6M20 10H10q-7 0-7 9",
  move: "M2 12h20m-4-4 4 4-4 4M6 8l-4 4 4 4M12 2v20m-4-4 4 4 4-4M8 6l4-4 4 4",
  key: "M2 5h20v14H2ZM6 9h1m4 0h1m4 0h1M7 14h10",
  combo: "M9 9H6a3 3 0 1 1 3-3v12a3 3 0 1 1-3-3h12a3 3 0 1 1-3 3V6a3 3 0 1 1 3 3Z",
  text: "M4 7V4h16v3M12 4v16m-4 0h8",
  up: "M5 12l7-7 7 7M12 5v14",
  down: "M5 12l7 7 7-7M12 19V5",
  sequence: "M3 5h2m4 0h12M3 12h2m4 0h12M3 19h2m4 0h12",
  bolt: "M14 2 4 14h7l-1 8 10-13h-7Z",
  trash: "M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7",
};
function icon(el, name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg"),
    path = document.createElementNS(ns, "path");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  path.setAttribute("d", art[name]);
  path.setAttribute("stroke", "currentColor");
  path.setAttribute("stroke-width", name === "more" ? "3.5" : "1.8");
  path.setAttribute("fill", "none");
  path.setAttribute("stroke-linejoin", "round");
  path.setAttribute("stroke-linecap", "round");
  svg.append(path);
  el.prepend(svg);
  if (el.title) el.setAttribute("aria-label", el.title);
}
document.querySelectorAll("[data-icon]").forEach((x) => icon(x, x.dataset.icon));
const pending = new Map();
let seq = 0,
  toastTimer;
function notify(msg, error = false) {
  clearTimeout(toastTimer);
  $("status").hidden = false;
  $("status").className = error ? "error" : "";
  $("status").textContent = msg;
  toastTimer = setTimeout(() => ($("status").hidden = true), error ? 7500 : 2800);
}
function rpc(op, args = {}) {
  return new Promise((resolve, reject) => {
    seq++;
    pending.set(seq, { resolve, reject });
    window.ipc.postMessage(JSON.stringify({ op, seq, ...args }));
  });
}
window.reply = (id, res) => {
  const task = pending.get(id);
  if (!task) return;
  pending.delete(id);
  if (res.error) task.reject(Error(res.error));
  else task.resolve(res.data);
};
let busy = false;
async function run(fn) {
  if (busy) return;
  busy = true;
  document.querySelector("main").inert = true;
  document.querySelector("header").inert = true;
  try {
    await fn();
  } catch (e) {
    notify(e.message, true);
  } finally {
    busy = false;
    document.querySelector("main").inert = false;
    document.querySelector("header").inert = false;
  }
}
const mods = ["Ctrl", "Alt", "Shift", "Win"];
const variants = mods.flatMap((m) => [m, "L" + m, "R" + m]);
const keys = [
  "Enter",
  "Escape",
  "Tab",
  "Space",
  "Backspace",
  "Delete",
  "Insert",
  "CapsLock",
  "Left",
  "Right",
  "Up",
  "Down",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789",
  ...Array.from({ length: 24 }, (_, i) => "F" + (i + 1)),
  ..."-=,.;/`[]\\'",
  ...variants,
];
const presets = {
  key: { label: "确认", key: "Enter" },
  combo: { label: "复制", combo: ["Ctrl", "C"] },
  text: { label: "文本", text: "继续执行" },
  sequence: { label: "模型", sequence: [{ text: "/model" }, { delay: 200 }, { key: "Enter" }] },
  action: { label: "收起", action: "hide" },
};
const palette = ["", "#62e6bf", "#7eb6ff", "#bca4ff", "#ffb974", "#ff888f"];
const clone = (x) => structuredClone(x);
const kind = (k) =>
  ["key", "combo", "text", "action", "sequence", "delay"].find((t) => k[t] != null);
function describe(k) {
  if (k.sequence) return k.sequence.map(describe).join(" → ");
  if (k.delay != null) return "等待 " + k.delay + " ms";
  if (k.combo) return k.combo.join(" + ");
  if (k.action) return actions().find((x) => x[0] === k.action)?.[1] || k.action;
  return k.text ?? k.key;
}
function actions() {
  const list = [
    ["hide", "收起键盘"],
    ["next", "下一布局"],
    ["settings", "打开设置"],
    ...variants.map((m) => ["mod:" + m, "修饰键 · " + m]),
  ];
  return list.concat(
    library().map((o) => ["layout:" + o.id, "切换到 " + o.doc.name + " (" + o.id + ")"]),
  );
}
let docs = [],
  id = "",
  doc = null,
  base = null,
  saved = "",
  dirty = false,
  ri = 0,
  ci = 0,
  stepIndex = 0,
  undo = [],
  redo = [],
  recording = false,
  drag = null;
const current = () => doc.rows[ri][ci];
const count = (d) => d.rows.reduce((n, row) => n + row.length, 0);
function library() {
  const options = docs.map((x) => (x.id === id ? { id, doc, base } : x));
  if (doc && !options.some((x) => x.id === id)) options.push({ id, doc, base });
  return options;
}
function snapshot() {
  return { doc: clone(doc), ri, ci, stepIndex };
}
function checkpoint() {
  if (undo.length >= 80) undo.shift();
  undo.push(snapshot());
  redo = [];
}
function change(fn) {
  checkpoint();
  fn();
  render();
}
function travel(from, to) {
  if (!from.length) return;
  to.push(snapshot());
  ({ doc, ri, ci, stepIndex } = from.pop());
  render();
}
function updateState() {
  const next = JSON.stringify(doc) !== saved;
  if (dirty !== next) {
    dirty = next;
    window.ipc.postMessage(JSON.stringify({ op: "dirty", value: dirty }));
  }
  $("state").textContent = dirty ? "未保存" : "已保存";
  $("state").className = dirty ? "dirty" : "";
  $("undo").disabled = !undo.length;
  $("redo").disabled = !redo.length;
  $("headline").textContent = doc.name || "未命名";
  $("stats").textContent = doc.rows.length + " 行 · " + count(doc) + " 键";
  $("filename").textContent = id + ".json";
}
function choose(o, isNew = false) {
  id = o.id;
  doc = clone(o.doc);
  base = o.base ?? null;
  saved = isNew ? "" : JSON.stringify(doc);
  ri = ci = stepIndex = 0;
  undo = [];
  redo = [];
  render();
}
function discard() {
  return !dirty || confirm("当前布局有未保存的修改，确定放弃？");
}
function refresh() {
  if (!discard()) return;
  run(async () => {
    const data = await rpc("catalog");
    docs = data.items;
    const item = docs.find((x) => x.id === (id || data.initial)) || docs[0];
    if (item) choose(item);
    else choose({ id: "custom", doc: blank() }, true);
    if (data.errors.length) notify("请先修复文件：" + data.errors.join(" / "), true);
  });
}
function blank() {
  return {
    name: "新布局",
    width: 0.72,
    height: 0.25,
    opacity: 0.94,
    rows: [
      [
        { label: "Esc", key: "Escape" },
        { label: "确认", key: "Enter", width: 1.5 },
      ],
    ],
  };
}
function renderLibrary() {
  $("layouts").replaceChildren();
  const entries = library();
  $("count").textContent = entries.length;
  for (const o of entries) {
    const row = make("div", null, "layoutRow" + (o.id === id ? " selected" : ""));
    const b = make("button", null, "layout");
    b.title = o.id + ".json";
    icon(b, "key");
    const name = o.doc.name || "未命名";
    b.append(make("strong", name), make("small", count(o.doc) + " 键"));
    b.setAttribute("aria-label", name + "，" + count(o.doc) + " 键");
    b.setAttribute("aria-current", String(o.id === id));
    b.onclick = () => {
      if (o.id !== id && discard()) choose(o);
    };
    const more = make("button", null, "icon more");
    more.title = name + " · 布局操作";
    more.setAttribute("aria-haspopup", "dialog");
    icon(more, "more");
    more.onclick = () => openMenu(o, more);
    row.oncontextmenu = (e) => {
      e.preventDefault();
      openMenu(o, more);
    };
    row.append(b, more);
    $("layouts").append(row);
  }
}
const menu = $("layoutMenu");
let target;
function openMenu(entry, anchor) {
  target = entry;
  $("menuName").textContent = (entry.doc.name || "未命名") + " · " + entry.id + ".json";
  const rect = anchor.getBoundingClientRect();
  menu.showModal();
  const left = Math.max(
    8,
    Math.min(innerWidth - menu.offsetWidth - 8, rect.right - menu.offsetWidth),
  );
  const top =
    rect.bottom + 4 + menu.offsetHeight <= innerHeight - 8
      ? rect.bottom + 4
      : Math.max(8, rect.top - menu.offsetHeight - 4);
  menu.style.left = left + "px";
  menu.style.top = top + "px";
}
menu.onclick = (e) => {
  if (e.target === menu) menu.close();
};
menu.onkeydown = (e) => {
  if (!["ArrowUp", "ArrowDown"].includes(e.key)) return;
  e.preventDefault();
  const options = [...menu.querySelectorAll("button")];
  options[
    (options.indexOf(document.activeElement) + (e.key === "ArrowUp" ? -1 : 1) + options.length) %
      options.length
  ].focus();
};
window.addEventListener("resize", () => {
  if (menu.open) menu.close();
});
$("renameLayout").onclick = () => {
  menu.close();
  $("renameName").value = target.doc.name;
  $("renameHelp").textContent = "保留文件名 " + target.id + ".json 和已有的布局跳转。";
  $("acceptRename").textContent = target.id === id && dirty ? "应用到草稿" : "保存名称";
  $("renameDialog").showModal();
  $("renameName").select();
};
$("cancelRename").onclick = () => $("renameDialog").close();
$("renameName").onkeydown = (e) => {
  if (e.key === "Enter" && !e.isComposing) {
    e.preventDefault();
    $("acceptRename").click();
  }
};
$("acceptRename").onclick = () => {
  const name = $("renameName").value.trim();
  if (!name) {
    $("renameHelp").textContent = "请填写显示名称";
    return;
  }
  $("renameDialog").close();
  if (name === target.doc.name) return;
  if (target.id === id && dirty) {
    change(() => {
      doc.name = name;
    });
    return notify("已更新草稿名称，请保存布局");
  }
  run(async () => {
    const next = { ...target.doc, name };
    const result = await rpc("save", { id: target.id, base: target.base, doc: next });
    const item = { id: target.id, base: result.base, doc: next };
    docs[docs.findIndex((o) => o.id === item.id)] = item;
    if (item.id === id) {
      checkpoint();
      doc = clone(next);
      base = result.base;
      saved = JSON.stringify(doc);
    }
    render();
    notify("已重命名为「" + name + "」");
  });
};
$("duplicateLayout").onclick = () => {
  menu.close();
  duplicate(target);
};
$("deleteLayout").onclick = () => {
  menu.close();
  run(async () => {
    const draftOnly = target.base == null;
    if (
      target.id !== id &&
      dirty &&
      doc.rows.some((row) => row.some((k) => k.action?.toLowerCase() === "layout:" + target.id))
    ) {
      return notify("当前布局「" + doc.name + "」有按键跳转到此布局，请先修改并保存", true);
    }
    if (!draftOnly) await rpc("checkDelete", { id: target.id, base: target.base });
    $("deleteTitle").textContent = draftOnly ? "丢弃布局草稿？" : "删除布局？";
    $("deleteTarget").textContent = (target.doc.name || "未命名") + " · " + target.id + ".json";
    $("deleteHelp").textContent = draftOnly
      ? "该布局尚未保存，丢弃后无法恢复。"
      : (target.id === id && dirty ? "未保存的修改将丢失。" : "") +
        (["codex", "mini", "classic"].includes(target.id)
          ? "指向此布局的快捷手势将失效，可在「设置 → 手势」中修改。"
          : "") +
        "文件会备份到 layout-backups，可通过「导入」恢复。";
    $("deleteDialog").showModal();
  });
};
$("cancelDelete").onclick = () => $("deleteDialog").close();
$("acceptDelete").onclick = () => {
  $("deleteDialog").close();
  run(async () => {
    const draftOnly = target.base == null;
    if (!draftOnly) await rpc("delete", { id: target.id, base: target.base });
    docs = docs.filter((o) => o.id !== target.id);
    if (target.id !== id) render();
    else if (docs.length) choose(docs[0]);
    else choose({ id: "custom", doc: blank() }, true);
    notify(draftOnly ? "已丢弃布局草稿" : "已移除并备份 " + target.id + ".json");
  });
};
function modelInput(el, edit, live) {
  let editing = false;
  el.oninput = () => {
    if (!editing) {
      checkpoint();
      editing = true;
    }
    edit(el.value);
    updateState();
    live?.();
  };
  el.onblur = () => {
    editing = false;
  };
  el.onchange = () => {
    editing = false;
  };
}
const specs = [
  ["width", "布局宽度", 20],
  ["height", "布局高度", 8],
  ["opacity", "不透明度", 20],
];
for (const [prop, title, min] of specs) {
  const label = make("label", title),
    out = make("output"),
    slider = make("input");
  slider.type = "range";
  slider.min = min;
  slider.max = 100;
  slider.id = prop;
  out.id = prop + "Val";
  label.append(out, slider);
  $("dimensions").append(label);
}
function render() {
  stopDrag();
  recording = false;
  updateState();
  renderLibrary();
  $("name").value = doc.name;
  modelInput(
    $("name"),
    (v) => (doc.name = v),
    () => {
      renderLibrary();
      draw();
    },
  );
  for (const [prop] of specs) {
    const slider = $(prop),
      out = $(prop + "Val");
    slider.value = Math.round((doc[prop] ?? 0.28) * 100);
    out.textContent = slider.value + "%";
    modelInput(
      slider,
      (v) => {
        doc[prop] = Number(v) / 100;
        out.textContent = v + "%";
      },
      draw,
    );
  }
  draw();
  inspector();
}
function keyStyle(k) {
  const color =
    k.color ||
    ((k.key || "").toLowerCase() === "enter"
      ? "#62e6bf"
      : k.key || k.combo
        ? "#29374d"
        : "#1b2a3b");
  const n = parseInt(color.slice(1), 16);
  const light = 299 * (n >> 16) + 587 * ((n >> 8) & 255) + 114 * (n & 255) >= 150000;
  return [color, light ? "#101827" : !k.color && !k.key && !k.combo ? "#69e6c1" : "#eff4ff"];
}
function draw(preview = false) {
  const board = preview ? $("sample") : $("board");
  board.replaceChildren();
  const bar = make("div", null, "bar");
  bar.append(make("span", "⋮⋮"), make("b", doc.name || "未命名"), make("span", "设置　收起"));
  board.append(bar);
  const max = Math.max(...doc.rows.map((row) => row.length));
  const available = board.parentNode.clientWidth;
  board.style.width =
    (preview
      ? Math.min(100, Math.max((100 * Math.min(310, available)) / available, doc.width * 100))
      : Math.min(100, 78 + doc.width * 30)) + "%";
  const width = board.clientWidth;
  const unit = (width - 62) / max;
  const gap = Math.max(2, Math.min(8, unit / 9));
  board.style.setProperty("--gap", gap + "px");
  board.style.gap = gap + "px";
  board.style.setProperty("--key-size", Math.max(10, Math.min(18, unit * 0.42)) + "px");
  board.style.setProperty(
    "--key-height",
    Math.max(
      37,
      Math.min(78, 320 / doc.rows.length - 6, ((doc.height ?? 0.28) * 850) / doc.rows.length),
    ) + "px",
  );
  if (preview) {
    const n = doc.rows.length;
    board.style.height =
      Math.min(
        50 + n * 88,
        Math.max((doc.height ?? 0.28) * board.parentNode.clientHeight, 50 + n * 52),
      ) + "px";
    board.style.opacity = Math.max(0.3, doc.opacity);
  }
  doc.rows.forEach((row, r) => {
    const line = make("div", null, "row");
    row.forEach((k, c) => {
      const tile = make(
        "button",
        null,
        "tile" + (!preview && r === ri && c === ci ? " selected" : ""),
      );
      tile.dataset.r = r;
      tile.dataset.c = c;
      tile.append(make("span", k.label || "…"));
      tile.title = k.label + " · " + describe(k);
      tile.style.flexGrow = k.width ?? 1;
      [tile.style.backgroundColor, tile.style.color] = keyStyle(k);
      if (preview) tile.onclick = () => ($("demo").textContent = tile.title);
      else {
        tile.onpointerdown = (e) => startDrag(e, r, c);
        tile.onclick = (e) => {
          if (e.detail === 0) select(r, c);
        };
      }
      line.append(tile);
    });
    board.append(line);
  });
  // Shrink dense rows without changing the relative width of each key.
  for (const tile of board.querySelectorAll(".tile")) {
    const text = tile.firstChild;
    if (text.scrollWidth > text.clientWidth)
      tile.style.fontSize =
        Math.max(
          8,
          (parseFloat(getComputedStyle(tile).fontSize) * text.clientWidth) / text.scrollWidth - 0.4,
        ) + "px";
  }
}
window.addEventListener("resize", () => {
  if (doc && !drag) {
    draw();
    if ($("previewDialog").open) draw(true);
  }
});
function select(r, c) {
  stepIndex = 0;
  ri = r;
  ci = c;
  draw();
  inspector();
}
function startDrag(e, r, c) {
  if (e.button !== 0 || drag || !e.isPrimary) return;
  const el = e.currentTarget;
  el.setPointerCapture(e.pointerId);
  drag = { r, c, el, x: e.clientX, y: e.clientY, pointer: e.pointerId };
}
function stopDrag() {
  if (!drag) return;
  drag.el.classList.remove("drag");
  drag.ghost?.remove();
  drag.hover?.classList.remove("left", "right");
  drag = null;
}
document.addEventListener("pointermove", (e) => {
  if (!drag || drag.pointer !== e.pointerId) return;
  if (!drag.ghost) {
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 6) return;
    drag.ghost = make("div", drag.el.textContent, "ghost");
    document.body.append(drag.ghost);
    drag.el.classList.add("drag");
  }
  drag.ghost.style.left = e.clientX + "px";
  drag.ghost.style.top = e.clientY + "px";
  const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest("#board .tile");
  drag.hover?.classList.remove("left", "right");
  drag.hover = hit;
  if (hit) {
    const box = hit.getBoundingClientRect();
    drag.after = e.clientX > box.left + box.width / 2;
    hit.classList.add(drag.after ? "right" : "left");
  }
});
document.addEventListener("pointercancel", stopDrag);
window.addEventListener("blur", stopDrag);
document.addEventListener("pointerup", (e) => {
  if (!drag || e.pointerId !== drag.pointer) return;
  const { r, c, hover, after, ghost } = drag;
  stopDrag();
  if (!ghost) return select(r, c);
  if (!hover) return;
  move(r, c, Number(hover.dataset.r), Number(hover.dataset.c) + Number(after));
});
function move(r, c, to, index) {
  if (r === to && index > c) index--;
  if (r === to && index === c) return;
  const dest = doc.rows[to];
  if (r !== to && dest.length >= 24) return notify("每行最多 24 个按键", true);
  change(() => {
    const [key] = doc.rows[r].splice(c, 1);
    dest.splice(index, 0, key);
    if (!doc.rows[r].length) doc.rows.splice(r, 1);
    ri = doc.rows.indexOf(dest);
    ci = index;
  });
}
function insert(k) {
  if (doc.rows[ri].length >= 24) return notify("每行最多 24 个按键，请添加一行", true);
  change(() => {
    stepIndex = 0;
    doc.rows[ri].splice(++ci, 0, clone(k));
  });
}
function remove() {
  if (count(doc) === 1) return notify("布局至少保留一个按键", true);
  change(() => {
    doc.rows[ri].splice(ci, 1);
    if (!doc.rows[ri].length) doc.rows.splice(ri, 1);
    ri = Math.min(ri, doc.rows.length - 1);
    ci = Math.min(ci, doc.rows[ri].length - 1);
  });
}

function field(title, tag, id) {
  const label = make("label", title),
    input = make(tag);
  input.id = id;
  label.append(input);
  $("binding").append(label);
  return input;
}
function choices(input, all, selected, fn) {
  for (const item of all) {
    const [value, label] = Array.isArray(item) ? item : [item, item];
    input.add(new Option(label, value));
  }
  if (!Array.from(input.options).some((o) => o.value === selected))
    input.add(new Option(selected, selected));
  input.value = selected;
  input.onchange = () => change(() => fn(input.value));
}

const aliases = {
  Enter: "回车 确认 return",
  Escape: "退出 取消 esc",
  Tab: "制表 换栏",
  Space: "空格 spacebar",
  Backspace: "退格 退回 bksp",
  Delete: "删除 del",
  Insert: "插入 ins",
  CapsLock: "大写锁定",
  Left: "左方向键 ←",
  Right: "右方向键 →",
  Up: "上方向键 ↑",
  Down: "下方向键 ↓",
  Home: "行首 开头",
  End: "行尾 结尾",
  PageUp: "上翻页 pgup",
  PageDown: "下翻页 pgdn",
  Ctrl: "控制 control",
  Alt: "交替 menu",
  Shift: "上档 换档",
  Win: "徽标 windows meta",
  RAlt: "altgr",
};
const normalize = (s) => s.toLowerCase().replace(/\s/g, "");
function matchesFor(key) {
  const base = mods.find((m) => key.endsWith(m) && key !== m);
  const names = [key, ...(aliases[key] || "").split(" ")];
  if (base) {
    const sides = key[0] === "L" ? ["左", "左侧", "left", "l"] : ["右", "右侧", "right", "r"];
    for (const word of [base, ...aliases[base].split(" ")]) {
      for (const side of sides) names.push(side + word, word + side);
    }
  }
  return names.filter(Boolean).map(normalize);
}
const keyIndex = keys.map((key) => ({ key, names: matchesFor(key) }));
let closeMenu = () => {};
function keyPicker(title, id, selected, commit) {
  const input = field(title, "input", id);
  input.value = selected;
  input.autocomplete = "off";
  input.spellcheck = false;
  input.placeholder = "输入键名搜索";
  input.setAttribute("role", "combobox");
  input.setAttribute("aria-autocomplete", "list");
  input.setAttribute("aria-expanded", "false");
  const list = make("div", null, "key-menu");
  list.id = id + "-options";
  list.hidden = true;
  list.setAttribute("role", "listbox");
  input.setAttribute("aria-controls", list.id);
  $("binding").append(list);
  const mark = make("span", "⌕", "search-mark");
  mark.setAttribute("aria-hidden", "true");
  input.parentNode.classList.add("key-search");
  input.parentNode.append(mark);
  let results = [],
    active = -1;
  function place() {
    if (list.hidden) return;
    const r = input.getBoundingClientRect();
    const above = r.top,
      below = innerHeight - r.bottom;
    const up = below < 220 && above > below;
    Object.assign(list.style, {
      width: r.width + "px",
      left: r.left + "px",
      maxHeight: Math.max(50, Math.min(270, (up ? above : below) - 12)) + "px",
      top: up ? "auto" : r.bottom + 4 + "px",
      bottom: up ? innerHeight - r.top + 4 + "px" : "auto",
    });
  }
  function close() {
    input.value = selected;
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
    list.hidden = true;
    window.removeEventListener("resize", place);
    document.removeEventListener("scroll", place, true);
  }
  function chooseKey(key) {
    close();
    input.blur();
    if (key !== selected) change(() => commit(key));
  }
  function highlight(n) {
    if (!results.length) {
      input.removeAttribute("aria-activedescendant");
      return;
    }
    const old = list.children[active];
    if (old) old.classList.remove("highlight");
    active = (n + results.length) % results.length;
    const row = list.children[active];
    row.classList.add("highlight");
    input.setAttribute("aria-activedescendant", row.id);
    if (row.offsetTop < list.scrollTop) list.scrollTop = row.offsetTop;
    else if (row.offsetTop + row.offsetHeight > list.scrollTop + list.clientHeight)
      list.scrollTop = row.offsetTop + row.offsetHeight - list.clientHeight;
  }
  function filter(value) {
    const q = normalize(value);
    const rank = ({ names }) =>
      names.includes(q) ? 0 : names.some((x) => x.startsWith(q)) ? 1 : 2;
    results = keyIndex
      .filter((o) => o.names.some((x) => x.includes(q)))
      .sort((a, b) => rank(a) - rank(b))
      .map((o) => o.key);
    list.replaceChildren();
    list.scrollTop = 0;
    results.forEach((key, i) => {
      const option = make("div", key, "key-option");
      option.id = id + "-item-" + i;
      option.setAttribute("role", "option");
      option.setAttribute("aria-selected", key === selected);
      const base = mods.find((m) => key.endsWith(m) && key !== m);
      const hint = base
        ? (key[0] === "L" ? "左 " : "右 ") + base
        : (aliases[key] || "").split(" ")[0];
      option.append(make("small", hint));
      option.onmousedown = (e) => e.preventDefault();
      option.onclick = () => chooseKey(key);
      list.append(option);
    });
    if (!results.length) list.append(make("div", "没有匹配的按键", "empty"));
    place();
    active = -1;
    highlight(q ? 0 : Math.max(0, results.indexOf(selected)));
  }
  function open() {
    if (!list.hidden) return;
    closeMenu = close;
    list.hidden = false;
    input.setAttribute("aria-expanded", "true");
    input.value = "";
    window.addEventListener("resize", place);
    document.addEventListener("scroll", place, true);
    filter("");
  }
  input.onfocus = open;
  input.onclick = open;
  input.onblur = close;
  input.oninput = () => filter(input.value);
  input.onkeydown = (e) => {
    if (e.isComposing) return;
    if (!["ArrowUp", "ArrowDown", "Enter", "Escape"].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      input.blur();
      return;
    }
    open();
    if (e.key === "Enter") {
      if (results[active]) chooseKey(results[active]);
      return;
    }
    highlight(active + (e.key === "ArrowDown" ? 1 : -1));
  };
}
const held = new Set();
const stepTypes = [
  ["text", "文本"],
  ["key", "普通按键"],
  ["combo", "组合键"],
  ["delay", "延时"],
];
const stepDefaults = { text: "文本", key: "Enter", combo: ["Ctrl", "C"], delay: 200 };
const selectedBinding = () => current().sequence?.[stepIndex] ?? current();

function sequenceEditor(steps) {
  stepIndex = Math.min(stepIndex, steps.length - 1);
  const panel = make("div", null, "sequence-panel");
  const heading = make("div", null, "section-title");
  heading.append(make("strong", "执行顺序"), make("i"), make("small", steps.length + " / 32"));
  const list = make("div", null, "step-list");
  panel.append(heading, list);
  $("binding").append(panel);
  function moveStep(from, to) {
    if (from === to || to < 0 || to >= steps.length) return;
    change(() => {
      steps.splice(to, 0, steps.splice(from, 1)[0]);
      stepIndex = to;
    });
  }
  const rows = steps.map((step, i) => {
    const row = make("div", null, "sequence-row");
    const grip = make("span", "⋮⋮", "step-grip");
    grip.title = "拖动排序";
    const item = make("button");
    item.setAttribute("aria-pressed", i === stepIndex);
    item.append(make("small", i + 1), make("span", describe(step)));
    item.title = describe(step);
    item.onclick = () => {
      stepIndex = i;
      inspector();
    };
    row.append(grip, item);
    list.append(row);
    grip.onpointerdown = (e) => {
      if (e.button !== 0 || !e.isPrimary) return;
      grip.setPointerCapture(e.pointerId);
      row.classList.add("moving");
      let to = i;
      grip.onpointermove = (ev) => {
        if (ev.pointerId !== e.pointerId) return;
        const box = list.getBoundingClientRect();
        if (ev.clientY < box.top + 10) list.scrollTop -= 12;
        if (ev.clientY > box.bottom - 10) list.scrollTop += 12;
        rows[to].classList.remove("above", "below");
        const index = rows.findIndex((r) => ev.clientY < r.getBoundingClientRect().bottom);
        to = index < 0 ? steps.length - 1 : index;
        if (to !== i) rows[to].classList.add(to < i ? "above" : "below");
      };
      grip.onlostpointercapture = () => {
        row.classList.remove("moving");
        rows[to].classList.remove("above", "below");
        grip.onpointermove = grip.onpointerup = null;
      };
      grip.onpointerup = (ev) => {
        if (ev.pointerId === e.pointerId) moveStep(i, to);
      };
    };
    return row;
  });
  const active = rows[stepIndex];
  if (active.offsetTop + active.offsetHeight > list.clientHeight)
    list.scrollTop = active.offsetTop - list.clientHeight + active.offsetHeight;
  const toolbar = make("div", null, "step-tools");
  function tool(id, title, iconName, disabled, fn) {
    const b = make("button", iconName ? null : title);
    b.title = title;
    b.id = id;
    if (iconName) icon(b, iconName);
    b.disabled = disabled;
    b.onclick = fn;
    toolbar.append(b);
  }
  tool("addStep", "＋ 添加步骤", null, steps.length >= 32, () =>
    change(() => steps.splice(++stepIndex, 0, { key: "Enter" })),
  );
  tool("stepUp", "上移", "up", !stepIndex, () => moveStep(stepIndex, stepIndex - 1));
  tool("stepDown", "下移", "down", stepIndex === steps.length - 1, () =>
    moveStep(stepIndex, stepIndex + 1),
  );
  tool("removeStep", "删除步骤", "trash", steps.length === 1, () =>
    change(() => steps.splice(stepIndex, 1)),
  );
  panel.append(toolbar);
  const step = steps[stepIndex];
  choices(
    field("第 " + (stepIndex + 1) + " 步", "select", "stepKind"),
    stepTypes,
    kind(step),
    (type) => (steps[stepIndex] = { [type]: clone(stepDefaults[type]) }),
  );
  bindingEditor(step, () => {
    const b = active.querySelector("button");
    b.title = b.lastChild.textContent = describe(step);
    draw();
  });
  $("binding").append(
    make(
      "div",
      "发送到当前窗口。含 Enter 的序列可能直接提交输入，请先检查光标位置。",
      "sub sequence-tip",
    ),
  );
}

function bindingEditor(k, live) {
  const type = kind(k);
  if (type === "delay") {
    const input = field("延时（1–10000 毫秒）", "input", "delay");
    Object.assign(input, { type: "number", min: 1, max: 10000, step: 1, value: k.delay });
    modelInput(input, (s) => (k.delay = Number(s)), live);
  } else if (type === "text") {
    const input = field("输入内容", "input", "text");
    input.value = k.text;
    input.maxLength = 1024;
    input.placeholder = "单行文本";
    modelInput(input, (s) => (k.text = s), live);
  } else if (type === "action") {
    choices(field("动作", "select", "action"), actions(), k.action, (s) => (k.action = s));
  } else {
    if (type === "key") {
      keyPicker("按键", "key", k.key, (s) => {
        if (k.label === k.key || (k.label === "Esc" && k.key === "Escape")) k.label = s;
        k.key = s;
      });
    } else {
      keyPicker("主键", "comboKey", k.combo.at(-1), (s) => (k.combo[k.combo.length - 1] = s));
      const chips = make("div");
      chips.id = "chips";
      for (const label of ["通用", "左侧", "右侧"]) chips.append(make("small", label));
      for (const m of variants) {
        const index = k.combo.slice(0, -1).findIndex((x) => x.toLowerCase() === m.toLowerCase());
        const btn = make("button", m, index >= 0 ? "active" : "");
        btn.setAttribute("aria-pressed", index >= 0);
        btn.onclick = () => {
          const group = mods.find((v) => m.endsWith(v));
          const prefix = k.combo.slice(0, -1).filter((x) => {
            const name = variants.find((v) => v.toLowerCase() === x.toLowerCase());
            if (index >= 0) return name !== m;
            return !name || !name.endsWith(group) || (name !== group && m !== group);
          });
          if (index < 0) prefix.push(m);
          if (prefix.length > 7) return notify("组合键最多 8 个键", true);
          change(() => (k.combo = [...prefix, k.combo.at(-1)]));
        };
        chips.append(btn);
      }
      $("binding").append(chips);
    }
    const rec = make("button", "录制　" + describe(k));
    rec.id = "record";
    icon(rec, "combo");
    rec.onclick = () => {
      if (recording) {
        inspector();
        return;
      }
      held.clear();
      recording = true;
      rec.className = "recording";
      rec.textContent = "请按下快捷键 · 点此取消";
    };
    $("binding").append(rec);
  }
}

function inspector() {
  closeMenu();
  closeMenu = () => {};
  held.clear();
  recording = false;
  const k = current(),
    type = kind(k);
  $("position").textContent = "第 " + (ri + 1) + " 行 · " + (ci + 1) + " 列";
  $("label").value = k.label;
  modelInput($("label"), (s) => (k.label = s), draw);
  $("kind").value = type;
  $("binding").replaceChildren();
  $("kind").onchange = () =>
    change(() => {
      const newType = $("kind").value;
      stepIndex = 0;
      delete k[type];
      k[newType] = clone(presets[newType][newType]);
    });
  if (type === "sequence") sequenceEditor(k.sequence);
  else bindingEditor(k, draw);
  $("weight").value = k.width ?? 1;
  $("weight").onchange = () => width(Number($("weight").value));
  $("colors").replaceChildren();
  for (const hex of palette) {
    const swatch = make("button", hex ? "" : "↺", "swatch");
    swatch.title = hex || "恢复主题颜色";
    if (hex) swatch.style.backgroundColor = hex;
    if ((k.color ?? "").toLowerCase() === hex) swatch.classList.add("chosen");
    swatch.onclick = () =>
      change(() => {
        if (hex) k.color = hex;
        else delete k.color;
      });
    $("colors").append(swatch);
  }
  const picker = make("input");
  picker.type = "color";
  picker.id = "picker";
  picker.title = "自定义颜色";
  if (k.color && !palette.includes(k.color.toLowerCase())) picker.className = "chosen";
  picker.value = k.color || keyStyle(k)[0];
  picker.onchange = () => change(() => (k.color = picker.value));
  $("colors").append(picker);
  $("before").disabled = ci === 0;
  $("after").disabled = ci === doc.rows[ri].length - 1;
  $("remove").disabled = count(doc) === 1;
}
function width(n) {
  if (!Number.isFinite(n)) return;
  change(() => (current().width = Math.max(0.1, Math.min(20, Math.round(n * 10) / 10))));
}
const special = {
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  NumpadEnter: "Enter",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
};
function recordedMod(e) {
  const base = {
    Control: "Ctrl",
    Alt: "Alt",
    AltGraph: "Alt",
    Shift: "Shift",
    Meta: "Win",
    OS: "Win",
  };
  const match = /^(Control|Alt|Shift|Meta|OS)(Left|Right)$/.exec(e.code);
  if (match) return (match[2] === "Right" ? "R" : "L") + base[match[1]];
  if (!Object.hasOwn(base, e.key)) return null;
  return (e.location === 2 ? "R" : e.location === 1 ? "L" : "") + base[e.key];
}
function capture(e) {
  e.preventDefault();
  e.stopPropagation();
  if (e.repeat) return;
  const mod = recordedMod(e);
  if (mod) {
    held.add(mod);
    $("record").textContent = [...held].join(" + ") + " …";
    return;
  }
  const main = special[e.code] || e.code.replace(/^(Digit|Key)/, "");
  if (!keys.includes(main)) return notify("此键暂不支持，请换一个按键", true);
  const chord = [...held];
  mods.forEach((m, i) => {
    if ([e.ctrlKey, e.altKey, e.shiftKey, e.metaKey][i] && !chord.some((v) => v.endsWith(m)))
      chord.push(m);
  });
  chord.push(main);
  finishRecording(chord);
}
// A modifier released before a regular key is a valid binding on its own.
document.addEventListener(
  "keyup",
  (e) => {
    if (!recording || !held.has(recordedMod(e))) return;
    e.preventDefault();
    finishRecording([...held]);
  },
  true,
);
function finishRecording(chord) {
  if (chord.length > 8) {
    inspector();
    return notify("组合键最多 8 个键", true);
  }
  const main = chord.at(-1);
  const k = selectedBinding(),
    autoLabel = k.label === k.key || k.label === describe(k) || k.label === "Esc";
  change(() => {
    delete k[kind(k)];
    if (chord.length === 1) k.key = main;
    else k.combo = chord;
    if (
      k === current() &&
      (autoLabel || !k.label || Object.values(presets).some((o) => o.label === k.label))
    )
      k.label = chord.join("+");
  });
}
function save(apply = false) {
  if (!doc || !doc.name.trim()) return notify("请填写布局名称", true);
  run(async () => {
    const data = await rpc("save", { id, doc, base, apply });
    base = data.base;
    saved = JSON.stringify(doc);
    const entry = { id, base, doc: clone(doc) },
      i = docs.findIndex((o) => o.id === id);
    if (i < 0) docs.push(entry);
    else docs[i] = entry;
    updateState();
    renderLibrary();
    notify(
      !apply
        ? "已保存 " + id + ".json"
        : data.active
          ? "已保存并切换到 " + doc.name
          : "已保存，请启动悬浮键盘后切换布局",
    );
  });
}
let draft, copyCurrent;
function duplicate(entry) {
  create(
    { ...entry.doc, name: entry.doc.name + " 副本" },
    "另存副本",
    entry.id + "-copy",
    entry.id === id,
  );
}
function create(seed, title, suggestion, fromCurrent = false) {
  copyCurrent = fromCurrent;
  draft = clone(seed);
  $("newTitle").textContent = title;
  $("newName").value = seed.name;
  const stem =
    suggestion
      .toLowerCase()
      .replace(/[^a-z0-9_\u4e00-\u9fff-]/g, "-")
      .slice(0, 54) || "layout";
  let candidate = stem,
    i = 2;
  while (library().some((o) => o.id === candidate)) candidate = stem + "-" + i++;
  $("newId").value = candidate;
  $("newHelp").textContent = "可用中文、小写字母、数字、短横线和下划线";
  $("newDialog").showModal();
  $("newName").select();
}
$("acceptNew").onclick = () => {
  const next = $("newId").value.trim().toLowerCase(),
    name = $("newName").value.trim();
  if (
    !name ||
    !/^[a-z0-9_\u4e00-\u9fff-]{1,64}$/.test(next) ||
    /^(con|prn|aux|nul|com\d|lpt\d)$/.test(next)
  ) {
    $("newHelp").textContent = "请检查名称和文件名，不能包含空格或路径符号";
    return;
  }
  if (library().some((o) => o.id === next)) {
    $("newHelp").textContent = "该文件名已存在，请换一个";
    return;
  }
  if (!copyCurrent && !discard()) return;
  $("newDialog").close();
  draft.name = name;
  choose({ id: next, doc: draft }, true);
};
$("cancelNew").onclick = () => $("newDialog").close();
$("create").onclick = () => create(blank(), "新建布局", "layout");
$("clone").onclick = () => duplicate({ id, doc });
$("refresh").onclick = refresh;
$("save").onclick = () => save();
$("apply").onclick = () => save(true);
$("undo").onclick = () => travel(undo, redo);
$("redo").onclick = () => travel(redo, undo);
$("preview").onclick = () => {
  $("previewDialog").showModal();
  $("demo").textContent = "点击按键查看绑定，不会向系统发送输入";
  draw(true);
};
$("closePreview").onclick = () => $("previewDialog").close();
$("import").onclick = () => $("file").click();
$("file").onchange = () => {
  const file = $("file").files[0];
  $("file").value = "";
  if (!file) return;
  if (file.size > 2 * 1024 * 1024) return notify("布局文件不能超过 2 MiB", true);
  run(async () => {
    const result = await rpc("import", { raw: await file.text() });
    create(result, "导入布局", file.name.replace(/\.json$/i, ""));
  });
};
$("export").onclick = () =>
  run(async () => {
    const result = await rpc("export", { id, doc });
    if (result.exported) notify("已导出 JSON 布局");
  });
$("copyKey").onclick = () => insert(current());
$("remove").onclick = remove;
$("before").onclick = () => move(ri, ci, ri, ci - 1);
$("after").onclick = () => move(ri, ci, ri, ci + 2);
$("inc").onclick = () => width((current().width ?? 1) + 0.1);
$("dec").onclick = () => width((current().width ?? 1) - 0.1);
$("addRow").onclick = () => {
  if (doc.rows.length >= 12) return notify("最多支持 12 行", true);
  change(() => {
    doc.rows.splice(++ri, 0, [clone(presets.key)]);
    ci = 0;
  });
};
document
  .querySelectorAll("[data-add]")
  .forEach((b) => (b.onclick = () => insert(presets[b.dataset.add])));
document.addEventListener("focusin", (e) => {
  if (recording && e.target !== $("record")) {
    recording = false;
    const rec = $("record");
    if (rec) {
      rec.className = "";
      rec.textContent = "录制　" + describe(selectedBinding());
      icon(rec, "combo");
    }
  }
});
window.addEventListener("blur", () => {
  if (recording) inspector();
});
document.addEventListener(
  "keydown",
  (e) => {
    if (busy || e.isComposing || document.querySelector("dialog[open]")) return;
    if (recording) return capture(e);
    const key = e.key.toLowerCase();
    if (e.key === "F5" || (e.ctrlKey && key === "r")) {
      e.preventDefault();
      refresh();
      return;
    }
    if (e.ctrlKey && key === "s") {
      e.preventDefault();
      save();
      return;
    }
    if (e.target.matches("input,select")) return;
    if (e.ctrlKey && ["z", "y"].includes(key)) {
      e.preventDefault();
      $(key === "z" && !e.shiftKey ? "undo" : "redo").click();
    }
    if (e.key === "Delete" && doc && !e.target.closest("#layouts, .sequence-panel")) remove();
    if (e.key === "Escape") stopDrag();
  },
  true,
);
document.addEventListener("contextmenu", (e) => {
  if (!e.target.matches("input")) e.preventDefault();
});
for (const evt of ["dragover", "drop"]) document.addEventListener(evt, (e) => e.preventDefault());
refresh();
