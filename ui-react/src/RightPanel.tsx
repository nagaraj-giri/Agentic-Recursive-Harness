// Right side panel: a resizable work surface (built-in browser / output viewer) on top and
// the session view (chat · progress · outputs · context) below. Real data only.
// @ts-nocheck
import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api, inv, on } from './api';
import { md } from './md';

const icon = (paths) => ({ className = 'w-4 h-4' }) => (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={className} aria-hidden="true">{paths}</svg>
);
const Globe = icon(<><circle cx="12" cy="12" r="10" /><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" /><path d="M2 12h20" /></>);
const Eye = icon(<><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z" /><circle cx="12" cy="12" r="3" /></>);
const Left = icon(<path d="m15 18-6-6 6-6" />);
const Right = icon(<path d="m9 18 6-6-6-6" />);
const Reload = icon(<><path d="M21 12a9 9 0 1 1-3-6.7L21 8" /><path d="M21 3v5h-5" /></>);
const Ext = icon(<><path d="M15 3h6v6" /><path d="M10 14 21 3" /><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" /></>);
const X = icon(<><path d="M18 6 6 18" /><path d="m6 6 12 12" /></>);
const Up = icon(<path d="m18 15-6-6-6 6" />);
const Down = icon(<path d="m6 9 6 6 6-6" />);
const Chat = icon(<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />);
const Flag = icon(<><path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z" /><path d="M4 22v-7" /></>);
const Box = icon(<><path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z" /><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65" /></>);
const Layers = icon(<><path d="M12 2 2 7l10 5 10-5-10-5Z" /><path d="m2 17 10 5 10-5" /><path d="m2 12 10 5 10-5" /></>);
const Send = icon(<><path d="m22 2-7 20-4-9-9-4Z" /><path d="M22 2 11 13" /></>);

const KIND = (f) => {
  const n = String(f || '').toLowerCase();
  if (n.endsWith('.echarts.json')) return 'chart';
  if (n.endsWith('.slides.html')) return 'slides';
  if (n.endsWith('.html') || n.endsWith('.htm')) return 'html';
  if (n.endsWith('.md') || n.endsWith('.txt') || n.endsWith('.docx')) return 'doc';
  if (n.endsWith('.csv') || n.endsWith('.tsv') || n.endsWith('.xlsx')) return 'sheet';
  if (n.endsWith('.json')) return 'json';
  if (/\.(png|jpe?g|gif|webp|svg)$/.test(n)) return 'image';
  return 'file';
};
const GROUP = { doc: 'Docs', sheet: 'Sheets', chart: 'Artifacts', slides: 'Artifacts', html: 'Artifacts', json: 'Artifacts', image: 'Artifacts', file: 'Other files' };
const base = (p) => String(p || '').split(/[\\/]/).filter(Boolean).pop() || String(p || '');
const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch { return u; } };
const lsGet = (k, d) => { try { const v = localStorage.getItem(k); return v == null ? d : JSON.parse(v); } catch { return d; } };
const lsSet = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* storage full or blocked */ } };
const fmtTime = (ms) => { try { return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }); } catch { return ''; } };
const STATUS = { running: 'Working', planning: 'Planning', waiting_user: 'Needs you', qa: 'Checking', done: 'Done', failed: 'Failed', cancelled: 'Stopped', queued: 'Queued' };
const PHASE_STATE = { done: '✓', running: '●', failed: '✕', skipped: '–' };

// ------------------------------------------------------------------ output viewer
function csvRows(text) {
  const sep = text.includes('\t') && !text.includes(',') ? '\t' : ',';
  const rows = []; let row = []; let cur = ''; let q = false;
  for (let i = 0; i < text.length && rows.length < 500; i++) {
    const c = text[i];
    if (q) { if (c === '"' && text[i + 1] === '"') { cur += '"'; i++; } else if (c === '"') q = false; else cur += c; }
    else if (c === '"') q = true;
    else if (c === sep) { row.push(cur); cur = ''; }
    else if (c === '\n') { row.push(cur.replace(/\r$/, '')); rows.push(row); row = []; cur = ''; }
    else cur += c;
  }
  if (cur || row.length) { row.push(cur); rows.push(row); }
  return rows;
}

