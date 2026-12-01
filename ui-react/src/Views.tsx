import { useEffect, useRef, useState } from "react";
import { api, type Job, type Provider } from "./api";
import { md } from "./md";

export function Placeholder({ title, wave, desc }: { title: string; wave: string; desc: string }) {
  return (
    <div className="h-full flex flex-col items-center justify-center text-center px-6">
      <div className="text-3xl">◷</div>
      <h2 className="text-xl font-semibold mt-2">{title}</h2>
      <span className="text-[11px] font-bold bg-indigo-100 text-brand rounded-full px-3 py-1 mt-2">{wave}</span>
      <p className="text-sm text-slate-500 max-w-md mt-3">{desc}</p>
    </div>
  );
}

export function JobsView({ refresh, onOpenDrawer }: { refresh: number; onOpenDrawer: (jobId: string, file?: string) => void }) {
  const [jobs, setJobs] = useState<Job[]>([]);
  const [sel, setSel] = useState<string | null>(null);
  const [detail, setDetail] = useState<any>(null);
  const [reply, setReply] = useState("");
  const load = () => api.jobs().then((js) => { setJobs(js); if (js[0] && !sel) setSel(js[0].id); }).catch(() => {});
  useEffect(() => { load(); }, [refresh]);
  useEffect(() => { if (sel) api.jobView(sel).then(setDetail).catch(() => setDetail(null)); }, [sel, refresh]);
  const statusColor: Record<string, string> = { done: "text-emerald-600", failed: "text-rose-600", running: "text-amber-600", planning: "text-amber-600", qa: "text-amber-600", waiting_user: "text-brand", review: "text-brand" };
  return (
    <div className="h-full flex">
      <div className="w-72 shrink-0 border-r border-indigo-100 overflow-y-auto p-3 bg-white/40">
        <div className="flex items-center justify-between mb-2"><span className="font-semibold text-sm">Jobs</span><button onClick={load} className="text-xs text-brand hover:underline">Refresh</button></div>
        {jobs.length === 0 && <div className="text-sm text-slate-400">No jobs yet.</div>}
        {jobs.map((j) => (
          <button key={j.id} onClick={() => setSel(j.id)} className={`w-full text-left rounded-xl p-3 mb-1.5 border ${sel === j.id ? "border-brand bg-indigo-50/50" : "border-transparent hover:bg-indigo-50"}`}>
            <div className="text-[13px] font-semibold truncate">{j.title || j.request}</div>
            <div className={`text-[11px] font-bold uppercase ${statusColor[j.status] ?? "text-slate-400"}`}>{j.status} <span className="text-slate-400 font-normal normal-case">· {new Date(j.created_at).toLocaleTimeString()}</span></div>
          </button>
        ))}
      </div>
      <div className="flex-1 overflow-y-auto p-6">
        {!detail && <div className="text-slate-400 text-sm">Select a job.</div>}
        {detail && (() => {
          const j = detail.job;
          return (
            <div className="max-w-3xl">
              <h2 className="text-lg font-semibold">{j.title || j.request}</h2>
              <div className={`text-xs font-bold uppercase mt-1 ${statusColor[j.status] ?? ""}`}>{j.status} <span className="text-slate-400 font-normal normal-case">· QA loops: {j.qa_loops ?? 0}</span></div>
              {j.plan?.acceptance?.length > 0 && (
                <div className="mt-4"><div className="text-sm font-semibold mb-1">Acceptance criteria</div>
                  <ul className="list-disc pl-5 text-sm text-slate-600">{j.plan.acceptance.map((a: string, i: number) => <li key={i}>{a}</li>)}</ul></div>
              )}
              <div className="mt-4 flex flex-col gap-2">
                {(j.plan?.phases ?? []).map((p: any, i: number) => (
                  <div key={i} className="border border-indigo-100 rounded-xl bg-white p-3">
                    <div className="text-sm font-semibold">{p.name} <span className="text-[11px] text-slate-400 uppercase">{p.state}</span></div>
                    {(p.steps ?? []).map((s: any, k: number) => <div key={k} className="text-[12.5px] text-slate-500 border-t border-dashed border-indigo-100 pt-1 mt-1">{s.title} — {s.state}</div>)}
                  </div>
                ))}
              </div>
              {(detail.files ?? []).length > 0 && (
                <div className="mt-4"><div className="text-sm font-semibold mb-1">Artifacts</div>
                  <div className="flex flex-wrap gap-1.5">{detail.files.map((f: string) => <button key={f} onClick={() => onOpenDrawer(j.id, f)} className="text-xs bg-indigo-50 text-brand rounded-lg px-2.5 py-1 hover:bg-indigo-100">{f}</button>)}</div></div>
              )}
              {j.status === "waiting_user" && !String(j.waiting_for ?? "").startsWith("approval:") && (
                <div className="flex gap-2 mt-4">
                  <input value={reply} onChange={(e) => setReply(e.target.value)} placeholder="Answer the agent…" className="flex-1 border border-indigo-100 rounded-lg px-3 py-2 text-sm outline-none focus:border-brand" />
                  <button onClick={async () => { if (reply.trim()) { await api.replyJob(j.id, reply.trim()); setReply(""); load(); } }} className="bg-brand text-white text-sm font-semibold rounded-lg px-4">Reply</button>
                </div>
              )}
              {j.result && <div className="md text-sm mt-5 bg-white border border-indigo-100 rounded-xl p-4" dangerouslySetInnerHTML={{ __html: md(j.result) }} />}
            </div>
          );
        })()}
      </div>
    </div>
  );
}

