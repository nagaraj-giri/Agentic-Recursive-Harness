/* ARH UI — talks to the embedded OSAR runtime through Tauri commands/events. */
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const state = {
  view: "chats",
  chats: JSON.parse(localStorage.getItem("arh.chats") || "[]"),
  chatId: null,
  mode: "chat",
  providers: [],
  defaultProvider: "",
  streaming: false,
  jobs: [],
  selectedJob: null,
  approvals: [],
  artifactJob: null,
};

/* ---------- tiny safe markdown ---------- */
function esc(s) { return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"); }
function md(src) {
  const blocks = [];
  let text = esc(src).replace(/```(\w*)\n?([\s\S]*?)```/g, (_, lang, code) => {
    blocks.push(`<pre><code>${code.replace(/\n$/, "")}</code></pre>`);
    return `\u0000B${blocks.length - 1}\u0000`;
  });
  text = text
    .replace(/`([^`\n]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|\W)\*([^*\n]+)\*(?=\W|$)/g, "$1<em>$2</em>")
    .replace(/\[([^\]]+)\]\((https?:[^)\s]+)\)/g, '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>')
    .replace(/^### (.*)$/gm, "<h3>$1</h3>")
    .replace(/^## (.*)$/gm, "<h2>$1</h2>")
    .replace(/^# (.*)$/gm, "<h1>$1</h1>")
    .replace(/^&gt; (.*)$/gm, "<blockquote>$1</blockquote>")
    .replace(/^\s*[-*] (.*)$/gm, "<li>$1</li>")
    .replace(/(<li>[\s\S]*?<\/li>)(?!\s*<li>)/g, "<ul>$1</ul>");
  text = text.split(/\n{2,}/).map((p) => {
    if (/^\s*<(h\d|ul|pre|blockquote)/.test(p) || p.includes("\u0000B")) return p;
    return `<p>${p.replace(/\n/g, "<br>")}</p>`;
  }).join("\n");
  return text.replace(/\u0000B(\d+)\u0000/g, (_, i) => blocks[+i]);
}

/* ---------- persistence ---------- */
function saveChats() { localStorage.setItem("arh.chats", JSON.stringify(state.chats.slice(0, 100))); }
function currentChat() { return state.chats.find((c) => c.id === state.chatId); }
function newChat() {
  const c = { id: "chat-" + Date.now().toString(36), title: "New chat", messages: [], provider: "", model: "" };
  state.chats.unshift(c);
  state.chatId = c.id;
  saveChats();
  renderChatList();
  renderMessages();
  $("chat-title").textContent = c.title;
}

/* ---------- rendering ---------- */
function renderChatList() {
  const el = $("chat-list");
  el.innerHTML = "";
  for (const c of state.chats) {
    const b = document.createElement("button");
    b.className = "chat-item" + (c.id === state.chatId ? " active" : "");
    b.textContent = c.title;
    b.onclick = () => { state.chatId = c.id; renderChatList(); renderMessages(); $("chat-title").textContent = c.title; syncProviderSelects(); };
    el.appendChild(b);
  }
}

function renderMessages() {
  const c = currentChat();
  const el = $("messages");
  el.innerHTML = "";
  if (!c || c.messages.length === 0) {
    el.innerHTML = `<div class="msg"><div class="empty" style="padding-top:12vh">
      <div style="font-family:var(--serif);font-size:26px;color:var(--text)">Where should we begin?</div>
      <div style="margin-top:8px">Chat streams from any provider. Switch to <b>Task</b> to run the full agent harness (plan → build → QA → deliver).</div>
    </div></div>`;
    return;
  }
  for (const m of c.messages) el.appendChild(msgEl(m));
  el.scrollTop = el.scrollHeight;
}

function msgEl(m) {
  const wrap = document.createElement("div");
  if (m.role === "user") {
    wrap.className = "msg msg-user";
    wrap.innerHTML = `<div class="bubble">${esc(m.content)}</div>`;
  } else if (m.role === "system") {
    wrap.className = "msg msg-system";
    wrap.innerHTML = `<div class="bubble">${esc(m.content)}</div>`;
  } else {
    wrap.className = "msg msg-assistant";
    const body = m.streaming ? md(m.content) + '<span class="cursor"></span>' : md(m.content);
    wrap.innerHTML = `<div class="role">${esc(m.label || "ARH")}</div><div class="md">${body}</div>` +
      (m.meta ? `<div class="msg-meta">${esc(m.meta)}</div>` : "");
  }
  return wrap;
}

function updateLastAssistant() {
  const c = currentChat();
  if (!c) return;
  const el = $("messages");
  const last = el.lastElementChild;
  const m = c.messages[c.messages.length - 1];
  if (last && m && m.role === "assistant") {
    const replacement = msgEl(m);
    el.replaceChild(replacement, last);
    el.scrollTop = el.scrollHeight;
  }
}

function appendMessage(m) {
  const c = currentChat();
  if (!c) return;
  c.messages.push(m);
  if (c.messages.length === 1 && m.role === "user") {
    c.title = m.content.slice(0, 48) + (m.content.length > 48 ? "…" : "");
    $("chat-title").textContent = c.title;
    renderChatList();
  }
  saveChats();
  $("messages").appendChild(msgEl(m));
  $("messages").scrollTop = $("messages").scrollHeight;
}

/* ---------- providers ---------- */
async function loadProviders() {
  const v = await invoke("list_providers");
  state.providers = v.providers || [];
  state.defaultProvider = v.default || "";
  $("default-provider-label").textContent = state.defaultProvider || "no provider";
  const sel = $("provider-select");
  const prev = sel.value;
  sel.innerHTML = `<option value="">default (${esc(state.defaultProvider || "none")})</option>` +
    state.providers.map((p) => `<option value="${esc(p.id)}">${esc(p.id)}${p.kind === "cli" ? " · subscription" : p.kind === "openai-compat" && !p.has_key && p.preset === "ollama" ? " · local" : ""}</option>`).join("");
  if (prev) sel.value = prev;
  renderProvidersTable();
}

function syncProviderSelects() {
  const c = currentChat();
  $("provider-select").value = c?.provider || "";
  loadModels();
}

async function loadModels() {
  const pid = $("provider-select").value || state.defaultProvider;
  const sel = $("model-select");
  sel.innerHTML = '<option value="">default model</option>';
  if (!pid) return;
  try {
    const models = await invoke("list_models", { provider: pid });
    for (const m of models) sel.innerHTML += `<option value="${esc(m.id)}">${esc(m.name || m.id)}</option>`;
    const c = currentChat();
    if (c?.model) sel.value = c.model;
  } catch (e) { /* provider may not list models */ }
}

/* ---------- chat / task send ---------- */
async function send() {
  const input = $("composer-input");
  const text = input.value.trim();
  if (!text || state.streaming) return;
  if (!state.chatId) newChat();
  const c = currentChat();
  c.provider = $("provider-select").value;
  c.model = $("model-select").value;
  input.value = "";
  appendMessage({ role: "user", content: text });

  if (state.mode === "task") {
    state.streaming = true;
    setComposerStatus("Submitting task to the harness…");
    try {
      const job = await invoke("submit_job", { text, agent: null, chat: c.id });
      appendMessage({ role: "system", content: `Task ${job.id} started — follow it in Jobs. Plan, progress and delivery post here.` });
      state.selectedJob = job.id;
      refreshJobs();
    } catch (e) {
      appendMessage({ role: "system", content: "Task failed to start: " + e });
    }
    state.streaming = false;
    setComposerStatus("");
    return;
  }

  state.streaming = true;
  $("send-btn").disabled = true;
  setComposerStatus("Thinking…");
  // snapshot history BEFORE adding the empty streaming placeholder — a trailing empty
  // assistant turn makes models continue the dialogue ("user"…) instead of answering
  const messages = c.messages.filter((m) => (m.role === "user" || m.role === "assistant") && m.content.trim()).map((m) => ({ role: m.role, content: m.content }));
  const assistant = { role: "assistant", content: "", streaming: true, label: c.provider || state.defaultProvider || "ARH" };
  appendMessage(assistant);
  try {
    await invoke("chat_stream", { chatId: c.id, messages, provider: c.provider || null, model: c.model || null });
  } catch (e) {
    assistant.streaming = false;
    assistant.content += "\n\n*Error: " + e + "*";
    updateLastAssistant();
    state.streaming = false;
    $("send-btn").disabled = false;
    setComposerStatus("");
  }
}

function setComposerStatus(t) { $("composer-status").textContent = t; }

/* ---------- jobs ---------- */
async function refreshJobs() {
  state.jobs = await invoke("list_jobs", { status: null, limit: 50 });
  renderJobsList();
  const active = state.jobs.filter((j) => !["done", "failed", "cancelled"].includes(j.status)).length;
  const badge = $("jobs-badge");
  badge.textContent = active;
  badge.classList.toggle("hidden", active === 0);
  if (state.selectedJob) renderJobDetail(state.selectedJob);
}

function renderJobsList() {
  const el = $("jobs-list");
  el.innerHTML = "";
  if (!state.jobs.length) { el.innerHTML = '<div class="empty">No jobs yet. Switch the composer to Task.</div>'; return; }
  for (const j of state.jobs) {
    const b = document.createElement("button");
    b.className = "job-item" + (j.id === state.selectedJob ? " active" : "");
    b.innerHTML = `<div class="ji-title">${esc(j.title || j.request)}</div>
      <div class="ji-sub"><span class="status ${j.status}">${j.status}</span><span>${new Date(j.created_at).toLocaleTimeString()}</span></div>`;
    b.onclick = () => { state.selectedJob = j.id; renderJobsList(); renderJobDetail(j.id); };
    el.appendChild(b);
  }
}

async function renderJobDetail(id) {
  const el = $("job-detail");
  let v;
  try { v = await invoke("job_view", { id }); } catch (e) { el.innerHTML = `<div class="empty">${esc(e)}</div>`; return; }
  const j = v.job;
  let html = `<div class="topbar-title" style="margin-bottom:6px">${esc(j.title || j.request)}</div>
    <div style="margin-bottom:12px"><span class="status ${j.status}">${j.status}</span>
    <span class="mode-hint">QA loops: ${j.qa_loops || 0}</span></div>`;
  if (j.plan?.acceptance?.length) {
    html += `<h3>Acceptance criteria</h3><ul class="md">` + j.plan.acceptance.map((a) => `<li>${esc(a)}</li>`).join("") + "</ul>";
  }
  for (const p of j.plan?.phases || []) {
    html += `<div class="phase"><span class="ph-name">${esc(p.name)}</span> <span class="ph-state">${esc(p.state || "")}</span>
      ${(p.steps || []).map((s) => `<div class="step-line">${esc(s.title)} — ${esc(s.state || "")}</div>`).join("")}</div>`;
  }
  if (v.files?.length) {
    html += `<h3>Artifacts</h3>` + v.files.map((f) => `<span class="file-chip" data-job="${j.id}" data-file="${esc(f)}">${esc(f)}</span>`).join("");
  }
  if (j.status === "waiting_user") {
    const w = j.waiting_for || "";
    if (w.startsWith("approval:")) {
      html += `<div class="reply-row"><span class="mode-hint">Waiting for approval — see the banner above.</span></div>`;
    } else {
      html += `<div class="reply-row"><input id="job-reply-input" placeholder="Answer the agent…" /><button class="send-btn" id="job-reply-btn">Reply</button></div>`;
    }
  }
  if (j.result) html += `<div class="job-result md">${md(j.result)}</div>`;
  el.innerHTML = html;
  el.querySelectorAll(".file-chip").forEach((chip) => {
    chip.onclick = () => openArtifact(chip.dataset.job, chip.dataset.file);
  });
  const rb = $("job-reply-btn");
  if (rb) rb.onclick = async () => {
    const t = $("job-reply-input").value.trim();
    if (!t) return;
    await invoke("reply_job", { id, text: t });
    refreshJobs();
  };
}

/* ---------- artifacts ---------- */
async function openArtifact(jobId, file) {
  state.artifactJob = jobId;
  $("artifacts").classList.remove("hidden");
  const v = await invoke("job_view", { id: jobId });
  const filesEl = $("artifact-files");
  filesEl.innerHTML = (v.files || []).map((f) => `<span class="file-chip" data-file="${esc(f)}">${esc(f)}</span>`).join("") || '<div class="empty">No files</div>';
  filesEl.querySelectorAll(".file-chip").forEach((chip) => { chip.onclick = () => previewArtifact(jobId, chip.dataset.file); });
  if (file) previewArtifact(jobId, file);
}

async function previewArtifact(jobId, file) {
  const el = $("artifact-preview");
  try {
    const v = await invoke("read_artifact", { jobId, path: file });
    const ext = (file.split(".").pop() || "").toLowerCase();
    const lower = file.toLowerCase();
    if (lower.endsWith(".echarts.json") || lower.endsWith(".chart.json")) {
      let option;
      try { option = JSON.parse(v.text); } catch (e) {
        el.innerHTML = `<div class="empty">Invalid chart JSON: ${esc(e.message || String(e))}</div>`;
        return;
      }
      el.innerHTML = `<div class="artifact-note">${esc(file)} · ECharts</div><iframe id="chart-frame" src="chart-viewer.html"></iframe>`;
      const frame = $("chart-frame");
      const send = () => { try { frame.contentWindow.postMessage({ type: "arh-chart-option", option }, "*"); } catch (e) {} };
      const onMsg = (ev) => {
        if (ev.data && ev.data.type === "arh-chart-viewer-ready") { send(); window.removeEventListener("message", onMsg); }
      };
      window.addEventListener("message", onMsg);
      frame.addEventListener("load", send);
    } else if (lower.endsWith(".slides.html")) {
      el.innerHTML = `<div class="artifact-note">${esc(file)} · slides — click inside, then arrow keys / wheel to navigate</div><iframe sandbox="allow-scripts" srcdoc="${esc(v.text)}"></iframe>`;
    } else if (["html", "htm"].includes(ext)) {
      el.innerHTML = `<div class="artifact-note">${esc(file)} · sandboxed live preview</div><iframe sandbox="allow-scripts" srcdoc="${esc(v.text)}"></iframe>`;
    } else if (["md", "markdown"].includes(ext)) {
      el.innerHTML = `<div class="artifact-note">${esc(file)}</div><div class="md">${md(v.text)}</div>`;
    } else if (ext === "svg") {
      el.innerHTML = `<div class="artifact-note">${esc(file)}</div><img alt="${esc(file)}" style="max-width:100%;background:#fff;border-radius:10px" src="data:image/svg+xml;utf8,${encodeURIComponent(v.text)}" />`;
    } else {
      el.innerHTML = `<div class="artifact-note">${esc(file)} · ${v.bytes} bytes</div><pre>${esc(v.text)}</pre>`;
    }
  } catch (e) {
    el.innerHTML = `<div class="empty">${esc(e)}</div>`;
  }
}

/* ---------- memory ---------- */
async function loadMemory(query) {
  const rows = query ? await invoke("search_memory", { query }) : await invoke("list_memory", { agent: null });
  const el = $("memory-list");
  el.innerHTML = rows.length ? "" : '<div class="empty">Nothing remembered yet. Agents save lessons here automatically; you can add facts too.</div>';
  for (const r of rows) {
    const d = document.createElement("div");
    d.className = "mem-item";
    d.innerHTML = `<div class="mem-text">${esc(r.text || "")}</div>
      <div class="mem-meta">${esc(r.agent_id || "shared")} · ${esc(r.source || "")} · ${r.at ? new Date(r.at).toLocaleString() : ""}</div>`;
    el.appendChild(d);
  }
}

/* ---------- settings ---------- */
function renderProvidersTable() {
  const el = $("providers-table");
  if (!state.providers.length) { el.innerHTML = '<div class="empty">No providers. Add one below, or install the Claude Code CLI / Ollama.</div>'; return; }
  let html = "<table><tr><th>ID</th><th>Kind</th><th>Model</th><th>Key</th><th></th></tr>";
  for (const p of state.providers) {
    html += `<tr><td>${esc(p.id)}${p.id === state.defaultProvider ? ' <span class="status done">default</span>' : ""}</td>
      <td>${esc(p.kind)}</td><td>${esc(p.default_model || "—")}</td><td>${p.has_key ? "keychain" : "—"}</td>
      <td><button class="row-btn" data-act="test" data-id="${esc(p.id)}">Test</button>
      <button class="row-btn" data-act="default" data-id="${esc(p.id)}">Default</button>
      <button class="row-btn" data-act="remove" data-id="${esc(p.id)}">Remove</button></td></tr>`;
  }
  el.innerHTML = html + "</table>";
  el.querySelectorAll(".row-btn").forEach((b) => {
    b.onclick = async () => {
      const id = b.dataset.id;
      if (b.dataset.act === "test") {
        b.textContent = "…";
        const r = await invoke("test_provider", { id });
        b.textContent = r.ok ? `OK ${r.seconds.toFixed(1)}s` : "FAIL";
        b.title = r.ok ? r.reply : r.error;
      } else if (b.dataset.act === "default") {
        await invoke("set_default_provider", { id });
        await loadProviders();
      } else if (b.dataset.act === "remove") {
        await invoke("remove_provider", { id });
        await loadProviders();
      }
    };
  });
}

async function loadPresets() {
  const presets = await invoke("provider_presets");
  $("add-preset").innerHTML = presets.map((p) => `<option value="${esc(p.preset)}">${esc(p.preset)}${p.needs_key ? " (key)" : ""}</option>`).join("") +
    '<option value="__custom">custom openai-compat URL</option>';
}

async function renderAgents() {
  const agents = await invoke("list_agents");
  let html = "<table><tr><th>Name</th><th>Role</th><th>Provider</th><th>Skills</th></tr>";
  for (const a of agents) html += `<tr><td>${esc(a.name)}</td><td>${esc(a.role)}</td><td>${esc(a.provider || "(default)")}</td><td>${esc((a.skills || []).join(", "))}</td></tr>`;
  $("agents-table").innerHTML = html + "</table>";
}

async function renderUsage() {
  const v = await invoke("usage", { group: "provider", days: 30 });
  let html = "<table><tr><th>Provider</th><th>Gateway</th><th>Calls</th><th>In tok</th><th>Out tok</th><th>Avg ms</th><th>Errors</th></tr>";
  for (const r of v.rows) html += `<tr><td>${esc(r.key)}</td><td>${esc(r.gateway)}</td><td>${r.calls}</td><td>${r.input_tokens}</td><td>${r.output_tokens}</td><td>${r.avg_ms}</td><td>${r.errors}</td></tr>`;
  $("usage-table").innerHTML = html + "</table>";
}

async function renderAudit() {
  const v = await invoke("audit", { limit: 30 });
  let html = `<p>Hash chain: <span class="status ${v.chain_ok ? "done" : "failed"}">${v.chain_ok ? "intact" : "BROKEN"}</span> · ${v.entries} entries</p>`;
  html += "<table><tr><th>When</th><th>Actor</th><th>Action</th><th>Target</th></tr>";
  for (const a of v.log || []) html += `<tr><td>${new Date(a.at).toLocaleString()}</td><td>${esc(a.actor || "")}</td><td>${esc(a.action)}</td><td>${esc(a.target || "")}</td></tr>`;
  $("audit-view").innerHTML = html + "</table>";
}

/* ---------- approvals ---------- */
async function refreshApprovals() {
  state.approvals = await invoke("list_approvals", { status: "pending" });
  renderApprovalBanner();
}

function renderApprovalBanner() {
  const el = $("approval-banner");
  if (!state.approvals.length) { el.classList.add("hidden"); el.innerHTML = ""; return; }
  const a = state.approvals[0];
  el.classList.remove("hidden");
  el.innerHTML = `<div class="ap-title">Approval needed — ${esc(a.tool)} (${esc(a.risk)})</div>
    <div class="ap-body">${esc(a.reason || "")} ${state.approvals.length > 1 ? `(+${state.approvals.length - 1} more)` : ""}</div>
    <div class="ap-actions"><button class="ap-approve">Approve</button><button class="ap-deny">Deny</button></div>`;
  el.querySelector(".ap-approve").onclick = async () => { await invoke("decide_approval", { id: a.id, approve: true }); refreshApprovals(); refreshJobs(); };
  el.querySelector(".ap-deny").onclick = async () => { await invoke("decide_approval", { id: a.id, approve: false }); refreshApprovals(); refreshJobs(); };
}

/* ---------- views ---------- */
function switchView(v) {
  state.view = v;
  document.querySelectorAll(".nav-btn").forEach((b) => b.classList.toggle("active", b.dataset.view === v));
  for (const name of ["chats", "jobs", "memory", "settings"]) $("view-" + name).classList.toggle("hidden", name !== v);
  if (v === "jobs") refreshJobs();
  if (v === "memory") loadMemory();
  if (v === "settings") { renderProvidersTable(); renderAgents(); renderUsage(); renderAudit(); }
}

/* ---------- events ---------- */
function wireEvents() {
  listen("chat://delta", (ev) => {
    const { chat_id, text } = ev.payload;
    const c = state.chats.find((x) => x.id === chat_id);
    if (!c) return;
    const m = c.messages[c.messages.length - 1];
    if (m && m.role === "assistant" && m.streaming) {
      m.content += text;
      if (chat_id === state.chatId) { setComposerStatus("Streaming…"); updateLastAssistant(); }
    }
  });
  listen("chat://done", (ev) => {
    const { chat_id, model, usage } = ev.payload;
    const c = state.chats.find((x) => x.id === chat_id);
    if (c) {
      const m = c.messages[c.messages.length - 1];
      if (m && m.role === "assistant") {
        m.streaming = false;
        m.meta = `${model} · ${usage?.input_tokens ?? 0} in / ${usage?.output_tokens ?? 0} out tokens`;
        if (chat_id === state.chatId) updateLastAssistant();
      }
      saveChats();
    }
    state.streaming = false;
    $("send-btn").disabled = false;
    setComposerStatus("");
  });
  listen("chat://error", (ev) => {
    const { chat_id, error } = ev.payload;
    const c = state.chats.find((x) => x.id === chat_id);
    if (c) {
      const m = c.messages[c.messages.length - 1];
      if (m && m.role === "assistant") { m.streaming = false; m.content += "\n\n*Error: " + error + "*"; if (chat_id === state.chatId) updateLastAssistant(); }
      saveChats();
    }
    state.streaming = false;
    $("send-btn").disabled = false;
    setComposerStatus("");
  });
  listen("osar://post", (ev) => {
    const { thread, text } = ev.payload;
    const c = state.chats.find((x) => x.id === thread?.id);
    if (c) {
      c.messages.push({ role: "assistant", content: text, label: "Harness" });
      if (c.id === state.chatId) { $("messages").appendChild(msgEl(c.messages[c.messages.length - 1])); $("messages").scrollTop = $("messages").scrollHeight; }
      saveChats();
    }
  });
  listen("osar://event", (ev) => {
    const e = ev.payload;
    if (e.kind === "approval.requested") refreshApprovals();
    if (["job.done", "job.failed", "phase.done", "job.planned", "phase.started"].includes(e.kind)) {
      if (state.view === "jobs") refreshJobs();
      if (e.kind === "job.done" && e.job_id) {
        openArtifact(e.job_id, null);
        const j = state.jobs.find((x) => x.id === e.job_id);
        if (j) { j.status = "done"; }
      }
    }
  });
  listen("osar://job", () => { if (state.view === "jobs") refreshJobs(); });
}

/* ---------- init ---------- */
async function init() {
  document.querySelectorAll(".nav-btn").forEach((b) => { b.onclick = () => switchView(b.dataset.view); });
  $("new-chat").onclick = () => { newChat(); switchView("chats"); };
  $("send-btn").onclick = send;
  $("composer-input").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); }
  });
  $("mode-chat").onclick = () => { state.mode = "chat"; $("mode-chat").classList.add("active"); $("mode-task").classList.remove("active"); $("mode-hint").textContent = "streams from the selected provider"; };
  $("mode-task").onclick = () => { state.mode = "task"; $("mode-task").classList.add("active"); $("mode-chat").classList.remove("active"); $("mode-hint").textContent = "full harness: plan → build → QA → deliver"; };
  $("provider-select").onchange = () => { const c = currentChat(); if (c) c.provider = $("provider-select").value; loadModels(); };
  $("model-select").onchange = () => { const c = currentChat(); if (c) c.model = $("model-select").value; };
  $("artifacts-toggle").onclick = () => $("artifacts").classList.toggle("hidden");
  $("artifacts-close").onclick = () => $("artifacts").classList.add("hidden");
  $("refresh-jobs").onclick = refreshJobs;
  $("memory-search-btn").onclick = () => loadMemory($("memory-search").value.trim() || null);
  $("memory-search").addEventListener("keydown", (e) => { if (e.key === "Enter") loadMemory(e.target.value.trim() || null); });
  $("memory-add-btn").onclick = async () => {
    const t = prompt("Remember a fact for all agents:");
    if (t && t.trim()) { await invoke("save_memory", { text: t.trim() }); loadMemory(); }
  };
  document.querySelectorAll(".tab-btn").forEach((b) => {
    b.onclick = () => {
      document.querySelectorAll(".tab-btn").forEach((x) => x.classList.toggle("active", x === b));
      for (const t of ["providers", "agents", "usage", "audit"]) $("tab-" + t).classList.toggle("hidden", t !== b.dataset.tab);
      if (b.dataset.tab === "agents") renderAgents();
      if (b.dataset.tab === "usage") renderUsage();
      if (b.dataset.tab === "audit") renderAudit();
    };
  });
  $("add-provider-btn").onclick = async () => {
    const preset = $("add-preset").value;
    const id = $("add-id").value.trim() || preset;
    const custom = preset === "__custom";
    try {
      await invoke("add_provider", {
        id, preset: custom ? id : preset, kind: custom ? "openai-compat" : null,
        baseUrl: custom ? $("add-baseurl").value.trim() : null,
        model: $("add-model").value.trim() || null,
        key: $("add-key").value.trim() || null,
        makeDefault: $("add-default").checked,
      });
      $("add-id").value = ""; $("add-key").value = ""; $("add-model").value = ""; $("add-baseurl").value = "";
      await loadProviders();
    } catch (e) { alert("Add provider failed: " + e); }
  };

  wireEvents();
  try {
    const h = await invoke("health");
    $("health-dot").classList.add("ok");
    $("health-dot").title = `OSAR ${h.version} · ${h.providers} providers · ${h.tools} tools`;
  } catch (e) {
    $("health-dot").classList.add("err");
    $("health-dot").title = String(e);
  }
  await loadProviders();
  await loadPresets();
  if (state.chats.length) { state.chatId = state.chats[0].id; } else { newChat(); }
  renderChatList();
  renderMessages();
  syncProviderSelects();
  refreshApprovals();
  refreshJobs();
}

init();