function ChartFrame({ text }) {
  const ref = useRef(null);
  const [err, setErr] = useState('');
  useEffect(() => {
    let option = null;
    try { option = JSON.parse(text); } catch (e) { setErr('This chart file is not valid JSON.'); return; }
    const onMsg = (ev) => {
      if (ev.source !== ref.current?.contentWindow) return;
      if (ev.data?.type === 'arh-chart-viewer-ready') ref.current.contentWindow.postMessage({ type: 'arh-chart-option', option }, '*');
      if (ev.data?.type === 'arh-chart-error') setErr(ev.data.error);
    };
    window.addEventListener('message', onMsg);
    return () => window.removeEventListener('message', onMsg);
  }, [text]);
  return err ? <p className="p-3 text-xs text-rose-600">{err}</p> : <iframe ref={ref} title="Chart" src="chart-viewer.html" className="w-full h-full border-0 bg-white" />;
}

function Viewer({ item, onClose }) {
  const [state, setState] = useState({ loading: true, text: '', error: '' });
  useEffect(() => {
    if (!item) return;
    setState({ loading: true, text: '', error: '' });
    if (KIND(item.file) === 'image' || item.file.toLowerCase().endsWith('.xlsx') || item.file.toLowerCase().endsWith('.docx')) {
      setState({ loading: false, text: '', error: 'Preview is not available for this file type yet. Open the job folder to view it.' });
      return;
    }
    api.artifact(item.job, item.file)
      .then((v) => setState({ loading: false, text: v.text, error: '' }))
      .catch((e) => setState({ loading: false, text: '', error: String(e) }));
  }, [item?.job, item?.file]);
  if (!item) return <Empty title="Nothing open" body="Pick a doc, sheet or artifact under Outputs to view it here." />;
  const k = KIND(item.file);
  return (
    <div className="h-full flex flex-col">
      {item.title && <p className="px-3 py-1 text-[10px] text-slate-400 truncate border-b border-indigo-50 bg-white">From: {item.title}</p>}
      <div className="flex-1 min-h-0 overflow-auto bg-white">
        {state.loading ? <p className="p-3 text-xs text-slate-400">Opening…</p>
          : state.error ? <p className="p-3 text-xs text-slate-500">{state.error}</p>
          : k === 'chart' ? <ChartFrame text={state.text} />
          : (k === 'html' || k === 'slides') ? <iframe title={item.file} sandbox="allow-scripts" srcDoc={state.text} className="w-full h-full border-0" />
          : k === 'sheet' ? <SheetTable rows={csvRows(state.text)} />
          : k === 'doc' && item.file.toLowerCase().endsWith('.md') ? <div className="md p-3 text-xs text-slate-700 select-text" dangerouslySetInnerHTML={{ __html: md(state.text) }} />
          : <pre className="p-3 text-[11px] whitespace-pre-wrap break-words text-slate-700 select-text">{state.text}</pre>}
      </div>
    </div>
  );
}

function SheetTable({ rows }) {
  if (!rows.length) return <p className="p-3 text-xs text-slate-400">Empty sheet.</p>;
  const [head, ...body] = rows;
  return (
    <table className="text-[11px] border-collapse min-w-full select-text">
      <thead className="sticky top-0 bg-indigo-50"><tr>{head.map((c, i) => <th key={i} className="text-left font-semibold px-2 py-1 border border-indigo-100 whitespace-nowrap">{c}</th>)}</tr></thead>
      <tbody>{body.map((r, i) => <tr key={i}>{head.map((_, j) => <td key={j} className="px-2 py-1 border border-indigo-50 align-top">{r[j] ?? ''}</td>)}</tr>)}</tbody>
    </table>
  );
}

const Empty = ({ title, body }) => (
  <div className="h-full flex flex-col items-center justify-center text-center p-4">
    <p className="text-xs font-bold text-slate-700">{title}</p>
    <p className="text-[11px] text-slate-400 mt-1 max-w-[240px]">{body}</p>
  </div>
);