export function MemoryView() {
  const [profile, setProfile] = useState("");
  const [stats, setStats] = useState<any>({});
  const [hits, setHits] = useState<any[]>([]);
  const [items, setItems] = useState<any[]>([]);
  const [q, setQ] = useState("");
  const [kind, setKind] = useState("");
  const [searched, setSearched] = useState(false);
  const [newText, setNewText] = useState("");
  const [newKind, setNewKind] = useState("fact");

  const loadProfile = () => api.memProfile().then((v) => { setProfile(v.profile); setStats(v.stats); }).catch(() => {});
  const loadList = (k?: string) => api.memList(k || undefined).then(setItems).catch(() => setItems([]));
  useEffect(() => { loadProfile(); loadList(); }, []);

  const doSearch = () => {
    if (!q.trim()) { setSearched(false); loadList(kind || undefined); return; }
    setSearched(true);
    api.memSearch(q.trim(), 10).then(setHits).catch(() => setHits([]));
  };
  const add = async () => {
    if (!newText.trim()) return;
    await api.memAdd(newText.trim(), newKind);
    setNewText(""); loadProfile(); loadList(kind || undefined);
  };
  const forget = async (id: string) => { await api.memForget(id); loadProfile(); searched ? doSearch() : loadList(kind || undefined); };

  const kindBadge: Record<string, string> = { fact: "bg-indigo-100 text-brand", preference: "bg-emerald-100 text-emerald-700", episode: "bg-amber-100 text-amber-700", shared: "bg-sky-100 text-sky-700", profile: "bg-pink-100 text-pink-700" };
  const rows = searched ? hits.map((h) => ({ ...h.node, score: h.score, related: h.related })) : items;

  return (
    <div className="h-full overflow-y-auto p-6">
      <h2 className="text-xl font-semibold">Memory engine</h2>
      <p className="text-sm text-slate-500 mb-4">A living knowledge graph — facts, preferences, episodes &amp; relations across every provider and agent.</p>

      {/* profile + stats */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4 max-w-5xl mb-5">
        <div className="lg:col-span-2 bg-white border border-indigo-100 rounded-2xl p-4">
          <div className="flex items-center justify-between mb-2"><span className="font-semibold text-sm">User profile (always-on)</span>
            <button onClick={() => api.memRebuildProfile().then(loadProfile)} className="text-xs text-brand hover:underline">Rebuild</button></div>
          <pre className="text-[12.5px] text-slate-600 whitespace-pre-wrap font-sans">{profile || "No profile yet — add facts/preferences."}</pre>
        </div>
        <div className="bg-white border border-indigo-100 rounded-2xl p-4">
          <div className="font-semibold text-sm mb-2">Graph stats</div>
          <div className="grid grid-cols-2 gap-2 text-sm">
            {[["Facts", stats.facts], ["Preferences", stats.preferences], ["Episodes", stats.episodes], ["Relations", stats.edges]].map(([l, v]) => (
              <div key={l as string} className="bg-indigo-50/60 rounded-lg p-2"><div className="text-lg font-bold text-brand">{v ?? 0}</div><div className="text-[11px] text-slate-500">{l}</div></div>
            ))}
          </div>
          <button onClick={() => api.memDecay().then(() => { loadProfile(); loadList(); })} className="text-xs text-slate-400 hover:text-brand mt-3">Run decay / forget expired</button>
        </div>
      </div>

      {/* search + filter */}
      <div className="flex gap-2 mb-3 max-w-5xl flex-wrap">
        <input value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => e.key === "Enter" && doSearch()} placeholder="Hybrid search (keyword + semantic + graph)…" className="flex-1 min-w-48 border border-indigo-100 rounded-lg px-3 py-2 text-sm outline-none focus:border-brand bg-white" />
        <button onClick={doSearch} className="text-sm border border-indigo-100 rounded-lg px-3 bg-white hover:border-brand">Search</button>
        <select value={kind} onChange={(e) => { setKind(e.target.value); setSearched(false); loadList(e.target.value || undefined); }} className="text-sm border border-indigo-100 rounded-lg px-2 bg-white">
          <option value="">All tiers</option><option value="fact">Facts</option><option value="preference">Preferences</option><option value="episode">Episodes</option><option value="shared">Shared</option>
        </select>
      </div>

      {/* add */}
      <div className="flex gap-2 mb-5 max-w-5xl">
        <input value={newText} onChange={(e) => setNewText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && add()} placeholder="Remember a fact, preference or episode…" className="flex-1 border border-indigo-100 rounded-lg px-3 py-2 text-sm outline-none focus:border-brand bg-white" />
        <select value={newKind} onChange={(e) => setNewKind(e.target.value)} className="text-sm border border-indigo-100 rounded-lg px-2 bg-white">
          <option value="fact">Fact</option><option value="preference">Preference</option><option value="episode">Episode</option><option value="shared">Shared</option>
        </select>
        <button onClick={add} className="text-sm bg-brand text-white font-semibold rounded-lg px-4">+ Remember</button>
      </div>

      {/* results */}
      <div className="flex flex-col gap-2 max-w-5xl">
        {rows.length === 0 && <div className="text-sm text-slate-400">{searched ? "No matches." : "Nothing remembered yet."}</div>}
        {rows.map((r: any) => (
          <div key={r.id} className="bg-white border border-indigo-100 rounded-xl p-3">
            <div className="flex items-center gap-2">
              <span className={`text-[10px] font-bold px-2 py-0.5 rounded-full ${kindBadge[r.kind] ?? ""}`}>{r.kind}</span>
              {r.score != null && <span className="text-[10px] text-slate-400">score {r.score.toFixed(2)}</span>}
              {!r.is_latest && <span className="text-[10px] text-rose-400">superseded</span>}
              <button onClick={() => forget(r.id)} className="ml-auto text-[11px] text-slate-400 hover:text-rose-500">forget</button>
            </div>
            <div className="text-sm mt-1 whitespace-pre-wrap">{r.text}</div>
            {r.related?.length > 0 && (
              <div className="mt-1.5 flex flex-col gap-0.5">
                {r.related.map((rel: any, i: number) => (
                  <div key={i} className="text-[11px] text-slate-500"><span className="text-brand font-semibold">{rel[1]}</span> → {rel[2]}</div>
                ))}
              </div>
            )}
            <div className="text-[10px] text-slate-400 mt-1">{r.updated_at ? new Date(r.updated_at).toLocaleString() : ""} · importance {(r.importance ?? 0).toFixed(2)}</div>
          </div>
        ))}
      </div>
    </div>
  );
}

