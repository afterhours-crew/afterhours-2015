"use strict";

const byId = id => document.getElementById(id);
const groupNames = { baseline: "Previously verified", other: "Other specs", selected: "Selected files" };
const statusNames = { draft: "Draft", approved: "Approved", invalid: "Invalid" };
const bookmarkKey = "afterhours.spec-review.v1";
let files = [];
let token = "";
let group = "";
let path = "";
let current = null;
let loading = false;
let approving = false;
let requestNumber = 0;
let saved = {};
try { saved = JSON.parse(localStorage.getItem(bookmarkKey)) || {}; } catch { /* Optional bookmark. */ }

function remember() {
  saved = { ...saved, group, paths: { ...saved.paths, [group]: path } };
  if (group === "selected") saved.selection = queue().map(file => file.path);
  try { localStorage.setItem(bookmarkKey, JSON.stringify(saved)); } catch { /* Reading still works. */ }
}

function startFile(items) {
  const sameQueue = group !== "selected" || JSON.stringify(saved.selection) === JSON.stringify(items.map(file => file.path));
  const bookmark = sameQueue && items.find(file => file.path === saved.paths?.[group]);
  if (group === "selected") return bookmark || items[0];
  return bookmark || items.find(file => file.status === "draft") || items[0];
}

async function api(url, options = {}) {
  const response = await fetch(url, { cache: "no-store", ...options });
  const result = await response.json();
  if (!response.ok) {
    const error = new Error(result.error || "The local reviewer could not complete this request.");
    error.status = response.status;
    throw error;
  }
  return result;
}

function notice(message = "", kind = "", retry = false) {
  const box = byId("notice");
  box.replaceChildren(message);
  box.dataset.kind = kind;
  if (retry) {
    const button = document.createElement("button");
    button.textContent = "Reload";
    button.addEventListener("click", () => loadQueue(path));
    box.append(button);
  }
}

function queue() { return files.filter(file => file.group === group); }

function nextDraft() {
  const items = queue();
  const i = items.findIndex(file => file.path === path);
  return [...items.slice(i + 1), ...items.slice(0, i)].find(file => file.status === "draft");
}

function controls() {
  const items = queue();
  const index = items.findIndex(file => file.path === path);
  const approved = items.filter(file => file.status === "approved").length;
  byId("progress-count").textContent = approved + " of " + items.length + " approved";
  byId("progress").max = items.length || 1;
  byId("progress").value = approved;
  byId("position").textContent = index >= 0 ? "File " + (index + 1) + " of " + items.length : "";
  byId("previous").disabled = approving || loading || index <= 0;
  byId("next").disabled = approving || loading || index < 0 || index >= items.length - 1;
  byId("skip").disabled = approving || loading || !current || !nextDraft();
  byId("approve").disabled = approving || loading || current?.status !== "draft";
  byId("approve").textContent = approving ? "Approving…" : "Approve this file";
  byId("scope").disabled = approving || !byId("scope").options.length || byId("scope").options.length === 1;
  byId("review-state").textContent = current ? current.scenarios + (current.scenarios === 1 ? " scenario" : " scenarios") + " in this file" : "";
  byId("reader").setAttribute("aria-busy", String(loading));
}

function showQueue(open) {
  document.body.classList.toggle("queue-open", open);
  byId("queue-toggle").setAttribute("aria-expanded", String(open));
  byId("queue-toggle").textContent = open ? "Back to file" : "Files";
}

function renderQueue() {
  const nav = byId("file-list");
  const fragment = document.createDocumentFragment();
  let selected;
  for (const file of queue()) {
    const row = document.createElement("button");
    row.className = "file-row";
    row.title = file.path;
    row.setAttribute("aria-label", file.title + ", " + statusNames[file.status] + ", " + file.path);
    if (file.path === path) {
      row.setAttribute("aria-current", "page");
      selected = row;
    }
    const icon = document.createElement("span");
    icon.className = "file-icon " + file.status;
    icon.setAttribute("aria-hidden", "true");
    icon.textContent = { draft: "○", approved: "✓", invalid: "!" }[file.status];
    row.append(icon, document.createTextNode(file.title));
    row.addEventListener("click", () => { if (!approving) openFile(file.path); });
    fragment.append(row);
  }
  nav.replaceChildren(fragment);
  if (selected) {
    const item = selected.getBoundingClientRect();
    const box = nav.getBoundingClientRect();
    if (item.top < box.top) nav.scrollTop += item.top - box.top;
    else if (item.bottom > box.bottom) nav.scrollTop += item.bottom - box.bottom;
  }
  controls();
}

function span(cls, text) {
  const element = document.createElement("span");
  element.className = cls;
  element.textContent = text;
  return element;
}

