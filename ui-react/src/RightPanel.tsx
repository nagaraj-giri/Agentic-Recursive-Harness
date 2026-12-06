// Right side panel (Antigravity 2.0 UX): Overview launcher with Search/URL pill,
// Customize Sections, Review (live diffs), Open File, Terminal, Browser, Side Question,
// Plugins, and Artifact Viewer + TopRightControls (Chat menu, Overview popover, Pane toggle).
// @ts-nocheck
import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api, inv, on } from './api';
import { md } from './md';

const icon = (paths) => ({ className = 'w-4 h-4' }) => (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" className={className} aria-hidden="true">{paths}</svg>
);

const SearchI = icon(<><circle cx="11" cy="11" r="8" /><path d="m21 21-4.3-4.3" /></>);
const MoreV = icon(<><circle cx="12" cy="5" r="1.2" fill="currentColor" stroke="none" /><circle cx="12" cy="12" r="1.2" fill="currentColor" stroke="none" /><circle cx="12" cy="19" r="1.2" fill="currentColor" stroke="none" /></>);
const ReviewI = icon(<><rect width="14" height="16" x="5" y="4" rx="2" /><path d="M9 10h6" /><path d="M12 7v6" /><path d="M9 16h6" /></>);
const FileI = icon(<><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" /><path d="M14 2v4a2 2 0 0 0 2 2h4" /></>);
const FolderI = icon(<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />);
const TermI = icon(<><rect width="18" height="14" x="3" y="5" rx="2" /><path d="m7 10 3 2-3 2" /><path d="M12 14h5" /></>);
const Globe = icon(<><circle cx="12" cy="12" r="10" /><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" /><path d="M2 12h20" /></>);
const SideQI = icon(<><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" /><path d="M12 7v4" /><path d="M10 9h4" /></>);
const PlugI = icon(<path d="M19.439 7.85c-.049.322.059.648.289.878l1.568 1.568c.47.47.706 1.087.706 1.704s-.235 1.233-.706 1.704l-1.611 1.611a.98.98 0 0 1-.837.276c-.47-.07-.802-.48-.968-.925a2.501 2.501 0 1 0-3.214 3.214c.446.166.855.497.925.968a.979.979 0 0 1-.276.837l-1.61 1.61a2.404 2.404 0 0 1-1.705.707 2.402 2.402 0 0 1-1.704-.706l-1.568-1.568a1.026 1.026 0 0 0-.877-.29c-.493.074-.84.504-1.02.968a2.5 2.5 0 1 1-3.237-3.237c.464-.18.894-.527.967-1.02a1.026 1.026 0 0 0-.289-.877l-1.568-1.568A2.402 2.402 0 0 1 1.998 12c0-.617.236-1.234.706-1.704L4.23 8.77c.24-.24.581-.353.917-.303.515.077.877.528 1.073 1.01a2.5 2.5 0 1 0 3.259-3.259c-.482-.196-.933-.558-1.01-1.073-.05-.336.062-.676.303-.917l1.525-1.525A2.402 2.402 0 0 1 12 1.998c.617 0 1.234.236 1.704.706l1.568 1.568c.23.23.556.338.877.29.493-.074.84-.504 1.02-.968a2.5 2.5 0 1 1 3.237 3.237c-.464.18-.894.527-.967 1.02Z" />);
const Left = icon(<path d="m15 18-6-6 6-6" />);
const Right = icon(<path d="m9 18 6-6-6-6" />);
const Reload = icon(<><path d="M21 12a9 9 0 1 1-3-6.7L21 8" /><path d="M21 3v5h-5" /></>);
const Ext = icon(<><path d="M15 3h6v6" /><path d="M10 14 21 3" /><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" /></>);
const X = icon(<><path d="M18 6 6 18" /><path d="m6 6 12 12" /></>);
const CheckI = icon(<path d="M20 6 9 17l-5-5" />);
const PencilI = icon(<><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z" /><path d="m15 5 4 4" /></>);
const PinI = icon(<><path d="M12 17v5" /><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z" /></>);
const ArchiveI = icon(<><rect width="20" height="5" x="2" y="3" rx="1" /><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8" /><path d="M10 12h4" /></>);
const SplitI = icon(<><rect width="7" height="16" x="3" y="4" rx="1" /><rect width="7" height="16" x="14" y="4" rx="1" /></>);
const CopyI = icon(<><rect width="14" height="14" x="8" y="8" rx="2" /><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" /></>);
const OverviewI = icon(<><rect width="18" height="16" x="3" y="4" rx="2" /><path d="M7 9h10" /><path d="M7 13h6" /><path d="M7 17h4" /></>);
const PaneRightI = icon(<><rect width="18" height="18" x="3" y="3" rx="2" /><path d="M15 3v18" /></>);
const BellI = icon(<><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9" /><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0" /></>);
const Chart = icon(<><path d="M3 3v18h18" /><path d="M18 17V9" /><path d="M13 17V5" /><path d="M8 17v-3" /></>);
const UpDirI = icon(<><path d="m9 14-4-4 4-4" /><path d="M5 10h11a4 4 0 0 1 0 8h-1" /></>);
const LinkI = icon(<><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" /></>);
const ExpandI = icon(<><path d="M15 3h6v6" /><path d="M9 21H3v-6" /><path d="M21 3l-7 7" /><path d="M3 21l7-7" /></>);
const ShrinkI = icon(<><path d="M4 14h6v6" /><path d="M20 10h-6V4" /><path d="M14 10l7-7" /><path d="M3 21l7-7" /></>);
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
const TYPE_LABEL = { doc: 'Doc', sheet: 'Sheet', chart: 'Chart', slides: 'Slides', html: 'Artifact', json: 'Data', image: 'Image', file: 'File' };
export { KIND, TYPE_LABEL };

const base = (p) => String(p || '').split(/[\\/]/).filter(Boolean).pop() || String(p || '');
const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch { return u; } };
const lsGet = (k, d) => { try { const v = localStorage.getItem(k); return v == null ? d : JSON.parse(v); } catch { return d; } };
const lsSet = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* ignore */ } };
const looksLikeUrl = (s) => {
  const t = String(s || '').trim();
  if (!t || /\s/.test(t)) return false;
  if (/^https?:\/\//i.test(t) || /^localhost(:\d+)?/i.test(t) || /^127\.0\.0\.1(:\d+)?/.test(t)) return true;
  return /^[a-z0-9-]+(\.[a-z0-9-]+)+([/?#].*)?$/i.test(t);
};

// ------------------------------------------------------------------ Customizable Sections
export const ALL_SECTIONS = [
  { id: 'pull_requests', label: 'Pull Requests' },
  { id: 'subagents', label: 'Subagents' },
  { id: 'side_questions', label: 'Side Questions' },
  { id: 'background_tasks', label: 'Background Tasks' },
  { id: 'goals', label: 'Goals' },
  { id: 'documents', label: 'Documents' },
  { id: 'artifacts', label: 'Artifacts' },
  { id: 'links', label: 'Links' },
  { id: 'modified_files', label: 'Modified Files' },
  { id: 'uploads', label: 'Uploads' },
  { id: 'skills_used', label: 'Skills Used' },
];

const DEFAULT_SECTIONS = Object.fromEntries(ALL_SECTIONS.map((s) => [s.id, true]));

export function useRightPaneSections() {
  const [sections, setSections] = useState(() => ({ ...DEFAULT_SECTIONS, ...lsGet('arh.rightpane.sections', {}) }));
  const toggle = (id) => {
    setSections((prev) => {
      const next = { ...prev, [id]: !prev[id] };
      lsSet('arh.rightpane.sections', next);
      window.dispatchEvent(new CustomEvent('arh-sections-sync', { detail: next }));
      return next;
    });
  };
  useEffect(() => {
    const sync = (e) => { if (e.detail) setSections(e.detail); };
    window.addEventListener('arh-sections-sync', sync);
    return () => window.removeEventListener('arh-sections-sync', sync);
  }, []);
  return [sections, toggle];
}

function CustomizeSectionsMenu({ sections, onToggle, onClose, align = 'right' }) {
  return (
    <>
      <div className="fixed inset-0 z-40" onClick={onClose} />
      <div className={`absolute ${align === 'right' ? 'right-0' : 'left-0'} top-8 z-50 w-56 bg-white rounded-2xl shadow-xl border border-slate-200/80 py-2 select-none`}>
        <p className="px-3.5 py-1.5 text-[12px] font-medium text-slate-400">Customize Sections</p>
        <div className="max-h-[540px] overflow-y-auto">
          {ALL_SECTIONS.map((s) => (
            <button
              key={s.id}
              type="button"
              onClick={() => onToggle(s.id)}
              className="w-full flex items-center justify-between px-3.5 py-2 text-[13px] text-slate-800 hover:bg-slate-100/80 transition text-left"
            >
              <span>{s.label}</span>
              {sections[s.id] && <CheckI className="w-3.5 h-3.5 text-slate-700" />}
            </button>
          ))}
        </div>
      </div>
    </>
  );
}

// ------------------------------------------------------------------ Shared session data derivation
const asArr = (v) => (Array.isArray(v) ? v : []);
const asStr = (v) => (typeof v === 'string' ? v : '');

function extractSkillToken(raw) {
  const s = asStr(raw).trim();
  if (!s) return null;
  const toolMatch = s.match(/(?:Tool|Skill):\s*([a-z0-9_.:/-]+)/i);
  if (toolMatch) return toolMatch[1];
  const labeledBracket = s.match(/\[(OpenDesign|MCP):\s*([^\]]+)\]/i);
  if (labeledBracket) return `${labeledBracket[1]}: ${labeledBracket[2].trim()}`;
  const qualifiedBracket = s.match(/\[([a-z0-9_-]+[./:][a-z0-9_.:/-]+)\]/i);
  if (qualifiedBracket) return qualifiedBracket[1];
  const dotMatch = s.match(/^([a-z0-9_-]+[.:/][a-z0-9_.:/-]+)$/i);
  if (dotMatch) return dotMatch[1];
  const bracketMatch = s.match(/\[([a-z0-9_.:/-]+)\]/i);
  if (bracketMatch && !/^(fact|episode|rule|preference|goal|note|memory|plan|step)$/i.test(bracketMatch[1])) {
    return bracketMatch[1];
  }
  return null;
}

function useSessionSections({ thread, jobs, artifacts, modifiedFiles, sideQuestions }) {
  return useMemo(() => {
    const safeModified = asArr(modifiedFiles);
    const safeSideQ = asArr(sideQuestions);
    if (!thread || typeof thread !== 'object') {
      return {
        pull_requests: [],
        subagents: [],
        side_questions: safeSideQ,
        background_tasks: [],
        goals: [],
        documents: [],
        artifacts: [],
        links: [],
        modified_files: safeModified,
        uploads: [],
        skills_used: [],
      };
    }

    const c = (thread.context && typeof thread.context === 'object' && !Array.isArray(thread.context)) ? thread.context : {};
    const msgs = asArr(thread.messages);
    const mine = new Set(asArr(thread.jobIds));
    const safeJobs = asArr(jobs);
    const safeArts = asArr(artifacts);
    const threadJobs = safeJobs.filter((j) => j && mine.has(j.id));
    const subagents = safeJobs.filter(
      (j) => j && (mine.has(j.id) || (j.parent_id && mine.has(j.parent_id))) && (j.parent_id || (j.agent && j.agent !== 'default'))
    );
    const goals = [];
    for (const j of threadJobs) {
      const phases = asArr(j.plan?.phases);
      if (phases.length) phases.forEach((ph) => { if (ph) goals.push({ title: ph.name || '', state: ph.state || 'pending', jobId: j.id }); });
      else goals.push({ title: j.title || j.request || '', state: j.status, jobId: j.id });
    }
    const sortedArts = [...safeArts]
      .filter((a) => a && mine.has(a.job))
      .sort((a, b) => (b.at || 0) - (a.at || 0));
    const docs = sortedArts.filter((a) => KIND(a.file) === 'doc');

    const linksSet = new Set(asArr(c.links).filter((u) => typeof u === 'string' && u.trim()));
    msgs.forEach((m) => {
      if (!m || typeof m !== 'object') return;
      const txt = asStr(m.text) || asStr(m.realText);
      if (!txt) return;
      const matches = txt.match(/https?:\/\/[^\s)>"'`]+/g) || [];
      matches.forEach((u) => linksSet.add(u.replace(/[.,;]+$/, '')));
    });
    const links = Array.from(linksSet).slice(0, 20);
    const pull_requests = links.filter((u) => /https?:\/\/(?:github\.com\/[^/]+\/[^/]+\/pull\/\d+|gitlab\.com\/.+\/-\/merge_requests\/\d+)/i.test(u));

    const uploadsMap = new Map();
    asArr(c.uploads).forEach((u) => {
      if (!u) return;
      const name = typeof u === 'string' ? u : (typeof u === 'object' ? (u.name || u.path) : '');
      if (typeof name === 'string' && name && !uploadsMap.has(name)) {
        uploadsMap.set(name, typeof u === 'string' ? { name: u } : u);
      }
    });
    msgs.forEach((m) => {
      if (!m || typeof m !== 'object') return;
      const txt = asStr(m.text);
      if (!txt) return;
      for (const re of [/\[File:\s*([^\]]+)\]/g, /\[Attached file:\s*([^\]]+)\]/g]) {
        let match;
        while ((match = re.exec(txt)) !== null) {
          const name = match[1].trim();
          if (name && !uploadsMap.has(name)) uploadsMap.set(name, { name });
        }
      }
    });

    const skillsSet = new Set(
      [...asArr(c.skills), ...asArr(c.connectors)].filter((v) => typeof v === 'string' && v.trim())
    );
    msgs.forEach((m) => {
      if (!m || typeof m !== 'object') return;
      const stepSources = [
        ...asArr(m.steps),
        ...asArr(m.thinking?.steps),
        ...asArr(m.agentJob?.steps),
      ];
      stepSources.forEach((st) => {
        const s = typeof st === 'string' ? st : (st && typeof st === 'object' ? (asStr(st.text) || asStr(st.name)) : '');
        const tok = extractSkillToken(s);
        if (tok) skillsSet.add(tok);
      });
      const dsText = asStr(m.text);
      if (dsText) {
        const dsMatches = dsText.match(/\[Design system:\s*([^\]]+)\]/gi) || [];
        dsMatches.forEach((tag) => {
          const val = tag.replace(/^\[Design system:\s*/i, '').replace(/\]$/, '').trim();
          if (val) skillsSet.add(`OpenDesign: ${val}`);
        });
      }
    });

    return {
      pull_requests,
      subagents,
      side_questions: safeSideQ,
      background_tasks: threadJobs,
      goals,
      documents: docs,
      artifacts: sortedArts,
      links,
      modified_files: safeModified,
      uploads: Array.from(uploadsMap.values()),
      skills_used: Array.from(skillsSet),
    };
  }, [thread, jobs, artifacts, modifiedFiles, sideQuestions]);
}

// ------------------------------------------------------------------ Thumbnails (shared with Home)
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
      <div className={`${className} relative overflow-hidden rounded-lg border border-slate-200 bg-white pointer-events-none`}>
        <iframe title="" tabIndex={-1} aria-hidden="true" sandbox="" srcDoc={html}
          style={{ width: '400%', height: '400%', transform: 'scale(0.25)', transformOrigin: '0 0' }} className="border-0 absolute inset-0" />
      </div>
    );
  }
  const Icon = k === 'chart' ? Chart : FileI;
  const tint = k === 'chart' ? 'from-sky-100 to-indigo-100 text-sky-600' : k === 'sheet' ? 'from-emerald-50 to-teal-100 text-emerald-600' : k === 'doc' ? 'from-amber-50 to-orange-100 text-amber-600' : 'from-slate-50 to-slate-100 text-slate-600';
  return <div className={`${className} rounded-lg border border-slate-200 bg-gradient-to-br ${tint} flex items-center justify-center`}><Icon className="w-6 h-6" /></div>;
}

// ------------------------------------------------------------------ Output Viewer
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
    try { option = JSON.parse(text); } catch { setErr('This chart file is not valid JSON.'); return; }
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

function SheetTable({ rows }) {
  if (!rows.length) return <p className="p-3 text-xs text-slate-400">Empty sheet.</p>;
  const [head, ...body] = rows;
  return (
    <table className="text-[11px] border-collapse min-w-full select-text">
      <thead className="sticky top-0 bg-slate-50"><tr>{head.map((c, i) => <th key={i} className="text-left font-semibold px-2 py-1 border border-slate-200 whitespace-nowrap">{c}</th>)}</tr></thead>
      <tbody>{body.map((r, i) => <tr key={i}>{head.map((_, j) => <td key={j} className="px-2 py-1 border border-slate-100 align-top">{r[j] ?? ''}</td>)}</tr>)}</tbody>
    </table>
  );
}

function isBinaryFileName(fname) {
  const lower = String(fname || '').toLowerCase();
  return /\.(png|jpe?g|gif|webp|ico|bmp|tiff?|xlsx|xls|docx|doc|pptx|ppt|pdf|zip|tar|gz|7z|rar|exe|dll|so|dylib|bin|wasm|mp3|mp4|wav|avi|mov|ttf|woff2?|eot)$/i.test(lower);
}

function Viewer({ item }) {
  const [state, setState] = useState({ loading: true, text: '', error: '' });
  useEffect(() => {
    if (!item) return;
    const fname = item.localPath || item.file || '';
    if (isBinaryFileName(fname)) {
      setState({ loading: false, text: '', error: 'Preview is not available for this binary or image file type yet.' });
      return;
    }
    setState({ loading: true, text: '', error: '' });
    if (item.localPath) {
      api.localReadFile(item.localPath)
        .then((v) => setState({ loading: false, text: v.text, error: '' }))
        .catch((e) => setState({ loading: false, text: '', error: String(e) }));
      return;
    }
    api.artifact(item.job, item.file)
      .then((v) => setState({ loading: false, text: v.text, error: '' }))
      .catch((e) => setState({ loading: false, text: '', error: String(e) }));
  }, [item?.job, item?.file, item?.localPath]);
  if (!item) return <div className="p-6 text-center text-xs text-slate-400">Select an artifact or file to preview.</div>;
  const fname = item.localPath || item.file || '';
  const k = KIND(fname);
  return (
    <div className="h-full flex flex-col bg-white">
      {item.localPath && <p className="px-3 py-1.5 text-[11px] font-mono text-slate-400 truncate border-b border-slate-100">{item.localPath}</p>}
      <div className="flex-1 min-h-0 overflow-auto">
        {state.loading ? <p className="p-4 text-xs text-slate-400">Opening…</p>
          : state.error ? <p className="p-4 text-xs text-rose-600">{state.error}</p>
          : k === 'chart' ? <ChartFrame text={state.text} />
          : (k === 'html' || k === 'slides') ? <iframe title={fname} sandbox="allow-scripts" srcDoc={state.text} className="w-full h-full border-0" />
          : k === 'sheet' ? <SheetTable rows={csvRows(state.text)} />
          : k === 'doc' && fname.toLowerCase().endsWith('.md') ? <div className="md p-4 text-xs text-slate-700 select-text" dangerouslySetInnerHTML={{ __html: md(state.text) }} />
          : <pre className="p-4 text-[11.5px] font-mono whitespace-pre-wrap break-words text-slate-800 select-text leading-relaxed">{state.text}</pre>}
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ Built-in Browser (Native WebView2)
function Browser({ sessionKey, savedUrl = '', savedOpen = false, onBrowserStateChange, hidden, pendingUrl, onConsumedUrl }) {
  const slot = useRef(null);
  const [url, setUrl] = useState(savedUrl);
  const [input, setInput] = useState(savedUrl);
  const [open, setOpen] = useState(Boolean(savedOpen && savedUrl));
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const visible = open && !hidden;
  const activeRef = useRef({ sessionKey, open, hidden });
  activeRef.current = { sessionKey, open, hidden };
  const onChangeRef = useRef(onBrowserStateChange);
  onChangeRef.current = onBrowserStateChange;
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);

  const rect = () => {
    const r = slot.current?.getBoundingClientRect();
    return r ? { x: r.left, y: r.top, w: r.width, h: r.height } : { x: 0, y: 0, w: 0, h: 0 };
  };
  const sync = () => {
    if (open && !hidden) inv('browser_bounds', { ...rect(), visible: true }).catch(() => {});
    else inv('browser_bounds', { x: 0, y: 0, w: 0, h: 0, visible: false }).catch(() => {});
  };

  const go = async (target) => {
    const t = (target ?? input).trim();
    if (!t) return;
    const startKey = sessionKey;
    setError(''); setLoading(true);
    try {
      const r = await inv('browser_open', { url: t, ...rect() });
      if (!mountedRef.current || activeRef.current.sessionKey !== startKey) return;
      setOpen(true); setUrl(r.url); setInput(r.url);
      onChangeRef.current?.({ browserUrl: r.url, browserOpen: true });
      if (activeRef.current.hidden) inv('browser_bounds', { ...rect(), visible: false }).catch(() => {});
    } catch (e) {
      if (!mountedRef.current || activeRef.current.sessionKey !== startKey) return;
      setError(String(e)); setLoading(false);
    }
  };

  // Sync per-chat URL and open state when switching chats or starting New Chat
  useEffect(() => {
    const nextOpen = Boolean(savedOpen && savedUrl);
    setUrl(savedUrl || '');
    setInput(savedUrl || '');
    setOpen(nextOpen);
    setError('');
    setLoading(false);
    if (!nextOpen) {
      inv('browser_bounds', { x: 0, y: 0, w: 0, h: 0, visible: false }).catch(() => {});
    }
  }, [sessionKey]);

  // Keep native WebView2 synced to the restored chat's URL when Browser becomes visible
  useEffect(() => {
    if (!open || hidden || !url || pendingUrl) return;
    if (url !== (savedUrl || '') || open !== Boolean(savedOpen && savedUrl)) return;
    const startKey = sessionKey;
    inv('browser_cmd', { cmd: 'url' })
      .then((res) => {
        if (!mountedRef.current || activeRef.current.sessionKey !== startKey || activeRef.current.hidden) return;
        const cur = String(res?.url || '').replace(/\/+$/, '');
        const target = String(url || '').replace(/\/+$/, '');
        if (!res?.open || cur !== target) {
          return inv('browser_open', { url, ...rect() });
        }
        return inv('browser_bounds', { ...rect(), visible: true });
      })
      .catch(() => {});
  }, [sessionKey, open, hidden, url]);

  useEffect(() => {
    if (!pendingUrl || hidden) return;
    const target = pendingUrl;
    const timer = setTimeout(() => {
      if (!mountedRef.current || activeRef.current.hidden) return;
      onConsumedUrl?.();
      go(target);
    }, 60);
    return () => clearTimeout(timer);
  }, [pendingUrl, hidden]);

  useEffect(() => {
    const u1 = on('browser://nav', ({ url: navUrl }) => {
      if (!activeRef.current.open || activeRef.current.hidden) return;
      setUrl(navUrl); setInput(navUrl);
      onChangeRef.current?.({ browserUrl: navUrl, browserOpen: true });
    });
    const u2 = on('browser://load', ({ url: loadUrl, done }) => {
      if (!activeRef.current.open || activeRef.current.hidden) return;
      setLoading(!done);
      if (done) {
        setUrl(loadUrl); setInput(loadUrl);
        onChangeRef.current?.({ browserUrl: loadUrl, browserOpen: true });
      }
    });
    return () => { u1.then((f) => f()); u2.then((f) => f()); };
  }, []);

  useLayoutEffect(() => {
    sync();
    if (!slot.current) return;
    const ro = new ResizeObserver(sync);
    ro.observe(slot.current);
    window.addEventListener('resize', sync);
    return () => { ro.disconnect(); window.removeEventListener('resize', sync); };
  });

  const cmd = (c) => {
    const startKey = sessionKey;
    return inv('browser_cmd', { cmd: c }).then((r) => {
      if (!mountedRef.current || activeRef.current.sessionKey !== startKey) return;
      if (c === 'close') {
        setOpen(false);
        onChangeRef.current?.({ browserOpen: false });
      } else if (r?.url) {
        setUrl(r.url); setInput(r.url);
        onChangeRef.current?.({ browserUrl: r.url });
      }
    }).catch((e) => {
      if (mountedRef.current && activeRef.current.sessionKey === startKey) setError(String(e));
    });
  };
  const btn = 'p-1.5 rounded-lg text-slate-500 hover:text-slate-900 hover:bg-slate-100 disabled:opacity-35';
  return (
    <div className="h-full flex flex-col bg-white">
      <form onSubmit={(e) => { e.preventDefault(); go(); }} className="flex items-center gap-1 px-2.5 py-2 border-b border-slate-200/80">
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('back')} title="Back"><Left className="w-3.5 h-3.5" /></button>
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('forward')} title="Forward"><Right className="w-3.5 h-3.5" /></button>
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('reload')} title="Reload"><Reload className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} /></button>
        <div className="flex-1 flex items-center gap-1.5 bg-slate-50 border border-slate-200 rounded-full px-3 py-1 min-w-0 focus-within:border-sky-500 focus-within:bg-white">
          <Globe className="w-3.5 h-3.5 text-slate-400 shrink-0" />
          <input aria-label="Address" value={input} onChange={(e) => setInput(e.target.value)} onFocus={(e) => e.target.select()} placeholder="Search or enter a URL" className="flex-1 min-w-0 bg-transparent text-[12px] text-slate-800 focus:outline-none select-text" />
        </div>
        <button type="button" className={btn} disabled={!open} onClick={() => cmd('external')} title="Open in default browser"><Ext className="w-3.5 h-3.5" /></button>
        {open && <button type="button" className={btn} onClick={() => cmd('close')} title="Close page"><X className="w-3.5 h-3.5" /></button>}
      </form>
      {error && <p className="px-3 py-1.5 text-[11px] text-rose-600 bg-rose-50">{error}</p>}
      <div ref={slot} className="flex-1 min-h-0 relative bg-white">
        {!open && (
          <div className="absolute inset-0 flex flex-col items-center justify-center gap-2.5 p-6 text-center">
            <Globe className="w-7 h-7 text-slate-400" />
            <p className="text-[13px] font-medium text-slate-800">Built-in Browser</p>
            <p className="text-[12px] text-slate-400 max-w-[240px]">Enter a URL above to browse inside Musaid. Your sign-ins persist across sessions.</p>
            {url && <button type="button" onClick={() => go(url)} className="text-[12px] font-medium text-sky-600 hover:underline truncate max-w-full">Reopen {host(url)}</button>}
          </div>
        )}
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ Review (Line Diff Viewer)
function computeLineDiff(before, after) {
  const a = String(before || '').split(/\r?\n/);
  const b = String(after || '').split(/\r?\n/);
  const out = [];
  let i = 0, j = 0;
  const max = Math.max(a.length, b.length);
  if (a.length === 1 && a[0] === '' && b.length > 0) {
    return b.map((line, idx) => ({ type: 'add', line, n: idx + 1 }));
  }
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      out.push({ type: 'same', line: a[i], n: j + 1 });
      i++; j++;
    } else if (j < b.length && (i >= a.length || a[i] !== b[j])) {
      const lookA = a.slice(i, i + 6).indexOf(b[j]);
      const lookB = b.slice(j, j + 6).indexOf(a[i]);
      if (lookA > 0 && (lookB < 0 || lookA <= lookB)) {
        out.push({ type: 'del', line: a[i], n: i + 1 });
        i++;
      } else if (lookB > 0) {
        out.push({ type: 'add', line: b[j], n: j + 1 });
        j++;
      } else {
        if (i < a.length) { out.push({ type: 'del', line: a[i], n: i + 1 }); i++; }
        if (j < b.length) { out.push({ type: 'add', line: b[j], n: j + 1 }); j++; }
      }
    }
    if (out.length > max + 400) break;
  }
  return out;
}