export function SettingsView({ providers, reload, profile }: { providers: Provider[]; reload: () => void; profile: any }) {
  const [tab, setTab] = useState("providers");
  const [agents, setAgents] = useState<any[]>([]);
  const [usage, setUsage] = useState<any[]>([]);
  const [audit, setAudit] = useState<any>(null);
  const [presets, setPresets] = useState<any[]>([]);
  const [form, setForm] = useState({ preset: "anthropic", id: "", key: "", model: "", base_url: "", make_default: false });
  const [testResult, setTestResult] = useState<Record<string, string>>({});
  useEffect(() => {
    api.agents().then(setAgents).catch(() => {});
    api.usage().then((v) => setUsage(v.rows)).catch(() => {});
    api.audit().then(setAudit).catch(() => {});
    api.presets().then(setPresets).catch(() => {});
  }, [tab]);
  const tabs = [["providers", "Providers"], ["agents", "Agents"], ["usage", "Usage & OTel"], ["audit", "Audit"]];
  const addProvider = async () => {
    const custom = form.preset === "__custom";
    try {
      await api.addProvider({ id: form.id || form.preset, preset: custom ? form.id : form.preset, kind: custom ? "openai-compat" : null, baseUrl: custom ? form.base_url : null, model: form.model || null, key: form.key || null, makeDefault: form.make_default });
      setForm({ ...form, id: "", key: "", model: "", base_url: "" });
      reload();
    } catch (e) { alert("Add provider failed: " + e); }
  };
  const test = async (id: string) => {
    setTestResult((r) => ({ ...r, [id]: "…" }));
    const v = await api.testProvider(id);
    setTestResult((r) => ({ ...r, [id]: v.ok ? `OK ${v.seconds?.toFixed(1)}s` : "FAIL" }));
  };
  return (
    <div className="h-full overflow-y-auto p-6">
      <h2 className="text-xl font-semibold mb-4">Settings</h2>
      <div className="flex gap-1 mb-5">{tabs.map(([id, label]) => <button key={id} onClick={() => setTab(id)} className={`text-sm font-semibold px-3 py-1.5 rounded-lg ${tab === id ? "bg-brand text-white" : "text-slate-500 hover:bg-indigo-50"}`}>{label}</button>)}</div>

      {tab === "providers" && (
        <div className="max-w-3xl">
          <table className="w-full text-sm bg-white border border-indigo-100 rounded-xl overflow-hidden">
            <thead><tr className="text-left text-slate-400 text-xs border-b border-indigo-100"><th className="p-2.5">ID</th><th className="p-2.5">Kind</th><th className="p-2.5">Model</th><th className="p-2.5">Key</th><th className="p-2.5"></th></tr></thead>
            <tbody>
              {providers.map((p) => (
                <tr key={p.id} className="border-b border-indigo-50">
                  <td className="p-2.5 font-medium">{p.id}</td><td className="p-2.5 text-slate-500">{p.kind}</td><td className="p-2.5 text-slate-500">{p.default_model || "—"}</td><td className="p-2.5 text-slate-500">{p.has_key ? "keychain" : "—"}</td>
                  <td className="p-2.5 whitespace-nowrap">
                    <button onClick={() => test(p.id)} className="text-xs border border-indigo-100 rounded px-2 py-0.5 mr-1 hover:border-brand">{testResult[p.id] ?? "Test"}</button>
                    <button onClick={async () => { await api.setDefaultProvider(p.id); reload(); }} className="text-xs border border-indigo-100 rounded px-2 py-0.5 mr-1 hover:border-brand">Default</button>
                    <button onClick={async () => { await api.removeProvider(p.id); reload(); }} className="text-xs border border-rose-200 text-rose-500 rounded px-2 py-0.5 hover:bg-rose-50">Remove</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="mt-5 bg-white border border-indigo-100 rounded-xl p-4">
            <div className="font-semibold text-sm mb-3">Add provider</div>
            <div className="grid grid-cols-2 gap-3 text-sm">
              <label className="flex flex-col gap-1"><span className="text-xs text-slate-500">Preset</span>
                <select value={form.preset} onChange={(e) => setForm({ ...form, preset: e.target.value })} className="border border-indigo-100 rounded-lg px-2 py-1.5 outline-none focus:border-brand">
                  {presets.map((p) => <option key={p.preset} value={p.preset}>{p.preset}{p.needs_key ? " (key)" : ""}</option>)}
                  <option value="__custom">custom openai-compat URL</option>
                </select></label>
              <label className="flex flex-col gap-1"><span className="text-xs text-slate-500">ID</span><input value={form.id} onChange={(e) => setForm({ ...form, id: e.target.value })} className="border border-indigo-100 rounded-lg px-2 py-1.5 outline-none focus:border-brand" /></label>
              <label className="flex flex-col gap-1"><span className="text-xs text-slate-500">API key</span><input type="password" value={form.key} onChange={(e) => setForm({ ...form, key: e.target.value })} className="border border-indigo-100 rounded-lg px-2 py-1.5 outline-none focus:border-brand" /></label>
              <label className="flex flex-col gap-1"><span className="text-xs text-slate-500">Model</span><input value={form.model} onChange={(e) => setForm({ ...form, model: e.target.value })} className="border border-indigo-100 rounded-lg px-2 py-1.5 outline-none focus:border-brand" /></label>
              {form.preset === "__custom" && <label className="flex flex-col gap-1 col-span-2"><span className="text-xs text-slate-500">Base URL</span><input value={form.base_url} onChange={(e) => setForm({ ...form, base_url: e.target.value })} className="border border-indigo-100 rounded-lg px-2 py-1.5 outline-none focus:border-brand" /></label>}
              <label className="flex items-center gap-2 text-xs text-slate-500"><input type="checkbox" checked={form.make_default} onChange={(e) => setForm({ ...form, make_default: e.target.checked })} /> make default</label>
            </div>
            <button onClick={addProvider} className="mt-3 bg-brand text-white text-sm font-semibold rounded-lg px-4 py-1.5">Add</button>
            <p className="text-[11px] text-slate-400 mt-3">Subscription plans: sign in to the Claude Code / Qwen Code CLI — ARH detects them automatically. In-app OAuth arrives next.</p>
          </div>
        </div>
      )}

      {tab === "agents" && (
        <table className="w-full max-w-3xl text-sm bg-white border border-indigo-100 rounded-xl">
          <thead><tr className="text-left text-slate-400 text-xs border-b border-indigo-100"><th className="p-2.5">Name</th><th className="p-2.5">Role</th><th className="p-2.5">Provider</th><th className="p-2.5">Skills</th></tr></thead>
          <tbody>{agents.map((a) => <tr key={a.id} className="border-b border-indigo-50"><td className="p-2.5 font-medium">{a.name}</td><td className="p-2.5 text-slate-500">{a.role}</td><td className="p-2.5 text-slate-500">{a.provider || "(default)"}</td><td className="p-2.5 text-slate-500">{(a.skills ?? []).join(", ")}</td></tr>)}</tbody>
        </table>
      )}

      {tab === "usage" && (
        <div className="max-w-3xl">
          <table className="w-full text-sm bg-white border border-indigo-100 rounded-xl">
            <thead><tr className="text-left text-slate-400 text-xs border-b border-indigo-100"><th className="p-2.5">Provider</th><th className="p-2.5">Calls</th><th className="p-2.5">In tok</th><th className="p-2.5">Out tok</th><th className="p-2.5">Avg ms</th><th className="p-2.5">Errors</th></tr></thead>
            <tbody>{usage.map((r, i) => <tr key={i} className="border-b border-indigo-50"><td className="p-2.5 font-medium">{r.key}</td><td className="p-2.5">{r.calls}</td><td className="p-2.5">{r.input_tokens}</td><td className="p-2.5">{r.output_tokens}</td><td className="p-2.5">{r.avg_ms}</td><td className="p-2.5">{r.errors}</td></tr>)}</tbody>
          </table>
          <p className="text-[11px] text-slate-400 mt-2">OTel spans export configurable in OSAR config; charts &amp; span-tree viewer arrive in Wave 3.</p>
        </div>
      )}

      {tab === "audit" && audit && (
        <div className="max-w-3xl">
          <div className="text-sm mb-3">Hash chain: <span className={`font-bold ${audit.chain_ok ? "text-emerald-600" : "text-rose-600"}`}>{audit.chain_ok ? "intact" : "BROKEN"}</span> · {audit.entries} entries</div>
          <table className="w-full text-sm bg-white border border-indigo-100 rounded-xl">
            <thead><tr className="text-left text-slate-400 text-xs border-b border-indigo-100"><th className="p-2.5">When</th><th className="p-2.5">Actor</th><th className="p-2.5">Action</th><th className="p-2.5">Target</th></tr></thead>
            <tbody>{(audit.log ?? []).map((a: any, i: number) => <tr key={i} className="border-b border-indigo-50"><td className="p-2.5 text-slate-500">{new Date(a.at).toLocaleString()}</td><td className="p-2.5">{a.actor}</td><td className="p-2.5">{a.action}</td><td className="p-2.5 text-slate-500">{a.target}</td></tr>)}</tbody>
          </table>
        </div>
      )}
    </div>
  );
}

export function ArtifactsDrawer({ jobId, file, onClose }: { jobId: string; file?: string; onClose: () => void }) {
  const [files, setFiles] = useState<string[]>([]);
  const [active, setActive] = useState<string | undefined>(file);
  const [preview, setPreview] = useState<{ kind: string; text?: string; bytes?: number; option?: any } | null>(null);
  useEffect(() => { api.jobView(jobId).then((v) => { setFiles(v.files ?? []); if (!active && v.files?.[0]) setActive(v.files[0]); }).catch(() => {}); }, [jobId]);
  useEffect(() => {
    if (!active) return;
    api.artifact(jobId, active).then((v) => {
      const lower = active.toLowerCase();
      if (lower.endsWith(".echarts.json") || lower.endsWith(".chart.json")) {
        try { setPreview({ kind: "chart", option: JSON.parse(v.text) }); } catch { setPreview({ kind: "pre", text: v.text }); }
      } else if (lower.endsWith(".slides.html")) setPreview({ kind: "slides", text: v.text });
      else if (/\.html?$/.test(lower)) setPreview({ kind: "html", text: v.text });
      else if (/\.md$/.test(lower)) setPreview({ kind: "md", text: v.text });
      else if (/\.svg$/.test(lower)) setPreview({ kind: "svg", text: v.text });
      else setPreview({ kind: "pre", text: v.text, bytes: v.bytes });
    }).catch((e) => setPreview({ kind: "pre", text: String(e) }));
  }, [active, jobId]);

  return (
    <div className="fixed right-0 top-0 h-full w-[420px] bg-white border-l border-indigo-100 shadow-2xl z-30 flex flex-col">
      <div className="flex items-center justify-between px-4 py-3 border-b border-indigo-100">
        <div className="font-semibold text-sm">Artifacts</div>
        <button onClick={onClose} className="text-slate-400 hover:text-ink">✕</button>
      </div>
      <div className="px-3 py-2 border-b border-indigo-100 flex flex-wrap gap-1.5 max-h-28 overflow-y-auto">
        {files.map((f) => <button key={f} onClick={() => setActive(f)} className={`text-xs rounded-lg px-2.5 py-1 ${active === f ? "bg-brand text-white" : "bg-indigo-50 text-brand hover:bg-indigo-100"}`}>{f}</button>)}
      </div>
      <div className="flex-1 overflow-auto p-3 min-h-0">
        {preview?.kind === "chart" && <ChartFrame option={preview.option} />}
        {(preview?.kind === "html" || preview?.kind === "slides") && (
          <><div className="text-[11px] text-slate-400 mb-1">{active} · {preview.kind === "slides" ? "click inside, arrow keys / wheel to navigate" : "sandboxed live preview"}</div>
            <iframe title="preview" sandbox="allow-scripts" srcDoc={preview.text} className="w-full h-[calc(100%-20px)] min-h-[300px] border border-indigo-100 rounded-xl bg-white" /></>
        )}
        {preview?.kind === "md" && <div className="md text-sm" dangerouslySetInnerHTML={{ __html: md(preview.text!) }} />}
        {preview?.kind === "svg" && <img alt={active} className="max-w-full bg-white rounded-xl border border-indigo-100" src={`data:image/svg+xml;utf8,${encodeURIComponent(preview.text!)}`} />}
        {preview?.kind === "pre" && <pre className="text-[12px] font-mono whitespace-pre-wrap break-words bg-[#14131f] text-[#e8e6f5] rounded-xl p-3">{preview.text}</pre>}
      </div>
    </div>
  );
}

function ChartFrame({ option }: { option: any }) {
  const ref = useRef<HTMLIFrameElement>(null);
  useEffect(() => {
    const send = () => ref.current?.contentWindow?.postMessage({ type: "arh-chart-option", option }, "*");
    const onMsg = (e: MessageEvent) => { if (e.data?.type === "arh-chart-viewer-ready") send(); };
    window.addEventListener("message", onMsg);
    const el = ref.current;
    el?.addEventListener("load", send);
    return () => { window.removeEventListener("message", onMsg); el?.removeEventListener("load", send); };
  }, [option]);
  return <iframe ref={ref} title="chart" src="chart-viewer.html" className="w-full h-full min-h-[320px] border border-indigo-100 rounded-xl" />;
}