// ------------------------------------------------------------------ built-in browser
function Browser({ hidden }) {
  const slot = useRef(null);
  const [url, setUrl] = useState(() => lsGet('arh.browser.url', ''));
  const [input, setInput] = useState(url);
  const [open, setOpen] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const visible = open && !hidden;

  const rect = () => {
    const r = slot.current?.getBoundingClientRect();
    return r ? { x: r.left, y: r.top, w: r.width, h: r.height } : { x: 0, y: 0, w: 0, h: 0 };
  };
  const sync = () => { if (open) inv('browser_bounds', { ...rect(), visible }).catch(() => {}); };

  useEffect(() => {
    const u1 = on('browser://nav', ({ url }) => { setUrl(url); setInput(url); lsSet('arh.browser.url', url); });
    const u2 = on('browser://load', ({ url, done }) => { setLoading(!done); if (done) { setUrl(url); setInput(url); } });
    return () => { u1.then((f) => f()); u2.then((f) => f()); };
  }, []);
  // keep the native webview glued to the slot: panel resize, split drag, window resize, tab switch
  useLayoutEffect(() => {
    sync();
    if (!slot.current) return;
    const ro = new ResizeObserver(sync);
    ro.observe(slot.current);
    window.addEventListener('resize', sync);
    return () => { ro.disconnect(); window.removeEventListener('resize', sync); };
  });
  useEffect(() => () => { inv('browser_bounds', { x: 0, y: 0, w: 0, h: 0, visible: false }).catch(() => {}); }, []);

  const go = async (target) => {
    const t = (target ?? input).trim();
    if (!t) return;
    setError(''); setLoading(true);
    try {
      const r = await inv('browser_open', { url: t, ...rect() });
      setOpen(true); setUrl(r.url); setInput(r.url); lsSet('arh.browser.url', r.url);
      if (hidden) inv('browser_bounds', { ...rect(), visible: false }).catch(() => {});
    } catch (e) { setError(String(e)); setLoading(false); }
  };
  const cmd = (c) => inv('browser_cmd', { cmd: c }).then((r) => { if (c === 'close') { setOpen(false); } else if (r?.url) { setUrl(r.url); setInput(r.url); } }).catch((e) => setError(String(e)));

  const btn = 'p-1 rounded-md text-slate-500 hover:text-[#635BFF] hover:bg-indigo-50 disabled:opacity-40 disabled:hover:bg-transparent';
  return (
    <div className="h-full flex flex-col">
      <form onSubmit={(e) => { e.preventDefault(); go(); }} className="flex items-center gap-1 px-2 py-1.5 border-b border-indigo-100/80 bg-white">
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('back')} aria-label="Back" title="Back"><Left className="w-3.5 h-3.5" /></button>
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('forward')} aria-label="Forward" title="Forward"><Right className="w-3.5 h-3.5" /></button>
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('reload')} aria-label="Reload" title="Reload"><Reload className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} /></button>
        <div className="flex-1 flex items-center gap-1.5 bg-[#F8F9FC] border border-indigo-100 rounded-full px-2.5 py-1 min-w-0 focus-within:ring-2 focus-within:ring-[#635BFF]/40">
          <Globe className="w-3 h-3 text-[#635BFF] shrink-0" />
          <input value={input} onChange={(e) => setInput(e.target.value)} onFocus={(e) => e.target.select()} placeholder="Search or type an address" aria-label="Address" className="flex-1 min-w-0 bg-transparent text-[11px] text-slate-700 focus:outline-none select-text" />
        </div>
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('external')} aria-label="Open in your default browser" title="Open in your default browser"><Ext className="w-3.5 h-3.5" /></button>
        {open && <button type="button" className={btn} onClick={() => cmd('close')} aria-label="Close page" title="Close page"><X className="w-3.5 h-3.5" /></button>}
      </form>
      {error && <p className="px-2.5 py-1 text-[11px] text-rose-600 bg-rose-50">{error}</p>}
      <div ref={slot} className="flex-1 min-h-0 relative bg-white">
        {!open && (
          <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-4 text-center">
            <Globe className="w-6 h-6 text-[#635BFF]" />
            <p className="text-xs font-bold text-slate-700">Built-in browser</p>
            <p className="text-[11px] text-slate-400 max-w-[240px]">Real pages, your own sign-ins. Sign in once and it stays signed in.</p>
            {url && <button onClick={() => go(url)} className="text-[11px] font-semibold text-[#635BFF] hover:underline truncate max-w-full">Reopen {host(url)}</button>}
          </div>
        )}
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ session tabs
function JobCard({ job, open, onToggle }) {
  const [view, setView] = useState(null);
  useEffect(() => { if (open) api.jobView(job.id).then(setView).catch(() => setView(null)); }, [open, job.id, job.status, job.current_phase]);
  const phases = job.plan?.phases || [];
  const doneN = phases.filter((p) => p.state === 'done').length;
  const pct = phases.length ? Math.round((doneN / phases.length) * 100) : (job.status === 'done' ? 100 : 0);
  const accept = job.plan?.acceptance || [];
  return (
    <div className="bg-white rounded-xl border border-indigo-100/80">
      <button onClick={onToggle} className="w-full text-left p-2.5" aria-expanded={open}>
        <div className="flex items-start justify-between gap-2">
          <p className="text-[11px] font-bold text-slate-800 break-words">{job.title || job.request}</p>
          <span className={`text-[9px] font-bold uppercase shrink-0 ${job.status === 'failed' ? 'text-rose-600' : job.status === 'done' ? 'text-emerald-600' : 'text-[#635BFF]'}`}>{STATUS[job.status] || job.status}</span>
        </div>
        <div className="mt-1.5 h-1 rounded-full bg-indigo-50 overflow-hidden"><div className="h-full bg-[#635BFF] transition-all" style={{ width: pct + '%' }} /></div>
        <p className="mt-1 text-[9px] text-slate-400">{phases.length ? `${doneN} of ${phases.length} steps` : 'No plan yet'} · {fmtTime(job.created_at)}</p>
      </button>
      {open && (
        <div className="px-2.5 pb-2.5 space-y-2 text-[11px] border-t border-indigo-50 pt-2">
          {job.request && <div><p className="font-semibold text-slate-700 flex items-center gap-1"><Flag className="w-3 h-3 text-[#635BFF]" /> Goal</p><p className="text-slate-600 whitespace-pre-wrap break-words select-text">{job.request}</p></div>}
          {accept.length > 0 && <div><p className="font-semibold text-slate-700">Done when</p><ul className="list-disc pl-4 text-slate-600">{accept.map((a, i) => <li key={i}>{a}</li>)}</ul></div>}
          {phases.length > 0 && <div><p className="font-semibold text-slate-700">Plan</p>{phases.map((p, i) => <p key={i} className="text-slate-600"><span className="inline-block w-4 text-[#635BFF]">{PHASE_STATE[p.state] || (i === job.current_phase ? '●' : '○')}</span>{p.name}</p>)}</div>}
          {view?.steps?.length > 0 && <div><p className="font-semibold text-slate-700">Activity</p><div className="max-h-40 overflow-y-auto space-y-0.5">{view.steps.slice(-15).map((s) => <p key={s.n} className="text-slate-500 break-words"><span className="text-slate-400">{fmtTime(s.at)}</span> {s.summary || s.kind}</p>)}</div></div>}
          {job.result && <div><p className="font-semibold text-slate-700">Result</p><div className="md text-slate-600 select-text" dangerouslySetInnerHTML={{ __html: md(String(job.result).slice(0, 4000)) }} /></div>}
        </div>
      )}
    </div>
  );
}