function colorValues(line, text) {
  // Keep the text verbatim, including leading indentation and table spacing.
  const values = /("[^"]*"|<[^<>]+>|\b\d+(?:\.\d+)?\b)/g;
  let previous = 0;
  for (const match of text.matchAll(values)) {
    line.append(text.slice(previous, match.index), span("value", match[0]));
    previous = match.index + match[0].length;
  }
  line.append(text.slice(previous));
}

function sourceDetails(id, notes, references) {
  const panel = document.createElement("details");
  panel.className = "scenario-sources";
  const summary = document.createElement("summary");
  summary.textContent = "Sources";
  summary.setAttribute("aria-label", "Sources for " + id);
  panel.append(summary);
  const links = document.createElement("dl");
  for (const [kind, title] of [["implementation", "Implementation"], ["test", "Executable test"], ["release", "Release guide"]]) {
    const items = references?.[kind] || [];
    if (!items.length) continue;
    const term = document.createElement("dt");
    term.textContent = title;
    const list = document.createElement("dd");
    for (const item of items) {
      const link = document.createElement("a");
      link.textContent = item.label;
      link.href = item.url;
      link.target = "_blank";
      link.rel = "noopener noreferrer";
      list.append(link);
    }
    links.append(term, list);
  }
  if (notes.length) {
    const term = document.createElement("dt");
    term.textContent = "Evidence note";
    const note = document.createElement("dd");
    note.className = "evidence-label";
    const text = notes.join(" ");
    // A linked guide already identifies the correct revision and lines.
    const bareLines = /^(Evidence \[[^\]]+\]:\s*)Lines? \d+(?:[–-]\d+)?(?:(?:,\s*| and )\d+(?:[–-]\d+)?)*\.\s*/;
    note.textContent = references?.release?.length ? text.replace(bareLines, "$1") : text;
    links.append(term, note);
  }
  panel.append(links);
  return panel;
}

