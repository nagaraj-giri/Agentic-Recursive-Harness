// Spaces: Claude-style projects (name, description, goal, instructions, context files, chats)
// with ClickUp-style folders holding docs, notes, sheets, artifacts, live artifacts and tasks.
// @ts-nocheck
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { inv, on } from './api';
import { md } from './md';
import { ComposerPalette, ComposerActiveChips, useComposerAssist } from './ComposerAssist';

const icon = (paths) => ({ className = 'w-4 h-4' }) => (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={className} aria-hidden="true">{paths}</svg>
);
export const SpaceIcon = icon(<><rect x="3" y="3" width="7" height="7" rx="1.5" /><rect x="14" y="3" width="7" height="7" rx="1.5" /><rect x="3" y="14" width="7" height="7" rx="1.5" /><rect x="14" y="14" width="7" height="7" rx="1.5" /></>);
const FolderI = icon(<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />);
const DocI = icon(<><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" /><path d="M14 2v4a2 2 0 0 0 2 2h4" /><path d="M16 13H8" /><path d="M16 17H8" /></>);
const NoteI = icon(<><path d="M12 20h9" /><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z" /></>);
const SheetI = icon(<><rect x="3" y="3" width="18" height="18" rx="2" /><path d="M3 9h18" /><path d="M3 15h18" /><path d="M12 3v18" /></>);
const ArtI = icon(<><path d="m18 16 4-4-4-4" /><path d="m6 8-4 4 4 4" /><path d="m14.5 4-5 16" /></>);
const LiveI = icon(<><path d="M22 12h-4l-3 9L9 3l-3 9H2" /></>);
const TaskI = icon(<><circle cx="12" cy="12" r="9" /><path d="m8.5 12 2.5 2.5 4.5-5" /></>);
const Plus = icon(<><path d="M5 12h14" /><path d="M12 5v14" /></>);
const Up = icon(<><path d="m5 12 7-7 7 7" /><path d="M12 19V5" /></>);
const X = icon(<><path d="M18 6 6 18" /><path d="m6 6 12 12" /></>);
const Dots = icon(<><circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" /><circle cx="5" cy="12" r="1" /></>);
const Clip = icon(<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />);
const LinkI = icon(<><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" /></>);
const Chat = icon(<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />);
const Chev = icon(<path d="m9 18 6-6-6-6" />);

export const KINDS = {
  folder: { label: 'Folder', icon: FolderI, tint: 'text-amber-500' },
  doc: { label: 'Doc', icon: DocI, tint: 'text-sky-600' },
  note: { label: 'Note', icon: NoteI, tint: 'text-amber-600' },
  sheet: { label: 'Sheet', icon: SheetI, tint: 'text-emerald-600' },
  artifact: { label: 'Artifact', icon: ArtI, tint: 'text-[#635BFF]' },
  live: { label: 'Live artifact', icon: LiveI, tint: 'text-pink-600' },
  task: { label: 'Task', icon: TaskI, tint: 'text-slate-600' },
  opportunity: { label: 'Opportunity', icon: LiveI, tint: 'text-emerald-600' },
};
const CREATE = ['folder', 'doc', 'note', 'sheet', 'artifact', 'live', 'task'];
const STATUS = [{ id: 'todo', label: 'To do', c: 'bg-slate-100 text-slate-600' }, { id: 'doing', label: 'In progress', c: 'bg-sky-50 text-sky-700' }, { id: 'review', label: 'Review', c: 'bg-amber-50 text-amber-700' }, { id: 'done', label: 'Done', c: 'bg-emerald-50 text-emerald-700' }];
const PRIORITY = ['', 'Urgent', 'High', 'Normal', 'Low'];
const statusOf = (id) => STATUS.find((s) => s.id === id) || STATUS[0];
const btn = 'inline-flex items-center gap-1.5 text-xs font-semibold px-3 py-1.5 rounded-lg border transition disabled:opacity-50';
const ghost = `${btn} bg-white text-slate-700 border-indigo-100 hover:border-indigo-300`;
const primary = `${btn} bg-[#635BFF] text-white border-[#635BFF] hover:opacity-95`;
const field = 'w-full text-[13px] border border-indigo-100 rounded-xl px-3 py-2 text-slate-800 focus:outline-none focus:ring-2 focus:ring-[#635BFF]/40 select-text bg-white';
const ago = (ms) => { const s = Math.round((Date.now() - ms) / 1000); return s < 60 ? 'just now' : s < 3600 ? `${Math.floor(s / 60)}m ago` : s < 86400 ? `${Math.floor(s / 3600)}h ago` : new Date(ms).toLocaleDateString([], { day: 'numeric', month: 'short' }); };
const b64 = (file) => new Promise((res, rej) => { const r = new FileReader(); r.onload = () => res(String(r.result).split(',')[1] || ''); r.onerror = rej; r.readAsDataURL(file); });

export const spacesApi = {
  list: () => inv('space_list'),
  get: (id) => inv('space_get', { id }),
  save: (space) => inv('space_save', { space }),
  remove: (id) => inv('space_delete', { id }),
  nodeSave: (node) => inv('node_save', { node }),
  nodeGet: (id) => inv('node_get', { id }),
  nodeDelete: (id) => inv('node_delete', { id }),
  upload: (spaceId, file) => b64(file).then((data) => inv('space_file_upload', { spaceId, name: file.name, dataB64: data })),
  ref: (spaceId, kind, name, path) => inv('space_file_ref', { spaceId, kind, name, path }),
  pickFolder: (spaceId) => inv('space_folder_pick', { spaceId }),
  removeFile: (id) => inv('space_file_remove', { id }),
};

// ------------------------------------------------------------------ small pieces
function Modal({ title, onClose, children, wide }) {
  useEffect(() => { const k = (e) => e.key === 'Escape' && onClose(); window.addEventListener('keydown', k); return () => window.removeEventListener('keydown', k); }, []);
  return (
    <div className="fixed inset-0 z-50 bg-slate-900/35 backdrop-blur-xs flex items-center justify-center p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-modal="true" aria-label={title} className={`w-full ${wide ? 'max-w-5xl h-[86vh]' : 'max-w-lg max-h-[86vh]'} bg-white rounded-2xl shadow-2xl border border-indigo-100 flex flex-col overflow-hidden`}>
        <div className="flex items-center justify-between px-5 py-3.5 border-b border-indigo-50">
          <h2 className="text-sm font-bold text-slate-900 truncate">{title}</h2>
          <button onClick={onClose} aria-label="Close" className="p-1 rounded-lg text-slate-400 hover:text-slate-700 hover:bg-slate-100"><X /></button>
        </div>
        <div className="flex-1 min-h-0 overflow-y-auto">{children}</div>
      </div>
    </div>
  );
}

function Menu({ items, onClose }) {
  useEffect(() => { const f = () => onClose(); setTimeout(() => window.addEventListener('mousedown', f), 0); return () => window.removeEventListener('mousedown', f); }, []);
  return (
    <div className="absolute right-0 top-full mt-1 z-30 w-48 bg-white rounded-xl shadow-lg border border-indigo-100 py-1" onMouseDown={(e) => e.stopPropagation()}>
      {items.filter(Boolean).map((it, i) => it.sep ? <div key={i} className="my-1 border-t border-indigo-50" /> : (
        <button key={i} onClick={() => { onClose(); it.onClick(); }} className={`w-full text-left px-3 py-1.5 text-xs hover:bg-indigo-50 ${it.danger ? 'text-rose-600' : 'text-slate-700'}`}>{it.label}</button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ create / edit space
export function SpaceForm({ initial, onDone, onClose }) {
  const [v, setV] = useState(() => ({ name: '', description: '', goal: '', instructions: '', ...(initial || {}) }));
  const [files, setFiles] = useState([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const submit = async (e) => {
    e.preventDefault(); setBusy(true); setError('');
    try {
      const r = await spacesApi.save(v);
      for (const f of files) await spacesApi.upload(r.id, f);
      onDone(r.id);
    } catch (err) { setError(String(err)); setBusy(false); }
  };
  return (
    <Modal title={initial?.id ? 'Edit space' : 'New space'} onClose={onClose}>
      <form onSubmit={submit} className="p-5 space-y-3.5">
        <label className="block"><span className="text-xs font-semibold text-slate-700">Name</span>
          <input autoFocus required value={v.name} onChange={(e) => setV({ ...v, name: e.target.value })} placeholder="e.g. Musaid launch" className={field + ' mt-1'} /></label>
        <label className="block"><span className="text-xs font-semibold text-slate-700">Description</span>
          <textarea rows={2} value={v.description} onChange={(e) => setV({ ...v, description: e.target.value })} placeholder="What is this space about?" className={field + ' mt-1 resize-none'} /></label>
        <label className="block"><span className="text-xs font-semibold text-slate-700">Goal</span>
          <input value={v.goal} onChange={(e) => setV({ ...v, goal: e.target.value })} placeholder="What does done look like?" className={field + ' mt-1'} /></label>
        <label className="block"><span className="text-xs font-semibold text-slate-700">Instructions</span>
          <span className="block text-[11px] text-slate-400">Every chat in this space follows these, like a CLAUDE.md file.</span>
          <textarea rows={6} value={v.instructions} onChange={(e) => setV({ ...v, instructions: e.target.value })} placeholder={'Tone, format, rules, who the audience is…'} className={field + ' mt-1 font-mono text-[12px]'} /></label>
        {!initial?.id && (
          <div>
            <span className="text-xs font-semibold text-slate-700">Context files</span>
            <label className="mt-1 flex items-center gap-2 text-xs text-[#635BFF] font-semibold cursor-pointer">
              <Clip className="w-3.5 h-3.5" /> Add files from your PC
              <input type="file" multiple className="hidden" onChange={(e) => setFiles([...files, ...Array.from(e.target.files || [])])} />
            </label>
            {files.map((f, i) => <p key={i} className="text-[11px] text-slate-600 mt-0.5">📄 {f.name} <button type="button" className="text-slate-400 hover:text-rose-600" onClick={() => setFiles(files.filter((_, j) => j !== i))} aria-label={`Remove ${f.name}`}>✕</button></p>)}
            <p className="text-[10px] text-slate-400 mt-1">Folders and items from your ARH library can be added after the space is created.</p>
          </div>
        )}
        {error && <p className="text-xs text-rose-600">{error}</p>}
        <div className="flex justify-end gap-2 pt-1">
          <button type="button" onClick={onClose} className={ghost}>Cancel</button>
          <button type="submit" disabled={busy || !v.name.trim()} className={primary}>{busy ? 'Saving…' : initial?.id ? 'Save' : 'Create space'}</button>
        </div>
      </form>
    </Modal>
  );
}

// ------------------------------------------------------------------ item editor
function csvParse(text) {
  const rows = []; let row = []; let cur = ''; let q = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) { if (c === '"' && text[i + 1] === '"') { cur += '"'; i++; } else if (c === '"') q = false; else cur += c; }
    else if (c === '"') q = true; else if (c === ',') { row.push(cur); cur = ''; }
    else if (c === '\n') { row.push(cur.replace(/\r$/, '')); rows.push(row); row = []; cur = ''; } else cur += c;
  }
  if (cur || row.length) { row.push(cur); rows.push(row); }
  return rows.length ? rows : [['A', 'B', 'C'], ['', '', ''], ['', '', '']];
}
const csvOut = (rows) => rows.map((r) => r.map((c) => (/[",\n]/.test(c) ? `"${String(c).replace(/"/g, '""')}"` : c)).join(',')).join('\n');

function SheetEditor({ value, onChange }) {
  const rows = useMemo(() => csvParse(value || ''), [value]);
  const w = Math.max(...rows.map((r) => r.length));
  const set = (i, j, t) => { const n = rows.map((r) => [...r, ...Array(w - r.length).fill('')]); n[i][j] = t; onChange(csvOut(n)); };
  return (
    <div className="p-3 overflow-auto h-full">
      <table className="border-collapse text-xs">
        <tbody>
          {rows.map((r, i) => (
            <tr key={i}>
              <td className="px-1.5 text-[10px] text-slate-400 text-right select-none">{i + 1}</td>
              {Array.from({ length: w }).map((_, j) => (
                <td key={j} className="border border-indigo-100 p-0">
                  <input value={r[j] ?? ''} onChange={(e) => set(i, j, e.target.value)} aria-label={`Row ${i + 1} column ${j + 1}`}
                    className={`w-32 px-2 py-1 focus:outline-none focus:bg-indigo-50/60 select-text ${i === 0 ? 'font-semibold bg-slate-50' : ''}`} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <div className="flex gap-2 mt-2">
        <button className={ghost} onClick={() => onChange(csvOut([...rows, Array(w).fill('')]))}>+ Row</button>
        <button className={ghost} onClick={() => onChange(csvOut(rows.map((r, i) => [...r, ...Array(w - r.length).fill(''), i === 0 ? String.fromCharCode(65 + w) : ''])))}>+ Column</button>
      </div>
    </div>
  );
}

function ItemEditor({ id, nodes, onClose, onChanged }) {
  const [n, setN] = useState(null);
  const [tab, setTab] = useState('edit');
  const [saved, setSaved] = useState('');
  const [error, setError] = useState('');
  const timer = useRef(null);
  useEffect(() => { inv('node_get', { id }).then(setN).catch((e) => setError(String(e))); }, [id]);
  const patch = (p) => {
    setN((x) => ({ ...x, ...p })); setSaved('Saving…');
    clearTimeout(timer.current);
    timer.current = setTimeout(() => spacesApi.nodeSave({ id, ...p }).then(() => { setSaved('Saved'); onChanged(); }).catch((e) => setSaved('Not saved: ' + e)), 500);
  };
  if (error) return <Modal title="Item" onClose={onClose}><p className="p-5 text-xs text-rose-600">{error}</p></Modal>;
  if (!n) return null;
  const K = KINDS[n.kind];
  const subtasks = nodes.filter((x) => x.parent_id === n.id && x.kind === 'task');
  const addSub = async (title) => { await spacesApi.nodeSave({ space_id: n.space_id, parent_id: n.id, kind: 'task', title }); onChanged(); };
  return (
    <Modal title={`${K.label}`} onClose={onClose} wide>
      <div className="h-full flex flex-col">
        <div className="px-5 pt-4 pb-2 flex items-center gap-3">
          <K.icon className={`w-5 h-5 ${K.tint}`} />
          <input value={n.title} onChange={(e) => patch({ title: e.target.value })} aria-label="Title" className="flex-1 text-lg font-bold text-slate-900 focus:outline-none select-text" />
          <span className="text-[11px] text-slate-400">{saved}</span>
        </div>
        {n.kind === 'task' && (
          <div className="px-5 pb-3 flex flex-wrap items-center gap-2 text-xs">
            <select value={n.status || 'todo'} onChange={(e) => patch({ status: e.target.value })} aria-label="Status" className="border border-indigo-100 rounded-lg px-2 py-1">{STATUS.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}</select>
            <select value={n.priority || ''} onChange={(e) => patch({ priority: e.target.value })} aria-label="Priority" className="border border-indigo-100 rounded-lg px-2 py-1">{PRIORITY.map((p) => <option key={p} value={p}>{p || 'No priority'}</option>)}</select>
            <label className="flex items-center gap-1 text-slate-500">Start <input type="date" value={n.start_on || ''} onChange={(e) => patch({ start_on: e.target.value })} className="border border-indigo-100 rounded-lg px-2 py-0.5" /></label>
            <label className="flex items-center gap-1 text-slate-500">Due <input type="date" value={n.due_on || ''} onChange={(e) => patch({ due_on: e.target.value })} className="border border-indigo-100 rounded-lg px-2 py-0.5" /></label>
          </div>
        )}
        {['doc', 'note', 'task', 'artifact', 'live'].includes(n.kind) && (
          <div className="px-5 flex gap-1 border-b border-indigo-50" role="tablist">
            {(n.kind === 'artifact' || n.kind === 'live' ? [['edit', 'Code'], ['view', 'Preview']] : [['edit', 'Write'], ['view', 'Preview']]).map(([t, l]) => (
              <button key={t} role="tab" aria-selected={tab === t} onClick={() => setTab(t)} className={`px-2.5 pb-1.5 text-xs font-semibold border-b-2 ${tab === t ? 'border-[#635BFF] text-[#635BFF]' : 'border-transparent text-slate-400'}`}>{l}</button>
            ))}
          </div>
        )}
        <div className="flex-1 min-h-0">
          {n.kind === 'sheet' ? <SheetEditor value={n.body} onChange={(b) => patch({ body: b })} />
            : tab === 'edit' ? (
              <textarea value={n.body} onChange={(e) => patch({ body: e.target.value })} aria-label="Content"
                placeholder={n.kind === 'artifact' || n.kind === 'live' ? '<!doctype html> … a self-contained page' : n.kind === 'task' ? 'Describe the task (markdown)…' : 'Write in markdown…'}
                className={`w-full h-full p-5 focus:outline-none resize-none select-text ${n.kind === 'artifact' || n.kind === 'live' ? 'font-mono text-[12px]' : 'text-[13.5px] leading-relaxed'}`} />
            ) : n.kind === 'artifact' || n.kind === 'live' ? (
              <iframe title={n.title} srcDoc={n.body} sandbox={n.kind === 'live' ? 'allow-scripts allow-forms' : ''} className="w-full h-full border-0" />
            ) : <div className="md p-5 text-[13.5px] text-slate-700 select-text overflow-y-auto h-full" dangerouslySetInnerHTML={{ __html: md(n.body || '') }} />}
        </div>
        {n.kind === 'task' && (
          <div className="border-t border-indigo-50 px-5 py-3 max-h-48 overflow-y-auto">
            <p className="text-xs font-bold text-slate-800 mb-1.5">Subtasks {subtasks.length > 0 && <span className="text-slate-400 font-semibold">{subtasks.filter((s) => s.status === 'done').length}/{subtasks.length}</span>}</p>
            {subtasks.map((s) => (
              <label key={s.id} className="flex items-center gap-2 py-0.5 text-xs">
                <input type="checkbox" checked={s.status === 'done'} onChange={(e) => spacesApi.nodeSave({ id: s.id, status: e.target.checked ? 'done' : 'todo' }).then(onChanged)} className="accent-[#635BFF]" />
                <span className={s.status === 'done' ? 'line-through text-slate-400' : 'text-slate-700'}>{s.title}</span>
              </label>
            ))}
            <AddInline placeholder="Add a subtask" onAdd={addSub} />
          </div>
        )}
      </div>
    </Modal>
  );
}

function AddInline({ placeholder, onAdd }) {
  const [t, setT] = useState('');
  return (
    <form onSubmit={(e) => { e.preventDefault(); if (t.trim()) { onAdd(t.trim()); setT(''); } }} className="flex items-center gap-2 mt-1">
      <Plus className="w-3.5 h-3.5 text-slate-400" />
      <input value={t} onChange={(e) => setT(e.target.value)} placeholder={placeholder} aria-label={placeholder} className="flex-1 text-xs focus:outline-none bg-transparent select-text" />
    </form>
  );
}


// ------------------------------------------------------------------ compact task creator (OneSpace style)
const CalI = icon(<><rect x="3" y="4" width="18" height="18" rx="2" /><path d="M16 2v4" /><path d="M8 2v4" /><path d="M3 10h18" /></>);
const FlagI = icon(<><path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z" /><path d="M4 22v-7" /></>);
const PRI_COLOR = { Urgent: 'text-rose-600', High: 'text-amber-600', Normal: 'text-sky-600', Low: 'text-slate-400' };
const chip = 'inline-flex items-center gap-1.5 h-8 px-2.5 rounded-lg border border-slate-200 bg-white text-[12.5px] text-slate-700 hover:border-slate-300 focus:outline-none focus:ring-2 focus:ring-[#635BFF]/40';

function Pop({ children, onClose, w = 'w-56' }) {
  useEffect(() => { const f = () => onClose(); setTimeout(() => window.addEventListener('mousedown', f), 0); const k = (e) => e.key === 'Escape' && (e.stopPropagation(), onClose()); window.addEventListener('keydown', k, true);
    return () => { window.removeEventListener('mousedown', f); window.removeEventListener('keydown', k, true); }; }, []);
  return <div className={`absolute left-0 top-full mt-1 z-50 ${w} max-h-64 overflow-y-auto bg-white rounded-xl shadow-lg border border-slate-200 py-1`} onMouseDown={(e) => e.stopPropagation()}>{children}</div>;
}

export function TaskModal({ spaceId, folderId, spaces, owner = 'Me', onClose, onCreated }) {
  const [title, setTitle] = useState('');
  const [desc, setDesc] = useState('');
  const [loc, setLoc] = useState({ space: spaceId || spaces[0]?.id || null, folder: folderId || null });
  const [status, setStatus] = useState('todo');
  const [priority, setPriority] = useState('');
  const [due, setDue] = useState('');
  const [pop, setPop] = useState(null);
  const [folders, setFolders] = useState([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const titleRef = useRef(null);
  useEffect(() => {
    if (!loc.space) { setFolders([]); return; }
    spacesApi.get(loc.space).then((d) => {
      const byId = Object.fromEntries(d.nodes.map((n) => [n.id, n]));
      const path = (id) => { const p = []; for (let f = id; f; f = byId[f]?.parent_id) p.unshift(byId[f]?.title); return p.join(' / '); };
      setFolders(d.nodes.filter((n) => n.kind === 'folder').map((f) => ({ id: f.id, label: path(f.id) })).sort((a, b) => a.label.localeCompare(b.label)));
    }).catch(() => setFolders([]));
  }, [loc.space]);
  const spaceName = spaces.find((x) => x.id === loc.space)?.name;
  const folderName = folders.find((f) => f.id === loc.folder)?.label;
  const create = async (keepOpen) => {
    if (!title.trim()) { titleRef.current?.focus(); return; }
    if (!loc.space) { setError('Pick a space first.'); return; }
    setBusy(true); setError('');
    try {
      await spacesApi.nodeSave({ space_id: loc.space, parent_id: loc.folder, kind: 'task', title: title.trim(), body: desc, status, priority, due_on: due });
      onCreated?.(loc.space);
      if (keepOpen) { setTitle(''); setDesc(''); titleRef.current?.focus(); } else onClose();
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  const st = statusOf(status);
  return (
    <div className="fixed inset-0 z-50 bg-slate-900/30 flex items-start justify-center pt-[14vh] p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}
      onKeyDown={(e) => { if (e.key === 'Escape' && !pop) onClose(); if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); create(true); } }}>
      <form role="dialog" aria-modal="true" aria-label="New task" onSubmit={(e) => { e.preventDefault(); create(false); }}
        className="w-full max-w-[660px] bg-white rounded-2xl shadow-2xl border border-slate-200">
        <div className="px-6 pt-5 pb-4 space-y-3">
          <p className="text-[13px] font-semibold text-slate-700">New task</p>
          <input ref={titleRef} autoFocus value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Task name" aria-label="Task name"
            className="w-full text-xl font-semibold text-slate-900 placeholder:text-slate-300 focus:outline-none select-text" />
          <textarea rows={3} value={desc} onChange={(e) => setDesc(e.target.value)} placeholder="Description (optional, markdown)" aria-label="Description"
            className="w-full text-[13px] border border-slate-200 rounded-xl px-3 py-2.5 focus:outline-none focus:ring-2 focus:ring-[#635BFF]/30 resize-y select-text" />
          <div className="flex flex-wrap items-center gap-2">
            <div className="relative">
              <button type="button" className={chip} onClick={() => setPop(pop === 'loc' ? null : 'loc')} aria-label="Location" title="Where this task lives">
                <FolderI className="w-3.5 h-3.5 text-amber-500" />
                <span className="max-w-[220px] truncate">{spaceName ? (folderName ? `${spaceName} / ${folderName}` : spaceName) : 'Pick a space'}</span>
              </button>
              {pop === 'loc' && (
                <Pop onClose={() => setPop(null)} w="w-72">
                  <p className="px-3 pt-1 pb-0.5 text-[10px] font-bold uppercase tracking-wider text-slate-400">Space</p>
                  {spaces.map((x) => (
                    <button type="button" key={x.id} onClick={() => setLoc({ space: x.id, folder: null })} className={`w-full text-left px-3 py-1.5 text-xs hover:bg-indigo-50 ${loc.space === x.id ? 'font-semibold text-[#635BFF]' : 'text-slate-700'}`}>{x.name}</button>
                  ))}
                  {loc.space && <>
                    <p className="px-3 pt-2 pb-0.5 text-[10px] font-bold uppercase tracking-wider text-slate-400">Folder</p>
                    <button type="button" onClick={() => { setLoc({ ...loc, folder: null }); setPop(null); }} className={`w-full text-left px-3 py-1.5 text-xs hover:bg-indigo-50 ${!loc.folder ? 'font-semibold text-[#635BFF]' : 'text-slate-700'}`}>Top of the space</button>
                    {folders.map((f) => <button type="button" key={f.id} onClick={() => { setLoc({ ...loc, folder: f.id }); setPop(null); }} className={`w-full text-left px-3 py-1.5 text-xs hover:bg-indigo-50 truncate ${loc.folder === f.id ? 'font-semibold text-[#635BFF]' : 'text-slate-700'}`}>📁 {f.label}</button>)}
                  </>}
                </Pop>
              )}
            </div>
            <div className="relative">
              <button type="button" className={chip} onClick={() => setPop(pop === 'st' ? null : 'st')} aria-label={`Status: ${st.label}`}>
                <span className={`w-3.5 h-3.5 rounded-full border-2 ${status === 'done' ? 'bg-emerald-500 border-emerald-500' : status === 'doing' ? 'border-sky-500' : status === 'review' ? 'border-amber-500' : 'border-slate-400'}`} />{st.label}
              </button>
              {pop === 'st' && <Pop onClose={() => setPop(null)} w="w-40">{STATUS.map((x) => <button type="button" key={x.id} onClick={() => { setStatus(x.id); setPop(null); }} className="w-full text-left px-3 py-1.5 text-xs hover:bg-indigo-50 text-slate-700">{x.label}</button>)}</Pop>}
            </div>
            <div className="relative">
              <button type="button" className={chip} onClick={() => setPop(pop === 'pr' ? null : 'pr')} aria-label={`Priority: ${priority || 'none'}`}>
                <FlagI className={`w-3.5 h-3.5 ${PRI_COLOR[priority] || 'text-slate-400'}`} />{priority || 'No priority'}
              </button>
              {pop === 'pr' && <Pop onClose={() => setPop(null)} w="w-40">{PRIORITY.map((x) => <button type="button" key={x || 'none'} onClick={() => { setPriority(x); setPop(null); }} className="w-full text-left px-3 py-1.5 text-xs hover:bg-indigo-50 text-slate-700 flex items-center gap-2"><FlagI className={`w-3 h-3 ${PRI_COLOR[x] || 'text-slate-300'}`} />{x || 'No priority'}</button>)}</Pop>}
            </div>
            <span className={`${chip} cursor-default`} title="Assignee"><span className="w-5 h-5 rounded-full bg-[#635BFF] text-white text-[10px] font-bold flex items-center justify-center">{(owner || 'M')[0].toUpperCase()}</span>{owner}</span>
            <label className={`${chip} cursor-pointer relative`} title="Due date">
              <CalI className="w-3.5 h-3.5 text-slate-500" />{due ? new Date(due + 'T00:00').toLocaleDateString([], { day: 'numeric', month: 'short' }) : 'Due date'}
              <input type="date" value={due} onChange={(e) => setDue(e.target.value)} aria-label="Due date" className="absolute inset-0 opacity-0 cursor-pointer" />
            </label>
            {due && <button type="button" onClick={() => setDue('')} className="text-[11px] text-slate-400 hover:text-slate-600" aria-label="Clear due date">✕</button>}
          </div>
          {error && <p className="text-xs text-rose-600">{error}</p>}
        </div>
        <div className="flex items-center justify-between px-6 py-3.5 border-t border-slate-100">
          <p className="text-[12px] text-slate-400">Ctrl+Enter creates and keeps this open</p>
          <div className="flex gap-2">
            <button type="button" onClick={onClose} className="h-9 px-4 rounded-lg border border-slate-200 text-[13px] font-semibold text-slate-700 hover:bg-slate-50">Cancel</button>
            <button type="submit" disabled={busy || !title.trim()} className="h-9 px-4 rounded-lg bg-[#635BFF] text-white text-[13px] font-semibold hover:opacity-95 disabled:opacity-50">{busy ? 'Creating…' : 'Create task'}</button>
          </div>
        </div>
      </form>
    </div>
  );
}

// ------------------------------------------------------------------ space screen
export function SpaceView({ spaceId, threads, onStartChat, onOpenChat, onRenameChat, onPinChat, onArchiveChat, onMoveChat, onDeleteChat, onDeleted, library, effortBar, renderPlusMenu, spaces = [], tools = [], owner, onOverlayChange, onEnableResearch }) {
  const [data, setData] = useState(null);
  const [error, setError] = useState('');
  const [folder, setFolder] = useState(null); // current folder id (null = space root)
  const [open, setOpen] = useState(null);
  const [edit, setEdit] = useState(false);
  const [menu, setMenu] = useState(null);
  const [moving, setMoving] = useState(null);
  const [renaming, setRenaming] = useState(null);
  const [showArchivedChats, setShowArchivedChats] = useState(false);
  const [text, setText] = useState('');
  const [libOpen, setLibOpen] = useState(false);
  const [notice, setNotice] = useState('');
  const [newTask, setNewTask] = useState(false);
  const inputRef = useRef(null);
  const spaceAssist = useComposerAssist({
    text,
    setText,
    inputRef,
    onEnableResearch,
  });
  const load = () => spacesApi.get(spaceId).then((d) => { setData(d); setError(''); }).catch((e) => setError(String(e)));
  useEffect(() => { setFolder(null); setData(null); spaceAssist.resetAssist(); load(); }, [spaceId]);
  useEffect(() => {
    const un = on('space://updated', (p) => { if (p?.space_id === spaceId) load(); });
    return () => { un.then((f) => f()); };
  }, [spaceId]);
  useEffect(() => {
    onOverlayChange?.(Boolean(newTask || open || edit || moving || libOpen || menu || spaceAssist.trigger));
    return () => onOverlayChange?.(false);
  }, [newTask, open, edit, moving, libOpen, menu, spaceAssist.trigger, onOverlayChange]);
  if (error) {
    const gone = /not found/i.test(error);
    return (
      <div className="p-8 max-w-md">
        <p className="text-sm font-semibold text-slate-800">{gone ? 'This space no longer exists.' : "Couldn't open this space."}</p>
        <p className="text-xs text-slate-500 mt-1">{gone ? 'It was deleted. Its chats are back in Home.' : error}</p>
        <div className="mt-3 flex gap-2">
          {!gone && <button onClick={load} className="text-xs font-semibold px-3 py-1.5 rounded-lg bg-indigo-50 text-[#635BFF] hover:bg-indigo-100">Try again</button>}
          <button onClick={onDeleted} className="text-xs font-semibold px-3 py-1.5 rounded-lg bg-[#635BFF] text-white hover:bg-[#5249e6]">Back to Home</button>
        </div>
      </div>
    );
  }
  if (!data) return <div className="p-8 text-sm text-slate-400">Opening space…</div>;
  const { space, nodes, files } = data;
  const byId = Object.fromEntries(nodes.map((x) => [x.id, x]));
  const here = nodes.filter((x) => (x.parent_id || null) === folder && !(byId[x.parent_id]?.kind === 'task'));
  const folders = here.filter((x) => x.kind === 'folder');
  const items = here.filter((x) => x.kind !== 'folder');
  const trail = []; for (let f = folder; f; f = byId[f]?.parent_id) trail.unshift(byId[f]);
  const chats = threads
    .filter((t) => t.spaceId === spaceId && !t.archived)
    .sort((a, b) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0));
  const archivedChats = threads.filter((t) => t.spaceId === spaceId && t.archived);
  const allFolders = nodes.filter((x) => x.kind === 'folder');
  const path = (id) => { const p = []; for (let f = id; f; f = byId[f]?.parent_id) p.unshift(byId[f]?.title); return p.join(' / '); };

  const create = async (kind) => {
    if (kind === 'task') { setNewTask(true); return; }
    try {
      const r = await spacesApi.nodeSave({ space_id: spaceId, parent_id: folder, kind, title: '', body: kind === 'sheet' ? 'Name,Status,Notes\n,,\n,,' : '' });
      await load();
      if (kind === 'folder') setRenaming(r.id); else setOpen(r.id);
    } catch (e) { setNotice(String(e)); }
  };
  const send = (e) => {
    e?.preventDefault();
    const t = text.trim();
    if (!t && !spaceAssist.activeSlash && !spaceAssist.mentions.length) return;
    setText('');
    onStartChat(t, spaceId, {
      activeSlash: spaceAssist.activeSlash,
      mentions: spaceAssist.mentions,
      resetAssist: spaceAssist.resetAssist,
    });
  };
  const addFiles = async (list) => { setNotice(''); for (const f of list) { try { await spacesApi.upload(spaceId, f); } catch (e) { setNotice(String(e)); } } load(); };

  const Row = ({ n }) => {
    const K = KINDS[n.kind];
    const subs = nodes.filter((x) => x.parent_id === n.id && x.kind === 'task');
    return (
      <div className="group relative flex items-center gap-3 px-3 py-2 rounded-xl hover:bg-indigo-50/50">
        <button className="flex-1 min-w-0 flex items-center gap-3 text-left" onClick={() => (n.kind === 'folder' ? setFolder(n.id) : setOpen(n.id))}>
          <K.icon className={`w-4 h-4 shrink-0 ${K.tint}`} />
          {renaming === n.id ? (
            <input autoFocus defaultValue={n.title} onClick={(e) => e.stopPropagation()} aria-label="Name"
              onBlur={(e) => { spacesApi.nodeSave({ id: n.id, title: e.target.value || n.title }).then(load); setRenaming(null); }}
              onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); if (e.key === 'Escape') setRenaming(null); }}
              className="flex-1 text-[13px] border border-indigo-200 rounded-md px-1.5 py-0.5 focus:outline-none select-text" />
          ) : <span className={`flex-1 truncate text-[13px] ${n.kind === 'task' && n.status === 'done' ? 'line-through text-slate-400' : 'text-slate-800'}`}>{n.title}</span>}
          {n.kind === 'task' && <span className={`text-[10px] font-semibold px-2 py-0.5 rounded-full ${statusOf(n.status).c}`}>{statusOf(n.status).label}</span>}
          {n.kind === 'task' && subs.length > 0 && <span className="text-[10px] text-slate-400">{subs.filter((s) => s.status === 'done').length}/{subs.length}</span>}
          {n.kind === 'task' && n.due_on && <span className="text-[10px] text-slate-400">Due {n.due_on}</span>}
          {n.kind === 'folder' ? <span className="text-[10px] text-slate-400">{nodes.filter((x) => x.parent_id === n.id).length} items</span> : <span className="text-[10px] text-slate-400 w-16 text-right">{ago(n.updated_at)}</span>}
        </button>
        <button onClick={() => setMenu(menu === n.id ? null : n.id)} className="p-1 rounded-md text-slate-400 opacity-0 group-hover:opacity-100 focus:opacity-100 hover:bg-white" aria-label={`More for ${n.title}`}><Dots /></button>
        {menu === n.id && (
          <Menu onClose={() => setMenu(null)} items={[
            n.kind !== 'folder' && { label: 'Open', onClick: () => setOpen(n.id) },
            { label: 'Rename', onClick: () => setRenaming(n.id) },
            { label: 'Move to…', onClick: () => setMoving(n) },
            { sep: true },
            { label: 'Delete', danger: true, onClick: async () => { if (confirm(`Delete "${n.title}"${n.kind === 'folder' ? ' and everything in it' : ''}? This can't be undone.`)) { await spacesApi.nodeDelete(n.id); load(); } } },
          ]} />
        )}
      </div>
    );
  };

  return (
    <div className="flex-1 flex min-h-0 canvas-bg">
      <div className="flex-1 flex flex-col min-w-0 min-h-0">
        <div className="flex-1 overflow-y-auto">
          <div className="max-w-3xl mx-auto px-6 py-7">
            <div className="flex items-start justify-between gap-4">
              <div className="min-w-0">
                <h1 className="text-2xl font-semibold text-slate-900 tracking-tight break-words">{space.name}</h1>
                {space.description && <p className="text-sm text-slate-500 mt-1 break-words">{space.description}</p>}
                {space.goal && <p className="text-xs mt-2 inline-flex items-center gap-1.5 bg-emerald-50 text-emerald-700 border border-emerald-200 rounded-full px-2.5 py-0.5">🎯 {space.goal}</p>}
              </div>
              <div className="relative">
                <button onClick={() => setMenu(menu === 'space' ? null : 'space')} className={ghost} aria-label="Space options"><Dots /></button>
                {menu === 'space' && <Menu onClose={() => setMenu(null)} items={[
                  { label: 'Edit space', onClick: () => setEdit(true) },
                  { sep: true },
                  { label: 'Delete space', danger: true, onClick: async () => { if (confirm(`Delete the space "${space.name}" with all its folders and items? This can't be undone.`)) { await spacesApi.remove(spaceId); onDeleted(); } } },
                ]} />}
              </div>
            </div>

            {/* create toolbar */}
            <div className="mt-6 flex flex-wrap items-center gap-1.5">
              {CREATE.map((k) => { const K = KINDS[k]; return (
                <button key={k} onClick={() => create(k)} className="inline-flex items-center gap-1.5 text-xs font-medium px-2.5 py-1.5 rounded-lg bg-white/95 border border-[#e6e7f0] hover:border-[#6d57ff]/40 text-slate-700 transition shadow-2xs">
                  <K.icon className={`w-3.5 h-3.5 ${K.tint}`} />{K.label}
                </button>); })}
              {folder && <span className="text-[11px] text-slate-400 ml-1">in {byId[folder]?.title}</span>}
            </div>
            {notice && <p className="mt-2 text-xs text-rose-600">{notice}</p>}

            {/* contents */}
            <div className="mt-6">
              <nav aria-label="Folder path" className="flex items-center gap-1 text-xs mb-2 flex-wrap">
                <button onClick={() => setFolder(null)} className={`font-semibold ${folder ? 'text-slate-500 hover:text-[#6d57ff]' : 'text-slate-900'}`}>{space.name}</button>
                {trail.map((f) => <React.Fragment key={f.id}><Chev className="w-3 h-3 text-slate-300" /><button onClick={() => setFolder(f.id)} className="font-semibold text-slate-500 hover:text-[#6d57ff] last:text-slate-900">{f.title}</button></React.Fragment>)}
              </nav>
              {!folders.length && !items.length && <p className="text-sm text-slate-400 px-3 py-6 border border-dashed border-[#e6e7f0] bg-white/60 rounded-xl text-center">Empty. Create a folder, doc, note, sheet, artifact or task with the buttons above.</p>}
              <div className="space-y-0.5">{folders.map((n) => <Row key={n.id} n={n} />)}{items.map((n) => <Row key={n.id} n={n} />)}</div>
            </div>

            {(chats.length > 0 || archivedChats.length > 0) && (
              <div className="mt-8">
                <p className="text-xs font-semibold text-slate-800 mb-1.5">Chats in this space</p>
                <div className="space-y-0.5">
                  {chats.map((t) => (
                    <div key={t.id} className="group relative flex items-center gap-1 rounded-xl hover:bg-white/80 pr-1" data-space-chat-row={t.id}>
                      <button onClick={() => onOpenChat(t.id)} className="flex-1 min-w-0 flex items-center gap-3 px-3 py-2 text-left">
                        <Chat className="w-4 h-4 text-slate-400 shrink-0" />
                        <span className="flex-1 truncate text-[13px] text-slate-800">{t.title}</span>
                        {t.pinned && <span className="text-[10px] px-1.5 py-0.2 rounded-full m-active-tint text-[#6d57ff] font-medium">Pinned</span>}
                        <span className="text-[10px] text-slate-400">{t.updated}</span>
                      </button>
                      <button
                        type="button"
                        data-space-chat-menu={t.id}
                        onClick={(e) => { e.stopPropagation(); setMenu(menu === 'chat:' + t.id ? null : 'chat:' + t.id); }}
                        className="p-1.5 rounded-md text-slate-400 opacity-0 group-hover:opacity-100 focus:opacity-100 hover:bg-white hover:text-[#6d57ff] cursor-pointer"
                        aria-label={`More for ${t.title}`}
                      >
                        <Dots />
                      </button>
                      {menu === 'chat:' + t.id && (
                        <Menu onClose={() => setMenu(null)} items={[
                          onRenameChat && { label: 'Rename', onClick: () => { const name = window.prompt('Rename chat', t.title); if (name != null) onRenameChat(t.id, name); } },
                          onPinChat && { label: t.pinned ? 'Unpin' : 'Pin', onClick: () => onPinChat(t.id) },
                          onArchiveChat && { label: t.archived ? 'Unarchive' : 'Archive', onClick: () => onArchiveChat(t.id) },
                          onMoveChat && { label: 'Move to Home (no space)', onClick: () => onMoveChat(t.id, null) },
                          ...(onMoveChat ? spaces.filter((sp) => sp.id !== spaceId).map((sp) => ({ label: `Move to ${sp.name}`, onClick: () => onMoveChat(t.id, sp.id) })) : []),
                          onDeleteChat && { sep: true },
                          onDeleteChat && { label: 'Delete', danger: true, onClick: () => { if (window.confirm(`Delete the chat "${t.title}"? This can't be undone.`)) onDeleteChat(t.id); } },
                        ]} />
                      )}
                    </div>
                  ))}
                </div>
                {archivedChats.length > 0 && (
                  <div className="mt-3">
                    <button
                      type="button"
                      onClick={() => setShowArchivedChats((v) => !v)}
                      className="text-[11px] font-semibold text-slate-400 hover:text-slate-600 px-2 py-1"
                    >
                      {showArchivedChats ? '▾' : '▸'} Archived ({archivedChats.length})
                    </button>
                    {showArchivedChats && (
                      <div className="space-y-0.5 mt-1 opacity-75">
                        {archivedChats.map((t) => (
                          <div key={t.id} className="group relative flex items-center gap-1 rounded-xl hover:bg-white/80 pr-1">
                            <button onClick={() => onOpenChat(t.id)} className="flex-1 min-w-0 flex items-center gap-3 px-3 py-1.5 text-left">
                              <Chat className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                              <span className="flex-1 truncate text-[12px] text-slate-600">{t.title}</span>
                              <span className="text-[10px] text-slate-400">{t.updated}</span>
                            </button>
                            {onArchiveChat && (
                              <button type="button" onClick={() => onArchiveChat(t.id)} className="text-[10px] text-[#6d57ff] hover:underline px-2">Unarchive</button>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        {/* Agent Chat Box anchored BELOW the Space screen + Model/Effort/Approval pills below */}
        <div className="border-t border-[#e6e7f0] bg-[#f6f6fb]/85 backdrop-blur-sm px-6 pt-3 pb-3 shrink-0">
          <div className="max-w-3xl mx-auto">
            <form onSubmit={send} className="relative m-composer-ring">
              <div className="m-composer-inner p-3">
                <ComposerPalette
                  trigger={spaceAssist.trigger}
                  placement="top"
                  threads={threads}
                  spaces={spaces}
                  tools={tools}
                  onPickSlash={spaceAssist.onPickSlash}
                  onPickMention={spaceAssist.onPickMention}
                  onClose={() => spaceAssist.setTrigger(null)}
                  selectedIndex={spaceAssist.selectedIndex}
                  onCountChange={(c) => { spaceAssist.countRef.current = c; }}
                  onSelectByIndexRef={spaceAssist.selectByIndexRef}
                />
                <ComposerActiveChips
                  activeSlash={spaceAssist.activeSlash}
                  onClearSlash={() => spaceAssist.setActiveSlash(null)}
                  mentions={spaceAssist.mentions}
                  onRemoveMention={(mid) => spaceAssist.setMentions((prev) => prev.filter((m) => m.id !== mid))}
                />
                <textarea
                  ref={inputRef}
                  rows={2}
                  value={text}
                  onChange={(e) => {
                    const v = e.target.value;
                    setText(v);
                    e.target.style.height = 'auto';
                    e.target.style.height = `${Math.min(e.target.scrollHeight, 200)}px`;
                    spaceAssist.syncTrigger(v, e.target.selectionStart);
                  }}
                  onClick={(e) => spaceAssist.syncTrigger(e.currentTarget.value, e.currentTarget.selectionStart)}
                  onKeyUp={(e) => {
                    if (!['ArrowUp', 'ArrowDown', 'Enter', 'Tab', 'Escape'].includes(e.key)) {
                      spaceAssist.syncTrigger(e.currentTarget.value, e.currentTarget.selectionStart);
                    }
                  }}
                  onKeyDown={(e) => {
                    if (spaceAssist.handleKeyDown(e)) return;
                    if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(e); }
                  }}
                  placeholder={spaceAssist.activeSlash ? `${spaceAssist.activeSlash.cmd}: ${spaceAssist.activeSlash.desc}` : `Message ${space.name}… (/ for commands, @ to mention)`}
                  aria-label="Message"
                  className="w-full resize-none text-sm focus:outline-none select-text max-h-48 overflow-y-auto leading-relaxed bg-transparent"
                />
                <div className="flex items-center justify-between pt-1.5 mt-1 border-t border-[#e6e7f0]">
                  {renderPlusMenu ? renderPlusMenu({
                    onUploadFiles: addFiles,
                    onAddFolder: async () => { try { await spacesApi.pickFolder(spaceId); load(); } catch (e) { setNotice(String(e)); } },
                  }) : (
                    <label className="w-7 h-7 rounded-full bg-[#f6f6fb] border border-[#e6e7f0] hover:bg-white flex items-center justify-center text-[#6d57ff] cursor-pointer" title="Add files to this space">
                      <Plus className="w-4 h-4" /><input type="file" multiple className="hidden" onChange={(e) => addFiles(Array.from(e.target.files || []))} />
                    </label>
                  )}
                  <button type="submit" disabled={!text.trim() && !spaceAssist.activeSlash && !spaceAssist.mentions.length} aria-label="Send" className="w-8 h-8 rounded-full m-brand-btn disabled:opacity-40 flex items-center justify-center cursor-pointer"><Up className="w-4 h-4" /></button>
                </div>
              </div>
            </form>
            {effortBar}
          </div>
        </div>
      </div>

      {/* space details column */}
      <aside className="hidden xl:block w-72 shrink-0 border-l border-[#e6e7f0] overflow-y-auto p-4 space-y-4 bg-[#f6f6fb]" aria-label="Space details">
        <section>
          <div className="flex items-center justify-between"><p className="text-xs font-bold text-slate-800">Instructions</p><button onClick={() => setEdit(true)} className="text-[11px] font-semibold text-[#635BFF] hover:underline">Edit</button></div>
          <p className="text-[11px] text-slate-500 mt-1 whitespace-pre-wrap break-words line-clamp-[12]">{space.instructions || 'No instructions yet. Add rules every chat here should follow.'}</p>
        </section>
        <section>
          <p className="text-xs font-bold text-slate-800">Context <span className="text-slate-400 font-semibold">{files.length}</span></p>
          <div className="mt-1.5 space-y-1">
            {files.map((f) => (
              <div key={f.id} className="group flex items-center gap-2 text-[11px]">
                <span>{f.kind === 'folder' ? '📁' : f.kind === 'link' ? '🔗' : f.kind === 'library' ? '✨' : '📄'}</span>
                <span className="flex-1 truncate text-slate-700" title={f.path}>{f.name}</span>
                <button onClick={async () => { await spacesApi.removeFile(f.id); load(); }} className="opacity-0 group-hover:opacity-100 text-slate-400 hover:text-rose-600" aria-label={`Remove ${f.name}`}>✕</button>
              </div>
            ))}
          </div>
          <div className="mt-2 flex flex-wrap gap-1.5">
            <label className={`${ghost} cursor-pointer`}><Clip className="w-3.5 h-3.5" />Files<input type="file" multiple className="hidden" onChange={(e) => addFiles(Array.from(e.target.files || []))} /></label>
            <button className={ghost} onClick={async () => { try { await spacesApi.pickFolder(spaceId); load(); } catch (e) { setNotice(String(e)); } }}><FolderI className="w-3.5 h-3.5" />Folder</button>
            <button className={ghost} onClick={() => setLibOpen(true)}>✨ Library</button>
            <button className={ghost} onClick={async () => { const u = prompt('Paste a link (https://…)'); if (u) { try { await spacesApi.ref(spaceId, 'link', u, u); load(); } catch (e) { setNotice(String(e)); } } }}><LinkI className="w-3.5 h-3.5" />Link</button>
          </div>
        </section>
      </aside>

      {newTask && <TaskModal spaceId={spaceId} folderId={folder} spaces={spaces.length ? spaces : [{ id: spaceId, name: space.name }]} owner={owner} onClose={() => setNewTask(false)} onCreated={() => load()} />}
      {open && <ItemEditor id={open} nodes={nodes} onClose={() => { setOpen(null); load(); }} onChanged={load} />}
      {edit && <SpaceForm initial={space} onClose={() => setEdit(false)} onDone={() => { setEdit(false); load(); }} />}
      {moving && (
        <Modal title={`Move "${moving.title}"`} onClose={() => setMoving(null)}>
          <div className="p-3">
            {[{ id: null, title: `${space.name} (root)` }, ...allFolders.filter((f) => f.id !== moving.id)].map((f) => (
              <button key={f.id || 'root'} onClick={async () => { try { await spacesApi.nodeSave({ id: moving.id, parent_id: f.id }); setMoving(null); load(); } catch (e) { setNotice(String(e)); setMoving(null); } }}
                className="w-full flex items-center gap-2 px-3 py-2 rounded-xl hover:bg-indigo-50 text-left text-[13px] text-slate-700">
                <FolderI className="w-4 h-4 text-amber-500" />{f.id ? path(f.id) : f.title}
              </button>
            ))}
          </div>
        </Modal>
      )}
      {libOpen && (
        <Modal title="Add from your ARH library" onClose={() => setLibOpen(false)}>
          <div className="p-3">
            {!library.length && <p className="text-xs text-slate-400 p-3">Your library is empty. Outputs agents create show up here.</p>}
            {library.map((a) => (
              <button key={a.job + a.file} onClick={async () => { try { await spacesApi.ref(spaceId, 'library', a.file.split('/').pop(), `${a.job}/${a.file}`); setLibOpen(false); load(); } catch (e) { setNotice(String(e)); } }}
                className="w-full flex items-center gap-2 px-3 py-2 rounded-xl hover:bg-indigo-50 text-left text-[13px] text-slate-700">
                ✨ <span className="flex-1 truncate">{a.file}</span><span className="text-[10px] text-slate-400 truncate max-w-[40%]">{a.title}</span>
              </button>
            ))}
          </div>
        </Modal>
      )}
    </div>
  );
}