const Tick = ({ state }) => state === 'done'
  ? <span className="w-4 h-4 rounded-full bg-emerald-500 text-white flex items-center justify-center text-[9px] shrink-0">✓</span>
  : state === 'running'
    ? <span className="w-4 h-4 rounded-full border-2 border-[#635BFF] border-t-transparent animate-spin shrink-0" />
    : state === 'failed'
      ? <span className="w-4 h-4 rounded-full bg-rose-500 text-white flex items-center justify-center text-[9px] shrink-0">✕</span>
      : <span className="w-4 h-4 rounded-full border-2 border-slate-300 shrink-0" />;

function Checklist({ job }) {
  const phases = job.plan?.phases || [];
  const st = (p, i) => p.state === 'done' || p.state === 'failed' ? p.state
    : (i === job.current_phase && !['done', 'failed', 'cancelled'].includes(job.status)) ? 'running' : 'todo';
  return (
    <div className="space-y-2">
      {job.request && <p className="text-[11px] text-slate-600 break-words select-text">{job.request}</p>}
      {!phases.length && <p className="text-[11px] text-slate-400">{STATUS[job.status] || job.status}…</p>}
      {phases.map((p, i) => (
        <div key={i} className="flex items-start gap-2">
          <Tick state={st(p, i)} />
          <div className="min-w-0">
            <p className={`text-[11px] ${st(p, i) === 'done' ? 'text-slate-500' : 'text-slate-800 font-medium'}`}>{p.name}</p>
            {(p.steps || []).length > 0 && st(p, i) === 'running' && p.steps.map((x, k) => <p key={k} className="text-[10px] text-slate-400">· {x.title}</p>)}
          </div>
        </div>
      ))}
    </div>
  );
}