function showSource(file) {
  const text = file.source;
  const rawMode = byId("raw-mode").checked;
  byId("source").classList.toggle("raw", rawMode);
  const fragment = document.createDocumentFragment();
  const jump = byId("jump");
  jump.replaceChildren(new Option("Jump to scenario…", ""));
  // Keep the line terminators in the source so selecting or copying preserves the file.
  const lines = text.match(/[^\r\n]*(?:\r\n|\r|\n)|[^\r\n]+$/g) || [];
  let details = null;
  let notes = [];
  for (const [i, raw] of lines.entries()) {
    const line = span("source-line", "");
    line.dataset.line = i + 1;
    const value = raw.replace(/[\r\n]+$/, "");
    const keyword = /^(\s*)(Feature:|Scenario Outline:|Scenario Template:|Scenario:|Background:|Rule:|Examples:|Given\b|When\b|Then\b|And\b|But\b|\*)/.exec(value);
    if (!rawMode) {
      if (/^\s*#/.test(value)) {
        // Comments directly above the tag belong to that scenario.
        notes.push(value.replace(/^\s*#\s?/, ""));
        continue;
      }
      if (/^\s*@/.test(value)) {
        if (details) fragment.append(details);
        const id = value.trim().slice(1);
        const refs = file.references?.[id];
        details = notes.length || refs ? sourceDetails(id, notes, refs) : null;
      }
      notes = [];
    }
    if (/^\s*#/.test(value)) {
      line.classList.add("comment");
      const evidence = /^(\s*#\s*(?:Evidence\s*)?\[[^\]]+\])/.exec(value);
      if (evidence) line.append(span("evidence-label", evidence[1]), value.slice(evidence[0].length));
      else line.append(value);
    } else if (keyword) {
      const [, indent, word] = keyword;
      const body = value.slice(keyword[0].length);
      if (word.startsWith("Scenario")) {
        line.classList.add("scenario");
        line.id = "scenario-" + i;
        line.tabIndex = -1;
        jump.add(new Option(body.trim(), line.id));
      } else if (word.endsWith(":")) {
        line.classList.add("section");
      }
      const style = word === "When" ? "keyword action" : word === "Then" ? "keyword then" : "keyword";
      line.append(indent, span(style, word));
      colorValues(line, body);
    } else {
      if (/^\s*@/.test(value)) line.classList.add("tag");
      if (/^\s*\|/.test(value)) line.classList.add("table");
      colorValues(line, value);
    }
    line.append(raw.slice(value.length));
    fragment.append(line);
  }
  if (details) fragment.append(details);
  byId("source").replaceChildren(fragment);
  byId("jump-wrap").hidden = jump.options.length <= 1;
}

function showDetail(file) {
  current = file;
  files = files.map(item => item.path === file.path ? { ...item, title: file.title, status: file.status, scenarios: file.scenarios } : item);
  byId("file-title").textContent = file.title;
  byId("area").textContent = file.area;
  byId("status").textContent = statusNames[file.status];
  byId("status").dataset.status = file.status;
  byId("file-path").textContent = file.path;
  byId("document").hidden = false;
  showSource(file);
}

async function openFile(wanted, message = "", kind = "", focus = true) {
  if (approving) return;
  const number = ++requestNumber;
  const item = files.find(file => file.path === wanted);
  if (!item) return;
  path = wanted;
  group = item.group;
  remember();
  showQueue(false);
  current = null;
  loading = true;
  byId("document").hidden = true;
  byId("area").textContent = item.area;
  byId("status").textContent = "";
  byId("file-title").textContent = item.title;
  byId("reader").scrollTop = 0;
  notice(message, kind);
  renderQueue();
  if (focus) byId("file-title").focus({ preventScroll: true });
  try {
    const detail = await api("/api/spec?path=" + encodeURIComponent(wanted));
    if (number !== requestNumber) return;
    showDetail(detail);
    if (detail.errors?.length) notice(detail.errors.join(" · "), "error");
  } catch (error) {
    if (number === requestNumber) notice(error.message, "error", true);
  } finally {
    if (number === requestNumber) { loading = false; renderQueue(); }
  }
}

async function loadQueue(preferred = "", message = "", kind = "") {
  const number = ++requestNumber;
  loading = true;
  current = null;
  controls();
  try {
    const data = await api("/api/specs");
    if (number !== requestNumber) return;
    files = data.specs;
    token = data.token;
    const groups = [...new Set(files.map(file => file.group))];
    byId("scope").replaceChildren(...groups.map(id => new Option(groupNames[id], id)));
    const chosen = files.find(file => file.path === preferred);
    group = chosen?.group || (groups.includes(saved.group) ? saved.group : groups[0]);
    byId("scope").value = group || "";
    const items = queue();
    const first = chosen || startFile(items);
    if (first) {
      await openFile(first.path, message, kind, Boolean(preferred));
    } else {
      path = "";
      byId("file-title").textContent = "No specs in this queue";
      byId("document").hidden = true;
      byId("status").textContent = "";
      byId("area").textContent = "";
      notice();
      renderQueue();
    }
  } catch (error) {
    if (number === requestNumber) notice(error.message, "error", true);
  } finally {
    if (number === requestNumber) { loading = false; controls(); }
  }
}

async function approveFile() {
  if (approving || loading || current?.status !== "draft") return;
  const reviewed = current;
  approving = true;
  controls();
  try {
    const result = await api("/api/approve", {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Review-Token": token },
      body: JSON.stringify({ path: reviewed.path, revision: reviewed.revision })
    });
    approving = false;
    showDetail(result);
    const next = nextDraft();
    const message = "Approved “" + reviewed.title + "”.";
    if (next) await openFile(next.path, message);
    else {
      const complete = queue().every(file => file.status === "approved");
      notice(message + (complete ? " All files in this queue are approved." : ""));
      byId("reader").scrollTop = 0;
      byId("file-title").focus({ preventScroll: true });
    }
  } catch (error) {
    approving = false;
    if ([403, 409, 422].includes(error.status)) {
      await loadQueue(reviewed.path, error.message + " Review the current file before approving.", "error");
    } else {
      current = null;
      notice(error.message, "error", true);
      byId("reader").scrollTop = 0;
    }
  } finally {
    approving = false;
    renderQueue();
  }
}

byId("queue-toggle").addEventListener("click", () => {
  if (!approving) showQueue(!document.body.classList.contains("queue-open"));
});
byId("scope").addEventListener("change", event => {
  group = event.target.value;
  const items = queue();
  const item = startFile(items);
  if (item) openFile(item.path);
});
byId("raw-mode").addEventListener("change", () => {
  if (current) showSource(current);
});
byId("jump").addEventListener("change", event => {
  const line = byId(event.target.value);
  if (line) { line.focus({ preventScroll: true }); line.scrollIntoView({ block: "start" }); }
  event.target.selectedIndex = 0;
});
for (const [id, delta] of [["previous", -1], ["next", 1]]) {
  byId(id).addEventListener("click", () => {
    const items = queue();
    const index = items.findIndex(file => file.path === path);
    if (items[index + delta]) openFile(items[index + delta].path);
  });
}
byId("skip").addEventListener("click", () => {
  const next = nextDraft();
  if (next) openFile(next.path);
});
byId("approve").addEventListener("click", approveFile);
loadQueue();
