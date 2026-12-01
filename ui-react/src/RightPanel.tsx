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
const FileI = icon(<><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" /><path d="M14 2v4a2 2 0 0 0 2 2h4" /></>);
const Clip = icon(<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />);
const Plug = icon(<><path d="M12 22v-5" /><path d="M9 8V2" /><path d="M15 8V2" /><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z" /></>);
const LinkI = icon(<><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" /></>);
const Brain = icon(<><path d="M12 5a3 3 0 1 0-5.997.125 4 4 0 0 0-2.526 5.77 4 4 0 0 0 .556 6.588A4 4 0 1 0 12 18Z" /><path d="M12 5a3 3 0 1 1 5.997.125 4 4 0 0 1 2.526 5.77 4 4 0 0 1-.556 6.588A4 4 0 1 1 12 18Z" /></>);
const Book = icon(<><path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5a2.5 2.5 0 0 1 0-5H20" /></>);
const Folder = icon(<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />);
const Chart = icon(<><path d="M3 3v18h18" /><path d="M18 17V9" /><path d="M13 17V5" /><path d="M8 17v-3" /></>);
export const Send = icon(<><path d="m22 2-7 20-4-9-9-4Z" /><path d="M22 2 11 13" /></>);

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
// ------------------------------------------------------------------ thumbnails (shared with Home)
const thumbCache = new Map();
export function Thumb({ item, className = 'h-24' }) {
  const k = KIND(item.file);
  const [html, setHtml] = useState(() => thumbCache.get(item.job + item.file) || '');
  useEffect(() => {
    if (!(k === 'html' || k === 'slides') || html) return;
    let alive = true;
    api.artifact(item.job, item.file).then((v) => {
      const t = String(v.text || '').slice(0, 200000);
      thumbCache.set(item.job + item.file, t);
      if (alive) setHtml(t);
    }).catch(() => {});
    return () => { alive = false; };
  }, [item.job, item.file]);
  if ((k === 'html' || k === 'slides') && html) {
    return (
      <div className={`${className} relative overflow-hidden rounded-lg border border-indigo-100 bg-white pointer-events-none`}>
        <iframe title="" tabIndex={-1} aria-hidden="true" sandbox="" srcDoc={html}
          style={{ width: '400%', height: '400%', transform: 'scale(0.25)', transformOrigin: '0 0' }} className="border-0 absolute inset-0" />
      </div>
    );
  }
  const Icon = k === 'chart' ? Chart : k === 'sheet' ? FileI : FileI;
  const tint = k === 'chart' ? 'from-sky-100 to-indigo-100 text-sky-600' : k === 'sheet' ? 'from-emerald-50 to-teal-100 text-emerald-600' : k === 'doc' ? 'from-amber-50 to-orange-100 text-amber-600' : 'from-indigo-50 to-violet-100 text-[#635BFF]';
  return <div className={`${className} rounded-lg border border-indigo-100 bg-gradient-to-br ${tint} flex items-center justify-center`}><Icon className="w-6 h-6" /></div>;
}
const TYPE_LABEL = { doc: 'Doc', sheet: 'Sheet', chart: 'Chart', slides: 'Slides', html: 'Artifact', json: 'Data', image: 'Image', file: 'File' };
export { KIND, TYPE_LABEL };

// ------------------------------------------------------------------ overview (Claude-desktop style)
const clipT = (t, n) => { const s = String(t || '').replace(/\s+/g, ' ').trim(); return s.length > n ? s.slice(0, n - 1) + '…' : s; };

function timeline(thread, jobs) {
  const items = [];
  if (!thread) return items;
  const msgs = thread.messages || [];
  const turn = thread.context?.turn;
  msgs.forEach((m, i) => {
    if (m.sender !== 'user') return;
    const reply = msgs[i + 1];
    const busy = reply?.sender === 'ai' && reply.streaming;
    items.push({ text: clipT(m.text, 90), state: busy ? 'now' : 'done', at: m.sentAt });
    if (busy && (turn?.effort === 'High' || turn?.effort === 'Max')) items.push({ text: 'Double-check the answer', state: 'next' });
  });
  for (const j of jobs.filter((x) => (thread.jobIds || []).includes(x.id))) {
    const phases = j.plan?.phases || [];
    const live = !['done', 'failed', 'cancelled'].includes(j.status);
    if (!phases.length) { items.push({ text: clipT(j.title || j.request, 90), state: live ? 'now' : 'done' }); continue; }
    phases.forEach((ph, i) => items.push({
      text: ph.name,
      state: ph.state === 'done' ? 'done' : ph.state === 'failed' ? 'failed' : live && i === j.current_phase ? 'now' : live ? 'next' : 'done',
    }));
  }
  return items;
}

function Timeline({ items }) {
  const [all, setAll] = useState(false);
  const nowIdx = items.findIndex((x) => x.state === 'now');
  const anchor = nowIdx >= 0 ? nowIdx : items.length - 1;
  const from = all ? 0 : Math.max(0, anchor - 4);
  const shown = items.slice(from);
  const ref = useRef(null);
  useEffect(() => { ref.current?.querySelector('[data-now]')?.scrollIntoView({ block: 'nearest' }); }, [anchor]);
  if (!items.length) return <p className="text-[12px] text-slate-400 py-1">Steps appear here as work happens.</p>;
  return (
    <div ref={ref} className="relative max-h-72 overflow-y-auto pr-1">
      <div className="absolute left-[5px] top-1 bottom-1 w-px bg-slate-200" aria-hidden="true" />
      {from > 0 && (
        <button onClick={() => setAll(true)} className="relative pl-5 pb-2 text-[11px] text-slate-400 hover:text-[#635BFF]">{from} earlier step{from > 1 ? 's' : ''}</button>
      )}
      {shown.map((it, i) => (
        <div key={from + i} data-now={it.state === 'now' ? '' : undefined} className="relative pl-5 py-1.5">
          {it.state === 'now' && <span className="absolute left-0 top-[11px] w-[11px] h-[11px] rounded-full bg-slate-800 ring-4 ring-[#F8F9FC]" />}
          {it.state === 'failed' && <span className="absolute left-0.5 top-[12px] w-2 h-2 rounded-full bg-rose-500" />}
          <p className={`text-[12.5px] leading-snug break-words ${it.state === 'now' ? 'text-slate-900 font-medium' : it.state === 'failed' ? 'text-rose-600' : it.state === 'next' ? 'text-slate-400' : 'text-slate-500'}`}>{it.text}</p>
        </div>
      ))}
    </div>
  );
}

function Outputs({ artifacts, thread, onOpen }) {
  const mine = new Set(thread?.jobIds || []);
  const list = [...artifacts].sort((a, b) => (mine.has(b.job) ? 1 : 0) - (mine.has(a.job) ? 1 : 0) || (b.at || 0) - (a.at || 0));
  if (!list.length) return <p className="text-[12px] text-slate-400 py-1">Files and artifacts made here show up in this list.</p>;
  const visual = list.filter((a) => ['html', 'slides', 'chart'].includes(KIND(a.file))).slice(0, 4);
  const rest = list.filter((a) => !visual.includes(a)).slice(0, 12);
  return (
    <div className="space-y-2">
      {visual.length > 0 && (
        <div className="grid grid-cols-2 gap-2">
          {visual.map((a) => (
            <button key={a.job + a.file} onClick={() => onOpen(a)} className="text-left group" title={a.file}>
              <Thumb item={a} />
              <p className="mt-1 text-[12px] text-slate-800 truncate group-hover:text-[#635BFF]">{base(a.file)}</p>
              <p className="text-[10px] text-slate-400">{TYPE_LABEL[KIND(a.file)]}</p>
            </button>
          ))}
        </div>
      )}
      {rest.map((a) => (
        <button key={a.job + a.file} onClick={() => onOpen(a)} className="w-full flex items-center gap-2.5 py-1 text-left group" title={a.file}>
          <FileI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 min-w-0 text-[12.5px] text-slate-700 truncate group-hover:text-[#635BFF]">{base(a.file)}</span>
          <span className="text-[11px] text-slate-400 shrink-0">{TYPE_LABEL[KIND(a.file)]}</span>
        </button>
      ))}
    </div>
  );
}

function UsedRow({ icon: Icon, label, summary, items }) {
  const [open, setOpen] = useState(false);
  const can = items && items.length > 0;
  return (
    <div>
      <button onClick={() => can && setOpen(!open)} aria-expanded={can ? open : undefined}
        className={`w-full flex items-center gap-2.5 py-1.5 text-left ${can ? 'hover:text-[#635BFF]' : 'cursor-default'}`}>
        <Icon className="w-4 h-4 text-slate-500 shrink-0" />
        <span className="text-[12.5px] text-slate-700 shrink-0">{label}</span>
        <span className="flex-1 min-w-0 text-right text-[11.5px] text-slate-500 truncate">{summary}</span>
      </button>
      {open && <div className="pl-6 pb-1.5 space-y-0.5">{items.map((t, i) => <p key={i} className="text-[11.5px] text-slate-500 break-words select-text">{t}</p>)}</div>}
    </div>
  );
}

function Used({ thread, tools, memStats }) {
  const [open, setOpen] = useState(() => lsGet('arh.panel.used', true));
  useEffect(() => lsSet('arh.panel.used', open), [open]);
  const c = thread?.context || {};
  const more = (arr, n, f = (x) => x) => arr.length ? arr.slice(0, n).map(f).join(', ') + (arr.length > n ? ` +${arr.length - n}` : '') : '';
  const used = c.memoryUsed || [], learned = c.learned || [], updated = c.updated || [];
  const memBits = [used.length && 'Read', learned.length && `Learned ${learned.length}`, updated.length && `Updated ${updated.length}`].filter(Boolean).join(' · ');
  const sites = (c.sites || []).map(host);
  const rows = [
    { icon: Clip, label: 'Uploads', list: c.uploads || [], summary: more(c.uploads || [], 1, base) },
    { icon: Folder, label: 'Folders', list: c.folders || [], summary: (c.folders || []).length ? `${c.folders.length} folder${c.folders.length > 1 ? 's' : ''}` : '' },
    { icon: LinkI, label: 'Links', list: c.links || [], summary: more((c.links || []).map(host), 2) },
    { icon: Plug, label: 'Connectors', list: c.connectors || [], summary: (c.connectors || []).length ? `${c.connectors.length} connector${c.connectors.length > 1 ? 's' : ''}` : '' },
    { icon: Globe, label: 'Web search', list: sites, summary: more(sites, 2) },
    { icon: Brain, label: 'Memory', list: [...used.map((m) => '· ' + m.text), ...learned.map((m) => '+ ' + m.text), ...updated.map((m) => '↻ ' + m.text)], summary: memBits },
    { icon: Book, label: 'Skills', list: c.skills || [], summary: more(c.skills || [], 2) },
  ].filter((r) => r.list.length);
  return (
    <section className="px-4 pt-2 pb-4">
      <button onClick={() => setOpen(!open)} aria-expanded={open} className="flex items-center gap-1 text-[13px] font-semibold text-slate-800 py-1.5">
        Used in this session {open ? <Up className="w-3.5 h-3.5 text-slate-400" /> : <Down className="w-3.5 h-3.5 text-slate-400" />}
      </button>
      {open && (rows.length
        ? <div>{rows.map((r) => <UsedRow key={r.label} icon={r.icon} label={r.label} summary={r.summary} items={r.list} />)}</div>
        : <p className="text-[12px] text-slate-400 py-1">{thread ? `Nothing used yet.${memStats ? ` Memory holds ${memStats.facts ?? 0} facts.` : ''}` : 'Open a chat to see what it uses.'}</p>)}
    </section>
  );
}

export default function RightPanel({ width, mode, setMode, onClose, thread, jobs, artifacts, tools, memStats, overlayOpen, viewing, setViewing }) {
  const openOutput = (a) => { setViewing(a); setMode('viewer'); };
  const title = mode === 'browser' ? 'Browser' : mode === 'viewer' ? base(viewing?.file || '') : 'Progress';
  return (
    <aside style={{ width }} className="hidden md:flex flex-col bg-[#F8F9FC] shrink-0 min-h-0" aria-label="Side panel">
      <div className="flex items-center justify-between gap-2 pl-4 pr-2 h-11 shrink-0">
        <p className="text-[13px] font-semibold text-slate-800 truncate">{title}</p>
        <button onClick={mode === 'viewer' ? () => setMode('overview') : onClose} className="p-1.5 rounded-md text-slate-500 hover:text-slate-900 hover:bg-slate-200/60"
          aria-label={mode === 'viewer' ? 'Close file' : 'Close side panel'} title={mode === 'viewer' ? 'Close file' : 'Close side panel (Ctrl+.)'}><X className="w-4 h-4" /></button>
      </div>
      <div className="flex-1 min-h-0 relative">
        <div className={mode === 'browser' ? 'absolute inset-0 border-t border-indigo-100/80' : 'hidden'}><Browser hidden={mode !== 'browser' || overlayOpen} /></div>
        {mode === 'viewer' && <div className="absolute inset-0 border-t border-indigo-100/80"><Viewer item={viewing} onClose={() => setMode('overview')} /></div>}
        {mode === 'overview' && (
          <div className="absolute inset-0 overflow-y-auto">
            <section className="px-4 pb-3"><Timeline items={timeline(thread, jobs)} /></section>
            <section className="px-4 py-3 border-t border-slate-200/70">
              <p className="text-[13px] font-semibold text-slate-800 mb-2">Outputs</p>
              <Outputs artifacts={artifacts} thread={thread} onOpen={openOutput} />
            </section>
            <div className="border-t border-slate-200/70"><Used thread={thread} tools={tools} memStats={memStats} /></div>
          </div>
        )}
      </div>
    </aside>
  );
}