function ProgressSection({ thread, jobs, turn }) {
  const [open, setOpen] = useState(null);
  const mine = jobs.filter((j) => (thread?.jobIds || []).includes(j.id));
  const others = jobs.filter((j) => !(thread?.jobIds || []).includes(j.id)).slice(0, 5);
  const busy = (thread?.messages || []).some((m) => m.streaming);
  const high = turn?.effort === 'High' || turn?.effort === 'Max';
  const answerSteps = thread && (busy || turn) ? [
    { name: 'Recall memory and context', state: 'done' },
    { name: 'Write the answer', state: busy && !(turn?.verified != null) ? 'running' : 'done' },
    ...(high ? [{ name: turn?.changed ? 'Check the answer · corrected it' : 'Check the answer', state: turn?.verified != null ? 'done' : busy ? 'todo' : 'done' }] : []),
  ] : [];
  return (
    <div className="space-y-3">
      {mine.map((j) => <Checklist key={j.id} job={j} />)}
      {!mine.length && answerSteps.length > 0 && (
        <div className="space-y-2">{answerSteps.map((s, i) => <div key={i} className="flex items-center gap-2"><Tick state={s.state} /><p className="text-[11px] text-slate-700">{s.name}</p></div>)}</div>
      )}
      {!mine.length && !answerSteps.length && <p className="text-[11px] text-slate-400">Steps show up here while work is happening.</p>}
      {others.length > 0 && (
        <div className="pt-1 border-t border-indigo-50">
          <p className="text-[10px] font-bold uppercase tracking-wider text-slate-400 py-1">Other tasks</p>
          <div className="space-y-1.5">{others.map((j) => <JobCard key={j.id} job={j} open={open === j.id} onToggle={() => setOpen(open === j.id ? null : j.id)} />)}</div>
        </div>
      )}
    </div>
  );
}