function ReviewView({ modifiedFiles, selectedPath, onSelectPath, onClear }) {
  const active = modifiedFiles.find((f) => f.path === selectedPath) || modifiedFiles[0] || null;
  const diff = useMemo(() => active ? computeLineDiff(active.before, active.after) : [], [active]);
  const added = diff.filter((d) => d.type === 'add').length;
  const removed = diff.filter((d) => d.type === 'del').length;

  if (!modifiedFiles.length) {
    return (
      <div className="h-full flex flex-col items-center justify-center text-center p-6 bg-white">
        <ReviewI className="w-7 h-7 text-slate-300 mb-2.5" />
        <p className="text-[13px] font-medium text-slate-700">No modified files yet</p>
        <p className="text-[12px] text-slate-400 mt-1 max-w-[240px]">Files created or edited by Musaid (`laptop.write_file` / `laptop.edit_file`) appear here with live diffs.</p>
      </div>
    );
  }
  return (
    <div className="h-full flex flex-col bg-white">
      <div className="border-b border-slate-100 max-h-40 overflow-y-auto px-2 py-1.5 space-y-0.5">
        <div className="flex items-center justify-between px-2 py-1">
          <span className="text-[11px] font-medium text-slate-400 uppercase tracking-wide">Changed ({modifiedFiles.length})</span>
          <button onClick={onClear} className="text-[11px] text-slate-400 hover:text-slate-700">Clear</button>
        </div>
        {modifiedFiles.map((f) => (
          <button
            key={f.path}
            onClick={() => onSelectPath(f.path)}
            className={`w-full flex items-center gap-2 px-2 py-1.5 rounded-lg text-left text-[12.5px] transition ${active?.path === f.path ? 'bg-slate-100 text-slate-900 font-medium' : 'text-slate-600 hover:bg-slate-50'}`}
            title={f.path}
          >
            <FileI className="w-3.5 h-3.5 text-slate-400 shrink-0" />
            <span className="flex-1 truncate">{base(f.path)}</span>
            <span className={`text-[10px] px-1.5 py-0.5 rounded font-medium ${f.op === 'create' ? 'bg-emerald-50 text-emerald-700' : 'bg-amber-50 text-amber-700'}`}>{f.op}</span>
          </button>
        ))}
      </div>
      {active && (
        <div className="flex-1 min-h-0 flex flex-col">
          <div className="px-3 py-1.5 border-b border-slate-100 flex items-center justify-between gap-2 bg-slate-50/70">
            <span className="text-[11px] font-mono text-slate-500 truncate" title={active.path}>{active.path}</span>
            <span className="text-[11px] font-mono shrink-0">
              <span className="text-emerald-600">+{added}</span>{' '}
              <span className="text-rose-600">-{removed}</span>
            </span>
          </div>
          <div className="flex-1 min-h-0 overflow-auto font-mono text-[11.5px] leading-5 select-text">
            {diff.map((d, i) => (
              <div key={i} className={`px-3 whitespace-pre-wrap break-all ${d.type === 'add' ? 'bg-emerald-50 text-emerald-900' : d.type === 'del' ? 'bg-rose-50 text-rose-900 line-through decoration-rose-300' : 'text-slate-600'}`}>
                <span className="inline-block w-4 select-none opacity-60">{d.type === 'add' ? '+' : d.type === 'del' ? '-' : ' '}</span>
                {d.line}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

// ------------------------------------------------------------------ Open File (Local Explorer)
function OpenFileView({ sessionKey, threadId, draftSessionKey, cwd, filter, onChangeCwd, onChangeFilter, onOpenLocalFile }) {
  const [cwdInput, setCwdInput] = useState(cwd || 'Desktop\\app\\arh');
  const [data, setData] = useState({ path: '', parent: null, entries: [] });
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState('');
  const sessionKeyRef = useRef(sessionKey);
  sessionKeyRef.current = sessionKey;
  const reqIdRef = useRef(0);
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);

  const load = async (target) => {
    const reqId = ++reqIdRef.current;
    const startSession = sessionKey;
    const startThreadId = threadId;
    const startDraftKey = draftSessionKey;
    setLoading(true); setErr('');
    try {
      const r = await api.localListDir(target);
      if (!mountedRef.current || sessionKeyRef.current !== startSession || reqIdRef.current !== reqId) return;
      setData(r);
      setCwdInput(r.path);
      onChangeCwd?.(r.path, startThreadId, startDraftKey);
    } catch (e) {
      if (!mountedRef.current || sessionKeyRef.current !== startSession || reqIdRef.current !== reqId) return;
      if (target === 'Desktop\\app\\arh') {
        try {
          const r = await api.localListDir('');
          if (!mountedRef.current || sessionKeyRef.current !== startSession || reqIdRef.current !== reqId) return;
          setData(r);
          setCwdInput(r.path);
          onChangeCwd?.(r.path, startThreadId, startDraftKey);
        } catch (e2) {
          if (!mountedRef.current || sessionKeyRef.current !== startSession || reqIdRef.current !== reqId) return;
          setErr(String(e2));
        }
      } else {
        setErr(String(e));
      }
    } finally {
      if (mountedRef.current && sessionKeyRef.current === startSession && reqIdRef.current === reqId) {
        setLoading(false);
      }
    }
  };
  useEffect(() => {
    setData({ path: '', parent: null, entries: [] });
    setErr('');
    const start = cwd || 'Desktop\\app\\arh';
    setCwdInput(start);
    load(start);
  }, [sessionKey]);

  const filtered = (data.entries || []).filter((e) => !String(filter || '').trim() || e.name.toLowerCase().includes(String(filter).trim().toLowerCase()));
  return (
    <div className="h-full flex flex-col bg-white">
      <form onSubmit={(e) => { e.preventDefault(); load(cwdInput); }} className="px-3 py-2 border-b border-slate-100 flex items-center gap-1.5">
        <button type="button" disabled={!data.parent} onClick={() => data.parent && load(data.parent)} title="Up folder" className="p-1.5 rounded-lg text-slate-500 hover:bg-slate-100 disabled:opacity-30"><UpDirI className="w-3.5 h-3.5" /></button>
        <input value={cwdInput} onChange={(e) => setCwdInput(e.target.value)} className="flex-1 min-w-0 text-[11.5px] font-mono bg-slate-50 border border-slate-200 rounded-lg px-2.5 py-1 text-slate-700 focus:outline-none focus:border-sky-500" />
        <button type="submit" className="px-2 py-1 text-[11px] font-medium text-slate-600 hover:bg-slate-100 rounded-lg">Go</button>
      </form>
      <div className="px-3 py-1.5 border-b border-slate-100">
        <input value={filter || ''} onChange={(e) => onChangeFilter?.(e.target.value)} placeholder="Filter files in folder…" className="w-full text-[12px] bg-transparent text-slate-700 placeholder:text-slate-400 focus:outline-none" />
      </div>
      {err && <p className="px-3 py-2 text-xs text-rose-600 bg-rose-50">{err}</p>}
      <div className="flex-1 min-h-0 overflow-y-auto py-1">
        {loading ? <p className="p-4 text-xs text-slate-400">Loading…</p> : filtered.map((e) => (
          <button
            key={e.path}
            onClick={() => e.is_dir ? load(e.path) : onOpenLocalFile(e.path)}
            className="w-full flex items-center gap-2.5 px-3.5 py-1.5 text-left text-[12.5px] text-slate-700 hover:bg-slate-100/80 transition"
          >
            {e.is_dir ? <FolderI className="w-4 h-4 text-slate-400 shrink-0" /> : <FileI className="w-4 h-4 text-slate-400 shrink-0" />}
            <span className="flex-1 truncate">{e.name}</span>
            {!e.is_dir && <span className="text-[10.5px] text-slate-400 shrink-0">{e.size < 1024 ? `${e.size} B` : `${(e.size / 1024).toFixed(1)} KB`}</span>}
          </button>
        ))}
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ Interactive Terminal
function TerminalView({ sessionKey, threadId, draftSessionKey, cwd = '~', entries = [], onChangeCwd, onChangeEntries, onCompleteRun }) {
  const [cmd, setCmd] = useState('');
  const [runningMap, setRunningMap] = useState({});
  const running = Boolean(runningMap[sessionKey]);
  const endRef = useRef(null);
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);

  useEffect(() => { setCmd(''); }, [sessionKey]);
  useEffect(() => { endRef.current?.scrollIntoView({ behavior: 'smooth' }); }, [entries.length, running, sessionKey]);

  const run = async (e) => {
    e.preventDefault();
    const c = cmd.trim();
    if (!c || running) return;
    const startSession = sessionKey;
    const startThreadId = threadId;
    const startDraftKey = draftSessionKey;
    const startCwd = cwd;
    setCmd('');
    setRunningMap((prev) => ({ ...prev, [startSession]: true }));
    try {
      const r = await api.localRunPowershell(c, startCwd === '~' ? '' : startCwd);
      const nextCwd = r.cwd || startCwd;
      const entry = { cmd: c, cwd: nextCwd, code: r.exit_code, stdout: r.stdout, stderr: r.stderr, at: Date.now() };
      onCompleteRun?.({ entry, nextCwd: r.cwd || null }, startThreadId, startDraftKey);
    } catch (err) {
      const entry = { cmd: c, cwd: startCwd, code: 1, stdout: '', stderr: String(err), at: Date.now() };
      onCompleteRun?.({ entry, nextCwd: null }, startThreadId, startDraftKey);
    } finally {
      if (mountedRef.current) {
        setRunningMap((prev) => {
          const next = { ...prev };
          delete next[startSession];
          return next;
        });
      }
    }
  };

  return (
    <div className="h-full flex flex-col bg-[#0f172a] text-slate-100 font-mono text-[11.5px]">
      <div className="flex items-center justify-between px-3 py-1.5 border-b border-slate-800 bg-slate-900/90 text-[11px]">
        <div className="flex items-center gap-1.5 min-w-0 flex-1">
          <span className="text-slate-400">PS</span>
          <input value={cwd} onChange={(e) => onChangeCwd?.(e.target.value)} className="bg-transparent text-slate-300 focus:outline-none truncate flex-1" title="Working directory" />
        </div>
        <button type="button" onClick={() => onChangeEntries?.([])} className="text-slate-400 hover:text-white px-1.5">Clear</button>
      </div>
      <div className="flex-1 min-h-0 overflow-y-auto p-3 space-y-3 select-text">
        {entries.length === 0 && <p className="text-slate-500">PowerShell ready. Run a command below.</p>}
        {entries.map((e, i) => (
          <div key={i} className="space-y-1">
            <div className="flex items-center gap-1.5 text-sky-300">
              <span className="text-emerald-400">❯</span>
              <span className="break-all">{e.cmd}</span>
              <span className={`ml-auto text-[10px] ${e.code === 0 ? 'text-emerald-400' : 'text-rose-400'}`}>exit {e.code}</span>
            </div>
            {e.stdout && <pre className="whitespace-pre-wrap break-words text-slate-200 leading-relaxed">{e.stdout}</pre>}
            {e.stderr && <pre className="whitespace-pre-wrap break-words text-rose-300 leading-relaxed">{e.stderr}</pre>}
          </div>
        ))}
        {running && <p className="text-amber-300 animate-pulse">Running…</p>}
        <div ref={endRef} />
      </div>
      <form onSubmit={run} className="flex items-center gap-2 px-3 py-2 border-t border-slate-800 bg-slate-900">
        <span className="text-emerald-400">❯</span>
        <input
          value={cmd}
          onChange={(e) => setCmd(e.target.value)}
          disabled={running}
          placeholder="Enter PowerShell command…"
          className="flex-1 bg-transparent text-slate-100 placeholder:text-slate-500 focus:outline-none"
        />
      </form>
    </div>
  );
}

// ------------------------------------------------------------------ Side Question (Per-Chat Scratch Chat)
function SideQuestionView({ sessionKey, threadId, draftSessionKey, items, onAdd, onClear, modelChoice, effort }) {
  const [q, setQ] = useState('');
  const [busyMap, setBusyMap] = useState({});
  const busy = Boolean(busyMap[sessionKey]);
  const endRef = useRef(null);
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);
  useEffect(() => { setQ(''); }, [sessionKey]);
  useEffect(() => { endRef.current?.scrollIntoView({ behavior: 'smooth' }); }, [items.length, busy, sessionKey]);

  const ask = async (e) => {
    e.preventDefault();
    const text = q.trim();
    if (!text || busy) return;
    const startSession = sessionKey;
    const startThreadId = threadId;
    const startDraftKey = draftSessionKey;
    setQ('');
    setBusyMap((prev) => ({ ...prev, [startSession]: true }));
    try {
      const r = await api.askOnce(text, modelChoice?.provider, modelChoice?.model, effort || 'Medium');
      onAdd({ id: Date.now(), q: text, a: r.answer || r.text || '(no response)', at: Date.now() }, startThreadId, startDraftKey);
    } catch (err) {
      onAdd({ id: Date.now(), q: text, a: `Error: ${err}`, at: Date.now(), error: true }, startThreadId, startDraftKey);
    } finally {
      if (mountedRef.current) {
        setBusyMap((prev) => {
          const next = { ...prev };
          delete next[startSession];
          return next;
        });
      }
    }
  };

  return (
    <div className="h-full flex flex-col bg-white">
      {items.length > 0 && (
        <div className="flex items-center justify-between px-3.5 py-1.5 border-b border-slate-100 text-[11px] text-slate-400">
          <span>{items.length} question{items.length === 1 ? '' : 's'}</span>
          {onClear && <button type="button" onClick={onClear} className="hover:text-slate-700">Clear</button>}
        </div>
      )}
      <div className="flex-1 min-h-0 overflow-y-auto p-3.5 space-y-4">
        {items.length === 0 && (
          <div className="py-10 text-center">
            <SideQI className="w-7 h-7 text-slate-300 mx-auto mb-2" />
            <p className="text-[13px] font-medium text-slate-700">Side Question</p>
            <p className="text-[12px] text-slate-400 mt-1 max-w-[230px] mx-auto">Ask quick follow-ups or check facts without cluttering your main chat thread.</p>
          </div>
        )}
        {items.map((it) => (
          <div key={it.id} className="space-y-1.5">
            <div className="bg-slate-100 text-slate-800 rounded-xl px-3 py-2 text-[12.5px] font-medium whitespace-pre-wrap">{it.q}</div>
            <div className={`text-[12.5px] leading-relaxed select-text ${it.error ? 'text-rose-600' : 'text-slate-700 md'}`} dangerouslySetInnerHTML={{ __html: md(it.a) }} />
          </div>
        ))}
        {busy && <p className="text-xs text-slate-400 animate-pulse">Thinking…</p>}
        <div ref={endRef} />
      </div>
      <form onSubmit={ask} className="p-2.5 border-t border-slate-200/80 flex items-center gap-2">
        <input
          value={q}
          onChange={(e) => setQ(e.target.value)}
          disabled={busy}
          placeholder="Ask a quick side question…"
          className="flex-1 text-[12.5px] bg-slate-50 border border-slate-200 rounded-full px-3.5 py-1.5 text-slate-800 focus:outline-none focus:border-sky-500 focus:bg-white"
        />
        <button type="submit" disabled={busy || !q.trim()} className="p-2 rounded-full bg-slate-900 text-white hover:bg-slate-700 disabled:opacity-35"><Send className="w-3.5 h-3.5" /></button>
      </form>
    </div>
  );
}

// ------------------------------------------------------------------ Plugins & MCP 2.0 Quick View
function PluginsView({ tools, plugins = [], mcpServers = [], onTogglePlugin, onRefreshMcp, onOpenFullPlugins }) {
  const [localServers, setLocalServers] = useState(mcpServers);
  const [mcpInfo, setMcpInfo] = useState(null);
  const [copied, setCopied] = useState(false);
  const [busyServer, setBusyServer] = useState('');

  useEffect(() => { setLocalServers(mcpServers); }, [mcpServers]);

  const reload = async () => {
    try {
      const list = await api.mcpList();
      if (Array.isArray(list)) setLocalServers(list);
      onRefreshMcp?.();
    } catch { /* ignore */ }
  };

  useEffect(() => {
    reload();
    api.arhMcpServerInfo().then((v) => setMcpInfo(v)).catch(() => {});
  }, []);

  const toggleMcpEnabled = async (item) => {
    const st = item.status || item;
    const cfg = item.config || {};
    const name = st.name;
    if (!name) return;
    setBusyServer(name);
    try {
      const nextEnabled = st.enabled === false ? true : !(cfg.enabled !== false && st.enabled !== false);
      await api.mcpSaveServer(name, { ...cfg, enabled: nextEnabled });
      if (nextEnabled) await api.mcpReconnect(name).catch(() => {});
      await reload();
    } finally {
      setBusyServer('');
    }
  };

  const reconnectMcp = async (name) => {
    if (!name) return;
    setBusyServer(name);
    try {
      await api.mcpReconnect(name);
      await reload();
    } finally {
      setBusyServer('');
    }
  };

  return (
    <div className="h-full overflow-y-auto bg-white p-3.5 space-y-4">
      {mcpInfo && (
        <div className="rounded-xl border border-slate-200 p-3 space-y-2">
          <div className="flex items-center justify-between">
            <span className="text-[12.5px] font-semibold text-slate-800">Musaid Local MCP 2.0 Server</span>
            <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-emerald-50 text-emerald-700 font-medium">Live</span>
          </div>
          <p className="text-[11px] font-mono text-slate-500 truncate">{mcpInfo.url}</p>
          <button
            type="button"
            onClick={() => { navigator.clipboard?.writeText(mcpInfo.claude_config_snippet || ''); setCopied(true); setTimeout(() => setCopied(false), 1500); }}
            className="text-[11.5px] font-medium text-sky-600 hover:underline"
          >
            {copied ? 'Copied mcp.json snippet ✓' : 'Copy mcp.json snippet'}
          </button>
        </div>
      )}
      <div>
        <div className="flex items-center justify-between mb-1.5">
          <p className="text-[11.5px] font-medium text-slate-400">MCP Servers ({localServers.length})</p>
          {onOpenFullPlugins && <button type="button" onClick={onOpenFullPlugins} className="text-[11.5px] text-sky-600 hover:underline">Manage</button>}
        </div>
        {localServers.length === 0 ? <p className="text-xs text-slate-400">No external MCP servers configured.</p> : (
          <div className="space-y-1.5">
            {localServers.map((s) => {
              const st = s.status || s;
              const name = st.name || 'server';
              const connected = Boolean(st.connected);
              const enabled = st.enabled !== false && s.config?.enabled !== false;
              const toolCount = Array.isArray(st.tools) ? st.tools.length : (st.tool_count ?? 0);
              const skillCount = Array.isArray(st.skills) ? st.skills.length : 0;
              const busy = busyServer === name;
              return (
                <div key={name} className="px-2.5 py-2 rounded-lg bg-slate-50 text-[12px] space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-medium text-slate-800 truncate">{name}</span>
                    <span className={`text-[10.5px] shrink-0 ${connected ? 'text-emerald-600' : st.error ? 'text-rose-500' : 'text-slate-400'}`}>
                      {connected ? `${toolCount} tools${skillCount ? ` · ${skillCount} skills` : ''}` : !enabled ? 'disabled' : 'offline'}
                    </span>
                  </div>
                  <div className="flex items-center gap-2 text-[11px]">
                    <button type="button" disabled={busy} onClick={() => reconnectMcp(name)} className="text-sky-600 hover:underline disabled:opacity-40">
                      {busy ? 'Working…' : 'Reconnect'}
                    </button>
                    <button type="button" disabled={busy} onClick={() => toggleMcpEnabled(s)} className="text-slate-500 hover:text-slate-800 hover:underline disabled:opacity-40">
                      {enabled ? 'Disable' : 'Enable'}
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
      {plugins.length > 0 && (
        <div>
          <div className="flex items-center justify-between mb-1.5">
            <p className="text-[11.5px] font-medium text-slate-400">Connectors & Skills ({plugins.filter((p) => p.installed).length}/{plugins.length})</p>
            {onOpenFullPlugins && <button type="button" onClick={onOpenFullPlugins} className="text-[11.5px] text-sky-600 hover:underline">Browse all</button>}
          </div>
          <div className="space-y-1">
            {plugins.slice(0, 10).map((p) => (
              <div key={p.id} className="flex items-center justify-between px-2.5 py-1.5 rounded-lg hover:bg-slate-50 text-[12px]">
                <div className="min-w-0 pr-2">
                  <p className="font-medium text-slate-800 truncate">{p.name}</p>
                  <p className="text-[10.5px] text-slate-400 truncate">{p.category}</p>
                </div>
                {onTogglePlugin && (
                  <button
                    type="button"
                    onClick={() => onTogglePlugin(p.id)}
                    className={`px-2 py-0.5 rounded-md text-[11px] font-medium shrink-0 transition ${p.installed ? 'bg-indigo-50 text-[#635BFF]' : 'bg-slate-100 text-slate-600 hover:bg-slate-200'}`}
                  >
                    {p.installed ? 'Enabled' : 'Enable'}
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
      <div>
        <p className="text-[11.5px] font-medium text-slate-400 mb-1.5">Registered Tools ({(tools || []).length})</p>
        <div className="space-y-0.5">
          {(tools || []).map((t) => (
            <div key={t.name} className="px-2 py-1 rounded hover:bg-slate-50">
              <p className="text-[12px] font-mono text-slate-700">{t.name}</p>
              {t.description && <p className="text-[11px] text-slate-400 truncate">{t.description}</p>}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ Shared Section List Renderer
function SessionSectionsList({
  data,
  sections,
  filterQuery,
  onOpenReview,
  onOpenArtifact,
  onOpenBrowser,
  onOpenSideQ,
  onOpenPlugins,
  onOpenFiles,
  onOpenLocalFile,
}) {
  const q = String(filterQuery || '').trim().toLowerCase();
  const match = (s) => !q || String(s || '').toLowerCase().includes(q);
  const [expandedTaskId, setExpandedTaskId] = useState(null);

  const renderSection = (id, label, items, renderItem) => {
    if (!sections[id]) return null;
    const visible = (items || []).filter((it) =>
      match(typeof it === 'string' ? it : (it.title || it.file || it.path || it.name || it.q || ''))
    );
    if (!visible.length) return null;
    return (
      <div key={id} className="pt-3 mt-2 border-t border-slate-100">
        <div className="flex items-center gap-2 px-1 mb-1.5">
          <span className="text-[12px] font-medium text-slate-400">{label}</span>
          <span className="text-[11px] font-medium text-slate-500 bg-slate-100 px-1.5 py-0.2 rounded-full">{visible.length}</span>
        </div>
        <div className="space-y-0.5">{visible.slice(0, 12).map(renderItem)}</div>
      </div>
    );
  };

  return (
    <div>
      {renderSection('pull_requests', 'Pull Requests', data.pull_requests, (u) => (
        <button key={u} type="button" onClick={() => onOpenBrowser(u)} className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition" title={u}>
          <LinkI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 truncate">{u.replace(/^https?:\/\//, '')}</span>
        </button>
      ))}
      {renderSection('modified_files', 'Modified Files', data.modified_files, (f) => (
        <button key={f.path} type="button" onClick={() => onOpenReview(f.path)} className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition" title={f.path}>
          <FileI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 truncate">{base(f.path)}</span>
          <span className="text-[10.5px] text-slate-400">{f.op}</span>
        </button>
      ))}
      {renderSection('artifacts', 'Artifacts', data.artifacts, (a) => (
        <button key={a.job + a.file} type="button" onClick={() => onOpenArtifact(a)} className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition" title={a.file}>
          <FileI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 truncate">{base(a.file)}</span>
          <span className="text-[10.5px] text-slate-400">{TYPE_LABEL[KIND(a.file)]}</span>
        </button>
      ))}
      {renderSection('background_tasks', 'Background Tasks', data.background_tasks, (j) => {
        const jobArt = (data.artifacts || []).find((a) => a.job === j.id);
        const open = expandedTaskId === j.id;
        return (
          <div key={j.id}>
            <button
              type="button"
              onClick={() => jobArt ? onOpenArtifact(jobArt) : setExpandedTaskId(open ? null : j.id)}
              className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition"
            >
              <span className={`w-2 h-2 rounded-full shrink-0 ${j.status === 'done' ? 'bg-emerald-500' : j.status === 'failed' ? 'bg-rose-500' : 'bg-sky-500 animate-pulse'}`} />
              <span className="flex-1 truncate">{j.title || j.request}</span>
              <span className="text-[10.5px] text-slate-400">{j.status}</span>
            </button>
            {open && !jobArt && (
              <p className="px-6 py-1 text-[11px] text-slate-500 break-words">{j.result || j.request || j.status}</p>
            )}
          </div>
        );
      })}
      {renderSection('subagents', 'Subagents', data.subagents, (j) => {
        const jobArt = (data.artifacts || []).find((a) => a.job === j.id);
        const open = expandedTaskId === 'sub-' + j.id;
        return (
          <div key={j.id}>
            <button
              type="button"
              onClick={() => jobArt ? onOpenArtifact(jobArt) : setExpandedTaskId(open ? null : 'sub-' + j.id)}
              className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition"
            >
              <span className="w-2 h-2 rounded-full bg-indigo-500 shrink-0" />
              <span className="flex-1 truncate">{j.agent || j.title}</span>
              <span className="text-[10.5px] text-slate-400">{j.status}</span>
            </button>
            {open && !jobArt && (
              <p className="px-6 py-1 text-[11px] text-slate-500 break-words">{j.result || j.request || j.status}</p>
            )}
          </div>
        );
      })}
      {renderSection('side_questions', 'Side Questions', data.side_questions, (sq) => (
        <button key={sq.id} type="button" onClick={onOpenSideQ} className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition">
          <SideQI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 truncate">{sq.q}</span>
        </button>
      ))}
      {renderSection('goals', 'Goals', data.goals, (g, idx) => (
        <button
          key={idx}
          type="button"
          onClick={() => {
            const jobArt = g.jobId && (data.artifacts || []).find((a) => a.job === g.jobId);
            if (jobArt) onOpenArtifact(jobArt);
          }}
          className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition"
        >
          <span className="text-[11px] text-slate-400">{g.state === 'done' ? '✓' : '○'}</span>
          <span className="flex-1 truncate">{g.title}</span>
        </button>
      ))}
      {renderSection('documents', 'Documents', data.documents, (a) => (
        <button key={'doc-' + a.job + a.file} type="button" onClick={() => onOpenArtifact(a)} className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition">
          <FileI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 truncate">{base(a.file)}</span>
        </button>
      ))}
      {renderSection('links', 'Links', data.links, (u) => (
        <button key={u} type="button" onClick={() => onOpenBrowser(u)} className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition" title={u}>
          <LinkI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 truncate">{host(u)}</span>
        </button>
      ))}
      {renderSection('uploads', 'Uploads', data.uploads, (u, idx) => {
        const name = typeof u === 'string' ? u : (u?.name || u?.path || `upload-${idx}`);
        const localPath = typeof u === 'object' ? u?.path : null;
        return (
          <button
            key={name + idx}
            type="button"
            onClick={() => localPath && onOpenLocalFile ? onOpenLocalFile(localPath) : onOpenFiles?.()}
            className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition"
            title={localPath || name}
          >
            <FileI className="w-4 h-4 text-slate-400 shrink-0" />
            <span className="flex-1 truncate">{base(name)}</span>
          </button>
        );
      })}
      {renderSection('skills_used', 'Skills Used', data.skills_used, (sk) => (
        <button
          key={sk}
          type="button"
          onClick={() => onOpenPlugins?.()}
          className="w-full flex items-center gap-2.5 px-1.5 py-1.5 rounded-lg text-left text-[13px] text-slate-700 hover:bg-slate-100/80 transition"
        >
          <FileI className="w-4 h-4 text-slate-400 shrink-0" />
          <span className="flex-1 truncate">{sk}</span>
        </button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ Top-Right Header Controls (Screenshots 1 & 2)
export function TopRightControls({
  thread,
  jobs,
  artifacts,
  modifiedFiles = [],
  sideQuestions = [],
  plugins = [],
  mcpServers = [],
  onTogglePlugin,
  isRightSidebarOpen,
  isRightPaneExpanded = false,
  onToggleRightPane,
  onToggleExpandRightPane,
  onOpenPaneMode,
  onOpenReviewFile,
  onOpenArtifact,
  onOpenBrowserUrl,
  onOpenLocalFile,
  onOpenFullPlugins,
  onRenameChat,
  onPinChat,
  onArchiveChat,
  onCopyChat,
  unreadAlerts,
  isAlertsOpen,
  onToggleAlerts,
  onOverlayChange,
}) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [subMenu, setSubMenu] = useState(null); // 'split' | 'copy' | 'plugins' | null
  const [renaming, setRenaming] = useState(false);
  const [renameVal, setRenameVal] = useState('');
  const [overviewOpen, setOverviewOpen] = useState(false);
  const [customizeOpen, setCustomizeOpen] = useState(false);
  const [copiedNote, setCopiedNote] = useState('');
  const [sections, toggleSection] = useRightPaneSections();

  useEffect(() => {
    onOverlayChange?.(menuOpen || overviewOpen || customizeOpen);
    return () => onOverlayChange?.(false);
  }, [menuOpen, overviewOpen, customizeOpen, onOverlayChange]);

  useEffect(() => {
    if (!menuOpen) {
      setSubMenu(null);
      setRenaming(false);
    }
  }, [menuOpen]);

  const data = useSessionSections({ thread, jobs, artifacts, modifiedFiles, sideQuestions });
  const iconBtn = (active) =>
    `relative w-8 h-8 rounded-full flex items-center justify-center transition cursor-pointer ${active ? 'bg-slate-200/80 text-slate-900' : 'text-slate-600 hover:bg-slate-100 hover:text-slate-900'}`;

  const submitInlineRename = (e) => {
    e?.preventDefault();
    const trimmed = renameVal.trim();
    if (thread && trimmed) onRenameChat?.(thread.id, trimmed);
    setRenaming(false);
    setMenuOpen(false);
  };

  const triggerCopy = (kind) => {
    if (!thread) return;
    onCopyChat?.(kind);
    setCopiedNote(kind);
    setTimeout(() => { setCopiedNote(''); setMenuOpen(false); }, 650);
  };

  return (
    <div className="flex items-center gap-1 relative select-none">
      {/* Alerts Bell */}
      <button type="button" onClick={onToggleAlerts} className={iconBtn(isAlertsOpen)} title="Alerts" aria-label="Alerts">
        <BellI className="w-[17px] h-[17px]" />
        {unreadAlerts > 0 && (
          <span className="absolute top-0.5 right-0.5 min-w-[14px] h-[14px] px-1 rounded-full bg-rose-500 text-white text-[9px] font-bold flex items-center justify-center">
            {unreadAlerts > 99 ? '99+' : unreadAlerts}
          </span>
        )}
      </button>

      {/* ⋮ Chat Actions Menu (Screenshot 1) */}
      <div className="relative">
        <button type="button" onClick={() => { setMenuOpen((v) => !v); setOverviewOpen(false); setCustomizeOpen(false); }} className={iconBtn(menuOpen)} title="More actions" aria-label="More actions">
          <MoreV className="w-[17px] h-[17px]" />
        </button>
        {menuOpen && (
          <>
            <div className="fixed inset-0 z-30" onClick={() => setMenuOpen(false)} />
            <div className="absolute right-0 top-10 z-40 w-52 bg-white rounded-2xl shadow-xl border border-slate-200/80 py-1.5 text-[13.5px] text-slate-700">
              {thread && (
                <>
                  {renaming ? (
                    <form onSubmit={submitInlineRename} className="px-2.5 py-1.5 space-y-1.5">
                      <input
                        autoFocus
                        value={renameVal}
                        onChange={(e) => setRenameVal(e.target.value)}
                        onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); setRenaming(false); } }}
                        aria-label="Rename chat"
                        className="w-full text-[12.5px] border border-sky-400 rounded-lg px-2.5 py-1 text-slate-900 focus:outline-none select-text"
                      />
                      <div className="flex justify-end gap-1">
                        <button type="button" onClick={() => setRenaming(false)} className="px-2 py-0.5 text-[11px] rounded-md text-slate-500 hover:bg-slate-100">Cancel</button>
                        <button type="submit" disabled={!renameVal.trim()} className="px-2 py-0.5 text-[11px] font-medium rounded-md bg-slate-900 text-white disabled:opacity-40">Save</button>
                      </div>
                    </form>
                  ) : (
                    <button
                      type="button"
                      onMouseEnter={() => setSubMenu(null)}
                      onClick={() => { setRenameVal(thread.title || ''); setRenaming(true); }}
                      className="w-full flex items-center gap-3 px-3.5 py-2 hover:bg-slate-100/80 text-left"
                    >
                      <PencilI className="w-4 h-4 text-slate-500" /><span>Rename</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onMouseEnter={() => setSubMenu(null)}
                    onClick={() => { setMenuOpen(false); onPinChat?.(thread.id); }}
                    className="w-full flex items-center gap-3 px-3.5 py-2 hover:bg-slate-100/80 text-left"
                  >
                    <PinI className="w-4 h-4 text-slate-500" /><span>{thread.pinned ? 'Unpin' : 'Pin'}</span>
                  </button>
                  <button
                    type="button"
                    onMouseEnter={() => setSubMenu(null)}
                    onClick={() => { setMenuOpen(false); onArchiveChat?.(thread.id); }}
                    className="w-full flex items-center gap-3 px-3.5 py-2 hover:bg-slate-100/80 text-left"
                  >
                    <ArchiveI className="w-4 h-4 text-slate-500" /><span>{thread.archived ? 'Unarchive' : 'Archive'}</span>
                  </button>
                  <div className="my-1 border-t border-slate-100" />
                </>
              )}

              {/* Split > */}
              <div className="relative" onMouseEnter={() => setSubMenu('split')}>
                <button
                  type="button"
                  onClick={() => setSubMenu((s) => (s === 'split' ? null : 'split'))}
                  className="w-full flex items-center justify-between px-3.5 py-2 hover:bg-slate-100/80 text-left"
                >
                  <span className="flex items-center gap-3"><SplitI className="w-4 h-4 text-slate-500" /><span>Split</span></span>
                  <Right className="w-3.5 h-3.5 text-slate-400" />
                </button>
                {subMenu === 'split' && (
                  <div className="absolute right-full top-0 mr-1.5 w-48 bg-white rounded-2xl shadow-xl border border-slate-200/80 py-1.5 z-50 text-[13px] text-slate-700">
                    <button type="button" onClick={() => { setMenuOpen(false); onToggleRightPane(); }} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80">
                      {isRightSidebarOpen ? 'Close Side Pane' : 'Open Side Pane'}
                    </button>
                    <button type="button" onClick={() => { setMenuOpen(false); onOpenPaneMode('review'); }} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80">Open Review</button>
                    <button type="button" onClick={() => { setMenuOpen(false); onOpenPaneMode('files'); }} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80">Open Files</button>
                    <button type="button" onClick={() => { setMenuOpen(false); onOpenPaneMode('terminal'); }} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80">Open Terminal</button>
                    <button type="button" onClick={() => { setMenuOpen(false); onOpenPaneMode('browser'); }} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80">Open Browser</button>
                    <button type="button" onClick={() => { setMenuOpen(false); onOpenPaneMode('side-question'); }} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80">Open Side Question</button>
                  </div>
                )}
              </div>

              <div className="my-1 border-t border-slate-100" />

              {/* Copy > */}
              <div className="relative" onMouseEnter={() => setSubMenu('copy')}>
                <button
                  type="button"
                  onClick={() => setSubMenu((s) => (s === 'copy' ? null : 'copy'))}
                  className="w-full flex items-center justify-between px-3.5 py-2 hover:bg-slate-100/80 text-left"
                >
                  <span className="flex items-center gap-3"><CopyI className="w-4 h-4 text-slate-500" /><span>{copiedNote ? 'Copied ✓' : 'Copy'}</span></span>
                  <Right className="w-3.5 h-3.5 text-slate-400" />
                </button>
                {subMenu === 'copy' && (
                  <div className="absolute right-full top-0 mr-1.5 w-52 bg-white rounded-2xl shadow-xl border border-slate-200/80 py-1.5 z-50 text-[13px] text-slate-700">
                    <button type="button" disabled={!thread} onClick={() => triggerCopy('markdown')} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80 disabled:opacity-40">
                      {copiedNote === 'markdown' ? 'Copied Markdown ✓' : 'Copy Conversation'}
                    </button>
                    <button type="button" disabled={!thread} onClick={() => triggerCopy('last-reply')} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80 disabled:opacity-40">
                      {copiedNote === 'last-reply' ? 'Copied Reply ✓' : 'Copy Last Reply'}
                    </button>
                    <button type="button" disabled={!thread} onClick={() => triggerCopy('title')} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80 disabled:opacity-40">
                      {copiedNote === 'title' ? 'Copied Title ✓' : 'Copy Chat Title'}
                    </button>
                  </div>
                )}
              </div>

              <div className="my-1 border-t border-slate-100" />

              {/* Plugins > */}
              <div className="relative" onMouseEnter={() => setSubMenu('plugins')}>
                <button
                  type="button"
                  onClick={() => setSubMenu((s) => (s === 'plugins' ? null : 'plugins'))}
                  className="w-full flex items-center justify-between px-3.5 py-2 hover:bg-slate-100/80 text-left"
                >
                  <span className="flex items-center gap-3"><PlugI className="w-4 h-4 text-slate-500" /><span>Plugins</span></span>
                  <Right className="w-3.5 h-3.5 text-slate-400" />
                </button>
                {subMenu === 'plugins' && (
                  <div className="absolute right-full top-0 mr-1.5 w-56 max-h-72 overflow-y-auto bg-white rounded-2xl shadow-xl border border-slate-200/80 py-1.5 z-50 text-[13px] text-slate-700">
                    <button type="button" onClick={() => { setMenuOpen(false); onOpenPaneMode('plugins'); }} className="w-full px-3.5 py-1.5 text-left font-medium hover:bg-slate-100/80">
                      Open Plugins Pane
                    </button>
                    {onOpenFullPlugins && (
                      <button type="button" onClick={() => { setMenuOpen(false); onOpenFullPlugins(); }} className="w-full px-3.5 py-1.5 text-left hover:bg-slate-100/80">
                        Manage Plugins & MCP
                      </button>
                    )}
                    {mcpServers.length > 0 && (
                      <>
                        <div className="my-1 border-t border-slate-100" />
                        <p className="px-3.5 py-1 text-[10.5px] font-medium text-slate-400 uppercase tracking-wide">MCP Servers</p>
                        {mcpServers.map((s) => {
                          const st = s.status || s;
                          return (
                            <button key={st.name} type="button" onClick={() => { setMenuOpen(false); onOpenPaneMode('plugins'); }} className="w-full flex items-center justify-between px-3.5 py-1.5 text-left hover:bg-slate-100/80">
                              <span className="truncate">{st.name}</span>
                              <span className={`text-[10px] ${st.connected ? 'text-emerald-600' : 'text-slate-400'}`}>{st.connected ? 'on' : 'off'}</span>
                            </button>
                          );
                        })}
                      </>
                    )}
                    {plugins.length > 0 && (
                      <>
                        <div className="my-1 border-t border-slate-100" />
                        <p className="px-3.5 py-1 text-[10.5px] font-medium text-slate-400 uppercase tracking-wide">Quick Toggle</p>
                        {plugins.slice(0, 6).map((p) => (
                          <button key={p.id} type="button" onClick={() => onTogglePlugin?.(p.id)} className="w-full flex items-center justify-between px-3.5 py-1.5 text-left hover:bg-slate-100/80">
                            <span className="truncate">{p.name}</span>
                            {p.installed && <CheckI className="w-3.5 h-3.5 text-slate-700 shrink-0" />}
                          </button>
                        ))}
                      </>
                    )}
                  </div>
                )}
              </div>
            </div>
          </>
        )}
      </div>

      {/* Overview Popover Button (Screenshot 2) */}
      <div className="relative">
        <button type="button" onClick={() => { setOverviewOpen((v) => !v); setMenuOpen(false); setCustomizeOpen(false); }} className={iconBtn(overviewOpen)} title="Overview" aria-label="Overview">
          <OverviewI className="w-[17px] h-[17px]" />
        </button>
        {overviewOpen && (
          <>
            <div className="fixed inset-0 z-30" onClick={() => { setOverviewOpen(false); setCustomizeOpen(false); }} />
            <div className="absolute right-0 top-10 z-40 w-72 bg-white rounded-2xl shadow-xl border border-slate-200/80 p-3 text-slate-800">
              <div className="flex items-center justify-between px-1 pb-2 relative">
                <span className="text-[13px] font-medium text-slate-400">Overview</span>
                <button type="button" onClick={() => setCustomizeOpen((v) => !v)} className="p-1 rounded-md text-slate-400 hover:text-slate-700 hover:bg-slate-100" title="Customize Sections" aria-label="Customize Sections">
                  <MoreV className="w-4 h-4" />
                </button>
                {customizeOpen && <CustomizeSectionsMenu sections={sections} onToggle={toggleSection} onClose={() => setCustomizeOpen(false)} />}
              </div>
              <div className="space-y-0.5 text-[13.5px]">
                {[
                  { id: 'review', label: 'Review', icon: ReviewI, badge: modifiedFiles.length || null },
                  { id: 'files', label: 'Files', icon: FileI },
                  { id: 'terminal', label: 'Terminal', icon: TermI },
                  { id: 'plugins', label: 'Plugins', icon: PlugI },
                ].map((item) => {
                  const Ico = item.icon;
                  return (
                    <button key={item.id} type="button" onClick={() => { setOverviewOpen(false); onOpenPaneMode(item.id); }} className="w-full flex items-center gap-3 px-2 py-2 rounded-xl hover:bg-slate-100/80 text-left text-slate-700 transition">
                      <Ico className="w-4 h-4 text-slate-500" />
                      <span className="flex-1">{item.label}</span>
                      {item.badge && <span className="text-[11px] px-1.5 py-0.2 rounded-full bg-slate-100 text-slate-600">{item.badge}</span>}
                    </button>
                  );
                })}
              </div>
              <div className="max-h-64 overflow-y-auto px-1">
                <SessionSectionsList
                  data={data}
                  sections={sections}
                  filterQuery=""
                  onOpenReview={(p) => { setOverviewOpen(false); onOpenReviewFile ? onOpenReviewFile(p) : onOpenPaneMode('review'); }}
                  onOpenArtifact={(a) => { setOverviewOpen(false); onOpenArtifact?.(a); }}
                  onOpenBrowser={(u) => { setOverviewOpen(false); onOpenBrowserUrl?.(u); }}
                  onOpenSideQ={() => { setOverviewOpen(false); onOpenPaneMode('side-question'); }}
                  onOpenPlugins={() => { setOverviewOpen(false); onOpenPaneMode('plugins'); }}
                  onOpenFiles={() => { setOverviewOpen(false); onOpenPaneMode('files'); }}
                  onOpenLocalFile={(p) => { setOverviewOpen(false); onOpenLocalFile ? onOpenLocalFile(p) : onOpenPaneMode('files'); }}
                />
              </div>
            </div>
          </>
        )}
      </div>

      {/* Expand / Fullscreen Right Pane (Screenshot 3, visible when side pane open) */}
      {isRightSidebarOpen && onToggleExpandRightPane && (
        <button
          type="button"
          onClick={onToggleExpandRightPane}
          className={iconBtn(isRightPaneExpanded)}
          title={isRightPaneExpanded ? 'Restore side pane width' : 'Expand side pane'}
          aria-label={isRightPaneExpanded ? 'Restore side pane width' : 'Expand side pane'}
        >
          {isRightPaneExpanded ? <ShrinkI className="w-[16px] h-[16px]" /> : <ExpandI className="w-[16px] h-[16px]" />}
        </button>
      )}

      {/* Right Pane Toggle Button */}
      <button type="button" onClick={onToggleRightPane} className={iconBtn(isRightSidebarOpen)} title="Toggle side pane (Ctrl+.)" aria-label="Toggle side pane">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" className="w-[17px] h-[17px]" aria-hidden="true">
          <rect width="18" height="18" x="3" y="3" rx="2" />
          {isRightSidebarOpen && <rect x="15" y="3" width="6" height="18" rx="1" fill="currentColor" stroke="none" />}
          <path d="M15 3v18" />
        </svg>
      </button>
    </div>
  );
}

// ------------------------------------------------------------------ Main Docked RightPanel (Screenshot 3)
export default function RightPanel({
  width,
  panelState,
  onPatchPanelState,
  onClose,
  thread,
  sessionKey,
  draftSessionKey,
  jobs,
  artifacts,
  tools,
  modifiedFiles = [],
  onClearModifiedFiles,
  sideQuestions = [],
  onAddSideQuestion,
  onClearSideQuestions,
  plugins = [],
  mcpServers = [],
  onTogglePlugin,
  onRefreshMcp,
  overlayOpen,
  onOverlayChange,
  modelChoice,
  effort,
  onOpenFullPlugins,
  pendingBrowserUrl,
  onConsumedBrowserUrl,
}) {
  const mode = panelState?.mode || 'overview';
  const viewing = panelState?.viewing || null;
  const query = panelState?.searchQuery || '';
  const selectedDiffPath = panelState?.selectedDiffPath || null;
  const currentThreadId = thread?.id || null;

  const setMode = (m) => onPatchPanelState?.({ mode: m }, currentThreadId, draftSessionKey);
  const setViewing = (v) => onPatchPanelState?.({ viewing: v }, currentThreadId, draftSessionKey);
  const setQuery = (q) => onPatchPanelState?.({ searchQuery: q }, currentThreadId, draftSessionKey);
  const setSelectedDiffPath = (p) => onPatchPanelState?.({ selectedDiffPath: p }, currentThreadId, draftSessionKey);

  const [customizeOpen, setCustomizeOpen] = useState(false);
  const [sections, toggleSection] = useRightPaneSections();
  const [localPendingUrl, setLocalPendingUrl] = useState('');

  useEffect(() => {
    onOverlayChange?.(customizeOpen);
    return () => onOverlayChange?.(false);
  }, [customizeOpen, onOverlayChange]);

  useEffect(() => () => {
    inv('browser_bounds', { x: 0, y: 0, w: 0, h: 0, visible: false }).catch(() => {});
  }, []);

  useEffect(() => {
    setCustomizeOpen(false);
    setLocalPendingUrl('');
  }, [sessionKey]);

  const data = useSessionSections({ thread, jobs, artifacts, modifiedFiles, sideQuestions });
  const activePendingUrl = pendingBrowserUrl || localPendingUrl;
  const consumeUrl = () => { setLocalPendingUrl(''); onConsumedBrowserUrl?.(); };

  const openBrowserWith = (url) => {
    setLocalPendingUrl(url);
    onPatchPanelState?.({ mode: 'browser', browserUrl: url, browserOpen: true }, currentThreadId, draftSessionKey);
  };

  const handleSearchSubmit = (e) => {
    e.preventDefault();
    const t = query.trim();
    if (!t) return;
    const target = looksLikeUrl(t)
      ? (/^https?:\/\//i.test(t) ? t : `https://${t}`)
      : t;
    setQuery('');
    openBrowserWith(target);
  };

  const openOutput = (a) => { onPatchPanelState?.({ viewing: a, mode: 'viewer' }, currentThreadId, draftSessionKey); };
  const openLocalFile = (localPath) => { onPatchPanelState?.({ viewing: { localPath, file: base(localPath) }, mode: 'viewer' }, currentThreadId, draftSessionKey); };

  const SUBVIEW_TITLES = {
    review: 'Review',
    files: 'Open File',
    terminal: 'Terminal',
    browser: 'Browser',
    'side-question': 'Side Question',
    plugins: 'Plugins',
    viewer: base(viewing?.localPath || viewing?.file || 'Preview'),
  };

  const isOverview = mode === 'overview' || !SUBVIEW_TITLES[mode];

  return (
    <aside style={{ width }} className="hidden md:flex flex-col bg-white border-l border-slate-200/80 shrink-0 min-h-0 select-none" aria-label="Side panel">
      {/* Header for sub-views (Overview has the clean Search/URL pill directly at top like Screenshot 3) */}
      {!isOverview && (
        <div className="flex items-center justify-between gap-2 px-3 h-11 border-b border-slate-200/80 shrink-0">
          <button
            type="button"
            onClick={() => setMode('overview')}
            className="flex items-center gap-1.5 text-[13px] font-medium text-slate-600 hover:text-slate-900 rounded-lg px-1.5 py-1 hover:bg-slate-100 transition truncate"
          >
            <Left className="w-4 h-4 shrink-0" />
            <span className="truncate">{SUBVIEW_TITLES[mode]}</span>
          </button>
          <button type="button" onClick={onClose} className="p-1.5 rounded-lg text-slate-400 hover:text-slate-800 hover:bg-slate-100" title="Close side panel">
            <X className="w-4 h-4" />
          </button>
        </div>
      )}

      <div className="flex-1 min-h-0 relative">
        {/* Keep native WebView2 Browser mounted so bounds & state survive mode switches */}
        <div className={mode === 'browser' ? 'absolute inset-0' : 'hidden'}>
          <Browser
            key={sessionKey}
            sessionKey={sessionKey}
            savedUrl={panelState?.browserUrl || ''}
            savedOpen={Boolean(panelState?.browserOpen)}
            onBrowserStateChange={(patch) => onPatchPanelState?.(patch, currentThreadId, draftSessionKey)}
            hidden={mode !== 'browser' || overlayOpen || customizeOpen}
            pendingUrl={activePendingUrl}
            onConsumedUrl={consumeUrl}
          />
        </div>

        {mode === 'viewer' && <div className="absolute inset-0"><Viewer item={viewing} /></div>}

        {mode === 'review' && (
          <div className="absolute inset-0">
            <ReviewView
              modifiedFiles={modifiedFiles}
              selectedPath={selectedDiffPath}
              onSelectPath={setSelectedDiffPath}
              onClear={() => onClearModifiedFiles?.()}
            />
          </div>
        )}

        {mode === 'files' && (
          <div className="absolute inset-0">
            <OpenFileView
              sessionKey={sessionKey}
              threadId={currentThreadId}
              draftSessionKey={draftSessionKey}
              cwd={panelState?.openFileCwd}
              filter={panelState?.openFileFilter}
              onChangeCwd={(v, tid, dkey) => onPatchPanelState?.({ openFileCwd: v }, tid ?? currentThreadId, dkey ?? draftSessionKey)}
              onChangeFilter={(v) => onPatchPanelState?.({ openFileFilter: v }, currentThreadId, draftSessionKey)}
              onOpenLocalFile={openLocalFile}
            />
          </div>
        )}

        {mode === 'terminal' && (
          <div className="absolute inset-0">
            <TerminalView
              sessionKey={sessionKey}
              threadId={currentThreadId}
              draftSessionKey={draftSessionKey}
              cwd={panelState?.terminalCwd || '~'}
              entries={panelState?.terminalHistory || []}
              onChangeCwd={(v) => onPatchPanelState?.({ terminalCwd: v }, currentThreadId, draftSessionKey)}
              onChangeEntries={(next) => onPatchPanelState?.({ terminalHistory: next }, currentThreadId, draftSessionKey)}
              onCompleteRun={({ entry, nextCwd }, tid, dkey) => {
                onPatchPanelState?.(
                  (cur) => ({
                    ...(nextCwd ? { terminalCwd: nextCwd } : {}),
                    terminalHistory: [...(Array.isArray(cur?.terminalHistory) ? cur.terminalHistory : []).slice(-25), entry],
                  }),
                  tid ?? currentThreadId,
                  dkey ?? draftSessionKey
                );
              }}
            />
          </div>
        )}

        {mode === 'side-question' && (
          <div className="absolute inset-0">
            <SideQuestionView
              sessionKey={sessionKey}
              threadId={currentThreadId}
              draftSessionKey={draftSessionKey}
              items={sideQuestions}
              onAdd={(item, tid, dkey) => onAddSideQuestion?.(item, tid ?? currentThreadId, dkey ?? draftSessionKey)}
              onClear={() => onClearSideQuestions?.()}
              modelChoice={modelChoice}
              effort={effort}
            />
          </div>
        )}

        {mode === 'plugins' && (
          <div className="absolute inset-0">
            <PluginsView
              tools={tools}
              plugins={plugins}
              mcpServers={mcpServers}
              onTogglePlugin={onTogglePlugin}
              onRefreshMcp={onRefreshMcp}
              onOpenFullPlugins={onOpenFullPlugins}
            />
          </div>
        )}

        {/* Overview Home State (exact Screenshot 3 UX) */}
        {isOverview && (
          <div className="absolute inset-0 overflow-y-auto px-4 pt-3.5 pb-6">
            {/* Search or enter a URL pill + Customize Sections ⋮ */}
            <div className="flex items-center gap-1.5 mb-4 relative">
              <form onSubmit={handleSearchSubmit} className="flex-1 flex items-center gap-2 rounded-full border border-slate-300/90 focus-within:border-sky-500 focus-within:ring-2 focus-within:ring-sky-500/20 px-3.5 py-2 bg-white transition">
                <SearchI className="w-4 h-4 text-slate-400 shrink-0" />
                <input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={(e) => { if (e.key === 'Escape' && query) { e.stopPropagation(); setQuery(''); } }}
                  placeholder="Search or enter a URL"
                  className="flex-1 min-w-0 bg-transparent text-[13px] text-slate-800 placeholder:text-slate-400 focus:outline-none select-text"
                />
                {query && (
                  <button type="button" onClick={() => setQuery('')} className="text-slate-400 hover:text-slate-700" aria-label="Clear search"><X className="w-3.5 h-3.5" /></button>
                )}
              </form>
              <button
                type="button"
                onClick={() => setCustomizeOpen((v) => !v)}
                className="p-1.5 rounded-full text-slate-400 hover:text-slate-700 hover:bg-slate-100 transition"
                title="Customize Sections"
                aria-label="Customize Sections"
              >
                <MoreV className="w-4 h-4" />
              </button>
              {customizeOpen && <CustomizeSectionsMenu sections={sections} onToggle={toggleSection} onClose={() => setCustomizeOpen(false)} />}
            </div>

            {/* Quick Action List (exact Screenshot 3 order) */}
            <div className="space-y-0.5 text-[13.5px] text-slate-700">
              {[
                { id: 'review', label: 'Review', icon: ReviewI, badge: modifiedFiles.length || null },
                { id: 'files', label: 'Open File', icon: FileI },
                { id: 'terminal', label: 'Terminal', icon: TermI },
                { id: 'browser', label: 'Browser', icon: Globe },
                { id: 'side-question', label: 'Side Question', icon: SideQI, badge: sideQuestions.length || null },
                { id: 'plugins', label: 'Plugins', icon: PlugI, chevron: true },
              ]
                .filter((a) => !query.trim() || a.label.toLowerCase().includes(query.trim().toLowerCase()))
                .map((action) => {
                  const Ico = action.icon;
                  return (
                    <button
                      key={action.id}
                      type="button"
                      onClick={() => setMode(action.id)}
                      className="w-full flex items-center gap-3 px-2 py-2 rounded-xl hover:bg-slate-100/80 text-left transition"
                    >
                      <Ico className="w-[17px] h-[17px] text-slate-500 shrink-0" />
                      <span className="flex-1">{action.label}</span>
                      {action.badge && <span className="text-[11px] font-medium px-1.5 py-0.2 rounded-full bg-slate-100 text-slate-600">{action.badge}</span>}
                      {action.chevron && <Right className="w-3.5 h-3.5 text-slate-400" />}
                    </button>
                  );
                })}
            </div>

            {/* Dynamic Customizable Sections */}
            <SessionSectionsList
              data={data}
              sections={sections}
              filterQuery={query}
              onOpenReview={(p) => { onPatchPanelState?.({ selectedDiffPath: p, mode: 'review' }); }}
              onOpenArtifact={openOutput}
              onOpenBrowser={openBrowserWith}
              onOpenSideQ={() => setMode('side-question')}
              onOpenPlugins={() => setMode('plugins')}
              onOpenFiles={() => setMode('files')}
              onOpenLocalFile={openLocalFile}
            />
          </div>
        )}
      </div>
    </aside>
  );
}