function OutputsSection({ artifacts, thread, onOpen }) {
  const mineIds = new Set(thread?.jobIds || []);
  const list = [...artifacts].sort((a, b) => (mineIds.has(b.job) ? 1 : 0) - (mineIds.has(a.job) ? 1 : 0));
  const groups = {};
  for (const a of list) (groups[GROUP[KIND(a.file)]] ||= []).push(a);
  const order = ['Docs', 'Sheets', 'Artifacts', 'Other files'];
  if (!list.length) return <p className="text-[11px] text-slate-400">Files, docs, sheets and artifacts created here show up in this list.</p>;
  return (
    <div className="space-y-3">
      {order.filter((g) => groups[g]).map((g) => (
        <div key={g}>
          <p className="text-[10px] font-bold uppercase tracking-wider text-slate-400 px-1 mb-1">{g} · {groups[g].length}</p>
          <div className="space-y-1">
            {groups[g].map((a) => (
              <button key={a.job + a.file} onClick={() => onOpen(a)} className="w-full text-left bg-white rounded-xl p-2 border border-indigo-100/80 hover:border-indigo-300">
                <p className="text-[11px] font-bold text-slate-800 truncate">{base(a.file)}{mineIds.has(a.job) && <span className="ml-1 text-[9px] font-semibold text-[#635BFF]">this chat</span>}</p>
                <p className="text-[9px] text-slate-400 truncate">{a.title}</p>
              </button>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}

const Section = ({ title, count, children, empty }) => {
  const [open, setOpen] = useState(true);
  return (
    <div>
      <button onClick={() => setOpen(!open)} className="w-full flex items-center justify-between py-1 text-[11px] font-semibold text-slate-600" aria-expanded={open}>
        <span>{title}{count != null && <span className="ml-1 font-semibold text-slate-400">{count}</span>}</span>
        {open ? <Up className="w-3 h-3 text-slate-400" /> : <Down className="w-3 h-3 text-slate-400" />}
      </button>
      {open && <div className="pl-1 pb-1.5 space-y-1 text-[11px]">{count === 0 ? <p className="text-slate-400">{empty}</p> : children}</div>}
    </div>
  );
};

function ContextSection({ thread, tools, memStats }) {
  const c = thread?.context || {};
  const used = c.memoryUsed || [], learned = c.learned || [], updated = c.updated || [];
  const links = c.links || [], uploads = c.uploads || [], folders = c.folders || [];
  const sites = c.sites || [], connectors = c.connectors || [], skills = c.skills || [];
  const installed = tools.filter((t) => String(t.name || '').startsWith('mcp:') || t.source === 'plugin');
  if (!thread) return <p className="text-[11px] text-slate-400">Open a chat to see the files, links, tools and memory it uses.</p>;
  return (
    <div className="space-y-2">
      <Section title="Uploads & folders" count={uploads.length + folders.length} empty="No files or folders added to this chat.">
        {folders.map((f) => <p key={f} className="text-slate-600 break-all">📁 {f}</p>)}
        {uploads.map((f) => <p key={f} className="text-slate-600 break-all">📄 {f}</p>)}
      </Section>
      <Section title="Links" count={links.length} empty="No links shared in this chat.">
        {links.map((l) => <p key={l} className="text-slate-600 break-all" title={l}>🔗 {host(l)}<span className="text-slate-400"> · {l.length > 60 ? l.slice(0, 59) + '…' : l}</span></p>)}
      </Section>
      <Section title="Web pages read" count={sites.length} empty="No web pages read yet.">
        {sites.map((s) => <p key={s} className="text-slate-600 break-all">🌐 {host(s)}</p>)}
      </Section>
      <Section title="Connectors & plugins" count={connectors.length} empty={installed.length ? `None used yet · ${installed.length} available` : 'None used yet.'}>
        {connectors.map((s) => <p key={s} className="text-slate-600">🔌 {s}</p>)}
      </Section>
      <Section title="Skills & tools used" count={skills.length} empty="No skills or tools used yet.">
        {skills.map((s) => <p key={s} className="text-slate-600">🧩 {s}</p>)}
      </Section>
      <Section title="Memory" count={used.length + learned.length + updated.length} empty={memStats ? `Nothing recalled yet · ${memStats.facts ?? 0} facts, ${memStats.preferences ?? 0} preferences stored` : 'Nothing recalled yet.'}>
        {c.profileUsed && <p className="text-slate-500">Your profile was used.</p>}
        {used.length > 0 && <p className="font-semibold text-slate-700 pt-0.5">Used</p>}
        {used.map((m) => <p key={'u' + m.id} className="text-slate-600 break-words">· {m.text}</p>)}
        {learned.length > 0 && <p className="font-semibold text-emerald-700 pt-0.5">Learned</p>}
        {learned.map((m, i) => <p key={'l' + i} className="text-slate-600 break-words">+ {m.text}</p>)}
        {updated.length > 0 && <p className="font-semibold text-amber-700 pt-0.5">Updated</p>}
        {updated.map((m, i) => <p key={'d' + i} className="text-slate-600 break-words">↻ {m.text}{m.was ? <span className="text-slate-400"> (was: {m.was})</span> : null}</p>)}
      </Section>
    </div>
  );
}

// ------------------------------------------------------------------ panel (Claude-desktop style)
// Overview = stacked collapsible sections (Progress · Outputs · Context).
// Opening an output or the browser takes over the whole panel, with a back arrow to the overview.
function Block({ id, title, badge, children }) {
  const [open, setOpen] = useState(() => lsGet('arh.panel.sec.' + id, true));
  useEffect(() => lsSet('arh.panel.sec.' + id, open), [open, id]);
  return (
    <section className="border-b border-indigo-100/80">
      <button onClick={() => setOpen(!open)} aria-expanded={open} className="w-full flex items-center justify-between px-3.5 py-2.5 text-[12px] font-bold text-slate-800 hover:bg-indigo-50/40">
        <span className="flex items-center gap-1.5">{title}{badge ? <span className="text-[10px] font-semibold text-slate-400">{badge}</span> : null}</span>
        {open ? <Up className="w-3.5 h-3.5 text-slate-400" /> : <Down className="w-3.5 h-3.5 text-slate-400" />}
      </button>
      {open && <div className="px-3.5 pb-3">{children}</div>}
    </section>
  );
}

export default function RightPanel({ width, onClose, thread, jobs, artifacts, tools, memStats, overlayOpen, openRequest }) {
  const [mode, setMode] = useState(() => lsGet('arh.panel.mode', 'overview') === 'browser' ? 'browser' : 'overview');
  const [viewing, setViewing] = useState(null);
  useEffect(() => lsSet('arh.panel.mode', mode === 'viewer' ? 'overview' : mode), [mode]);
  // App can ask the panel to open an output or the browser (e.g. from a chat link)
  useEffect(() => {
    if (!openRequest) return;
    if (openRequest.kind === 'output') { setViewing(openRequest.item); setMode('viewer'); }
    if (openRequest.kind === 'browser') setMode('browser');
  }, [openRequest]);

  const openOutput = (a) => { setViewing(a); setMode('viewer'); };
  const turn = thread?.context?.turn;
  const c = thread?.context || {};
  const ctxCount = (c.uploads || []).length + (c.folders || []).length + (c.links || []).length + (c.sites || []).length
    + (c.connectors || []).length + (c.skills || []).length + (c.memoryUsed || []).length + (c.learned || []).length + (c.updated || []).length;
  const mineIds = new Set(thread?.jobIds || []);
  const running = jobs.filter((j) => mineIds.has(j.id) && !['done', 'failed', 'cancelled'].includes(j.status)).length;
  const iconBtn = 'p-1 rounded-md text-slate-400 hover:text-[#635BFF] hover:bg-indigo-50';

  return (
    <aside style={{ width }} className="hidden md:flex flex-col bg-[#F8F9FC] shrink-0 min-h-0" aria-label="Side panel">
      <div className="flex items-center justify-between gap-2 px-2.5 h-10 border-b border-indigo-100/80 bg-white/70 shrink-0">
        {mode === 'overview' ? (
          <p className="px-1 text-[12px] font-bold text-slate-800 truncate">{thread?.title || 'Workspace'}</p>
        ) : (
          <button onClick={() => setMode('overview')} className="flex items-center gap-1 text-[12px] font-semibold text-slate-600 hover:text-[#635BFF] min-w-0" aria-label="Back to overview">
            <Left className="w-4 h-4 shrink-0" /><span className="truncate">{mode === 'browser' ? 'Browser' : base(viewing?.file || '')}</span>
          </button>
        )}
        <div className="flex items-center gap-0.5 shrink-0">
          {mode !== 'browser' && <button onClick={() => setMode('browser')} className={iconBtn} aria-label="Open browser" title="Open browser"><Globe className="w-4 h-4" /></button>}
          <button onClick={onClose} className={iconBtn} aria-label="Close side panel" title="Close side panel (Ctrl+.)"><X className="w-4 h-4" /></button>
        </div>
      </div>

      <div className="flex-1 min-h-0 relative">
        <div className={mode === 'browser' ? 'absolute inset-0' : 'hidden'}><Browser hidden={mode !== 'browser' || overlayOpen} /></div>
        {mode === 'viewer' && <div className="absolute inset-0"><Viewer item={viewing} onClose={() => setMode('overview')} /></div>}
        {mode === 'overview' && (
          <div className="absolute inset-0 overflow-y-auto">
            <Block id="progress" title="Progress" badge={running ? `${running} running` : ''}>
              <ProgressSection thread={thread} jobs={jobs} turn={turn} />
            </Block>
            <Block id="outputs" title="Outputs" badge={artifacts.length || ''}>
              <OutputsSection artifacts={artifacts} thread={thread} onOpen={openOutput} />
            </Block>
            <Block id="context" title="Context" badge={ctxCount || ''}>
              <ContextSection thread={thread} tools={tools} memStats={memStats} />
            </Block>
          </div>
        )}
      </div>
    </aside>
  );
}
