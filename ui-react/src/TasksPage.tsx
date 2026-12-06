import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { api, inv, on } from './api';
import { md } from './md';

export interface SpaceSummary {
  id: string;
  name: string;
  description?: string;
  goal?: string;
}

export interface TaskItem {
  id: string;
  space_id: string;
  space_name: string;
  parent_id?: string | null;
  parent_title?: string | null;
  parent_kind?: string | null;
  title: string;
  body: string;
  status: string;
  priority: string;
  start_on: string;
  due_on: string;
  sort: number;
  created_at: number;
  updated_at: number;
  subtask_count: number;
  subtask_done: number;
}

type ViewMode = 'list' | 'board' | 'table' | 'calendar';
type GroupBy = 'status' | 'space' | 'priority';

const STATUSES = [
  { id: 'todo', label: 'To do', dot: 'bg-slate-400', badge: 'bg-slate-100 text-slate-700 border-slate-200' },
  { id: 'doing', label: 'In progress', dot: 'bg-[#6d57ff]', badge: 'bg-indigo-50 text-[#6d57ff] border-indigo-200/80' },
  { id: 'review', label: 'Review', dot: 'bg-amber-500', badge: 'bg-amber-50 text-amber-700 border-amber-200/80' },
  { id: 'done', label: 'Done', dot: 'bg-emerald-500', badge: 'bg-emerald-50 text-emerald-700 border-emerald-200/80' },
];

const PRIORITIES = [
  { id: '', label: 'None', flag: 'text-slate-300', badge: 'text-slate-400' },
  { id: 'Urgent', label: 'Urgent', flag: 'text-rose-600', badge: 'bg-rose-50 text-rose-700 border-rose-200' },
  { id: 'High', label: 'High', flag: 'text-amber-600', badge: 'bg-amber-50 text-amber-700 border-amber-200' },
  { id: 'Normal', label: 'Normal', flag: 'text-sky-600', badge: 'bg-sky-50 text-sky-700 border-sky-200' },
  { id: 'Low', label: 'Low', flag: 'text-slate-400', badge: 'bg-slate-100 text-slate-600 border-slate-200' },
];

const normalizeStatus = (s?: string) => {
  const low = String(s || '').toLowerCase();
  if (low === 'inprogress' || low === 'in_progress' || low === 'doing') return 'doing';
  if (low === 'review') return 'review';
  if (low === 'done' || low === 'completed' || low === 'finished') return 'done';
  return 'todo';
};
const statusMeta = (s?: string) => STATUSES.find((x) => x.id === normalizeStatus(s)) || STATUSES[0];
const prioMeta = (p?: string) => PRIORITIES.find((x) => x.id.toLowerCase() === String(p || '').toLowerCase()) || PRIORITIES[0];

const ic = (paths: React.ReactNode) => ({ className = 'w-4 h-4' }: { className?: string }) => (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" className={className} aria-hidden="true">
    {paths}
  </svg>
);

const ListI = ic(<><line x1="8" x2="21" y1="6" y2="6" /><line x1="8" x2="21" y1="12" y2="12" /><line x1="8" x2="21" y1="18" y2="18" /><line x1="3" x2="3.01" y1="6" y2="6" /><line x1="3" x2="3.01" y1="12" y2="12" /><line x1="3" x2="3.01" y1="18" y2="18" /></>);
const BoardI = ic(<><rect width="7" height="16" x="3" y="4" rx="1" /><rect width="7" height="10" x="14" y="4" rx="1" /></>);
const TableI = ic(<><path d="M12 3v18" /><rect width="18" height="18" x="3" y="3" rx="2" /><path d="M3 9h18" /><path d="M3 15h18" /></>);
const CalI = ic(<><rect width="18" height="18" x="3" y="4" rx="2" /><line x1="16" x2="16" y1="2" y2="6" /><line x1="8" x2="8" y1="2" y2="6" /><line x1="3" x2="21" y1="10" y2="10" /></>);
const FlagI = ic(<><path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z" /><line x1="4" x2="4" y1="22" y2="15" /></>);
const PlusI = ic(<><path d="M5 12h14" /><path d="M12 5v14" /></>);
const ChevDownI = ic(<path d="m6 9 6 6 6-6" />);
const ChevRightI = ic(<path d="m9 18 6-6-6-6" />);
const ChevLeftI = ic(<path d="m15 18-6-6 6-6" />);
const XI = ic(<><path d="M18 6 6 18" /><path d="m6 6 12 12" /></>);
const CheckI = ic(<path d="M20 6 9 17l-5-5" />);
const SparkI = ic(<path d="M12 3l2.4 5.6L20 11l-5.6 2.4L12 19l-2.4-5.6L4 11l5.6-2.4L12 3z" />);
const TrashI = ic(<><path d="M3 6h18" /><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" /><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" /></>);

function lsGet<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

export function TasksPage({
  spaces,
  onReloadSpaces,
  onOpenSpace,
  onAskTask,
}: {
  spaces: SpaceSummary[];
  onReloadSpaces?: () => void;
  onOpenSpace?: (spaceId: string) => void;
  onAskTask?: (task: TaskItem) => void;
}) {
  const [tasks, setTasks] = useState<TaskItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [view, setView] = useState<ViewMode>(() => lsGet<ViewMode>('arh.tasks.view', 'list'));
  const [groupBy, setGroupBy] = useState<GroupBy>(() => lsGet<GroupBy>('arh.tasks.groupby', 'status'));
  const [spaceFilter, setSpaceFilter] = useState<string>('all');
  const [priorityFilter, setPriorityFilter] = useState<string>('all');
  const [search, setSearch] = useState('');
  const [hideDone, setHideDone] = useState(false);

  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [expandedParents, setExpandedParents] = useState<Record<string, boolean>>({});
  const [inlineAddGroup, setInlineAddGroup] = useState<string | null>(null);
  const [inlineTitle, setInlineTitle] = useState('');

  const [selectedTaskId, setSelectedTaskId] = useState<string | null>(null);
  const [creatingModal, setCreatingModal] = useState(false);
  const [newDraft, setNewDraft] = useState({ title: '', space_id: '', status: 'todo', priority: '', start_on: '', due_on: '', body: '' });
  const [dragTaskId, setDragTaskId] = useState<string | null>(null);
  const [calMonth, setCalMonth] = useState(() => {
    const d = new Date();
    return new Date(d.getFullYear(), d.getMonth(), 1);
  });
  const [sortCol, setSortCol] = useState<'title' | 'status' | 'priority' | 'due_on' | 'space_name'>('status');
  const [sortAsc, setSortAsc] = useState(true);
  const [error, setError] = useState('');

  const loadTasks = useCallback(async () => {
    try {
      const rows = await api.tasksList(spaceFilter === 'all' ? undefined : spaceFilter);
      setTasks(Array.isArray(rows) ? rows : []);
      setError('');
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [spaceFilter]);

  useEffect(() => { loadTasks(); }, [loadTasks]);
  useEffect(() => {
    const un = on('space://updated', () => { loadTasks(); });
    return () => { un.then((f) => f()); };
  }, [loadTasks]);

  useEffect(() => { try { localStorage.setItem('arh.tasks.view', JSON.stringify(view)); } catch {} }, [view]);
  useEffect(() => { try { localStorage.setItem('arh.tasks.groupby', JSON.stringify(groupBy)); } catch {} }, [groupBy]);

  const ensureSpaceId = async (): Promise<string> => {
    if (spaceFilter !== 'all') return spaceFilter;
    if (newDraft.space_id) return newDraft.space_id;
    if (spaces.length > 0) return spaces[0].id;
    const created = await inv<{ id: string }>('space_save', { space: { name: 'Personal', description: 'Default task workspace' } });
    onReloadSpaces?.();
    return created.id;
  };

  const patchTask = async (id: string, patch: Partial<TaskItem>) => {
    setTasks((prev) => prev.map((t) => (t.id === id ? { ...t, ...patch } : t)));
    try {
      await inv('node_save', { node: { id, ...patch } });
      loadTasks();
    } catch (e) {
      setError(String(e));
      loadTasks();
    }
  };

  const deleteTask = async (id: string) => {
    if (selectedTaskId === id) setSelectedTaskId(null);
    setTasks((prev) => prev.filter((t) => t.id !== id && t.parent_id !== id));
    try {
      await inv('node_delete', { id });
      loadTasks();
    } catch (e) {
      setError(String(e));
      loadTasks();
    }
  };

  const createTask = async (fields: {
    title: string;
    space_id?: string;
    parent_id?: string | null;
    status?: string;
    priority?: string;
    start_on?: string;
    due_on?: string;
    body?: string;
  }) => {
    const title = fields.title.trim();
    if (!title) return;
    try {
      const sid = fields.space_id || (await ensureSpaceId());
      await inv('node_save', {
        node: {
          space_id: sid,
          parent_id: fields.parent_id ?? null,
          kind: 'task',
          title,
          status: fields.status || 'todo',
          priority: fields.priority || '',
          start_on: fields.start_on || '',
          due_on: fields.due_on || '',
          body: fields.body || '',
        },
      });
      await loadTasks();
    } catch (e) {
      setError(String(e));
    }
  };

  // Subtasks map keyed by parent task ID
  const subtasksByParent = useMemo(() => {
    const map = new Map<string, TaskItem[]>();
    for (const t of tasks) {
      if (t.parent_id && t.parent_kind === 'task') {
        const list = map.get(t.parent_id) || [];
        list.push(t);
        map.set(t.parent_id, list);
      }
    }
    return map;
  }, [tasks]);

  // Top-level tasks (either no parent or parent is a folder)
  const topTasks = useMemo(() => {
    const q = search.trim().toLowerCase();
    return tasks.filter((t) => {
      if (t.parent_id && t.parent_kind === 'task') return false;
      if (hideDone && normalizeStatus(t.status) === 'done') return false;
      if (priorityFilter !== 'all' && t.priority !== priorityFilter) return false;
      if (q && !t.title.toLowerCase().includes(q) && !t.space_name.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [tasks, search, hideDone, priorityFilter]);

  const counts = useMemo(() => {
    const open = topTasks.filter((t) => normalizeStatus(t.status) !== 'done').length;
    const done = topTasks.filter((t) => normalizeStatus(t.status) === 'done').length;
    const today = new Date().toISOString().slice(0, 10);
    const overdue = topTasks.filter((t) => t.due_on && t.due_on < today && normalizeStatus(t.status) !== 'done').length;
    return { total: topTasks.length, open, done, overdue };
  }, [topTasks]);

  const groups = useMemo(() => {
    if (groupBy === 'status') {
      return STATUSES.map((st) => ({
        key: st.id,
        label: st.label.toUpperCase(),
        badgeClass: st.badge,
        dot: st.dot,
        defaultStatus: st.id,
        items: topTasks.filter((t) => normalizeStatus(t.status) === st.id),
      }));
    }
    if (groupBy === 'priority') {
      return [...PRIORITIES.slice(1), PRIORITIES[0]].map((pr) => ({
        key: pr.id || 'none',
        label: (pr.label === 'None' ? 'No Priority' : pr.label).toUpperCase(),
        badgeClass: pr.id ? pr.badge : 'bg-slate-100 text-slate-500 border-slate-200',
        dot: pr.id === 'Urgent' ? 'bg-rose-500' : pr.id === 'High' ? 'bg-amber-500' : pr.id === 'Normal' ? 'bg-sky-500' : 'bg-slate-400',
        defaultPriority: pr.id,
        items: topTasks.filter((t) => (t.priority || '') === pr.id),
      }));
    }
    // Group by Space
    const bySpace = new Map<string, { name: string; items: TaskItem[] }>();
    for (const sp of spaces) bySpace.set(sp.id, { name: sp.name, items: [] });
    for (const t of topTasks) {
      const cur = bySpace.get(t.space_id) || { name: t.space_name, items: [] };
      cur.items.push(t);
      bySpace.set(t.space_id, cur);
    }
    return Array.from(bySpace.entries()).map(([sid, val]) => ({
      key: sid,
      label: val.name.toUpperCase(),
      badgeClass: 'bg-indigo-50 text-[#6d57ff] border-indigo-200/80',
      dot: 'bg-[#6d57ff]',
      defaultSpaceId: sid,
      items: val.items,
    }));
  }, [groupBy, topTasks, spaces]);

  const sortedTableTasks = useMemo(() => {
    const orderPrio: Record<string, number> = { Urgent: 0, High: 1, Normal: 2, Low: 3, '': 4 };
    const orderStat: Record<string, number> = { todo: 0, doing: 1, review: 2, done: 3 };
    return [...topTasks].sort((a, b) => {
      let cmp = 0;
      if (sortCol === 'title') cmp = a.title.localeCompare(b.title);
      else if (sortCol === 'space_name') cmp = a.space_name.localeCompare(b.space_name);
      else if (sortCol === 'due_on') cmp = (a.due_on || '9999').localeCompare(b.due_on || '9999');
      else if (sortCol === 'priority') cmp = (orderPrio[a.priority] ?? 4) - (orderPrio[b.priority] ?? 4);
      else cmp = (orderStat[normalizeStatus(a.status)] ?? 0) - (orderStat[normalizeStatus(b.status)] ?? 0);
      return sortAsc ? cmp : -cmp;
    });
  }, [topTasks, sortCol, sortAsc]);

  const selectedTask = useMemo(() => tasks.find((t) => t.id === selectedTaskId) || null, [tasks, selectedTaskId]);

  const submitInline = async (g: any) => {
    const title = inlineTitle.trim();
    if (!title) { setInlineAddGroup(null); return; }
    setInlineTitle('');
    setInlineAddGroup(null);
    await createTask({
      title,
      space_id: g.defaultSpaceId,
      status: g.defaultStatus || 'todo',
      priority: g.defaultPriority || '',
    });
  };

  const todayIso = new Date().toISOString().slice(0, 10);

  return (
    <div className="flex-1 flex flex-col min-h-0 canvas-bg relative">
      {/* Top ClickUp-style Header + View Bar */}
      <div className="px-5 pt-4 pb-3 border-b border-[#e6e7f0] bg-white/85 backdrop-blur-sm shrink-0 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <h1 className="text-lg font-semibold text-slate-900 tracking-tight">Tasks</h1>
            <div className="flex items-center gap-1.5 text-[11px] text-slate-500">
              <span className="px-2 py-0.5 rounded-full bg-[#f6f6fb] border border-[#e6e7f0] font-medium tabular-nums">{counts.open} open</span>
              <span className="px-2 py-0.5 rounded-full bg-emerald-50 border border-emerald-200/70 text-emerald-700 font-medium tabular-nums">{counts.done} done</span>
              {counts.overdue > 0 && (
                <span className="px-2 py-0.5 rounded-full bg-rose-50 border border-rose-200/70 text-rose-700 font-medium tabular-nums">{counts.overdue} overdue</span>
              )}
            </div>
          </div>

          <button
            type="button"
            onClick={() => {
              setNewDraft({
                title: '',
                space_id: spaceFilter !== 'all' ? spaceFilter : (spaces[0]?.id || ''),
                status: 'todo',
                priority: '',
                start_on: '',
                due_on: '',
                body: '',
              });
              setCreatingModal(true);
            }}
            className="inline-flex items-center gap-1.5 m-brand-btn text-xs font-semibold px-3.5 py-1.5 rounded-xl shadow-xs cursor-pointer hover:opacity-95 transition"
          >
            <PlusI className="w-3.5 h-3.5" />
            <span>New Task</span>
          </button>
        </div>

        {/* View Switcher Tabs + Filters */}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="inline-flex items-center gap-0.5 bg-[#f6f6fb] border border-[#e6e7f0] p-0.5 rounded-xl">
            {[
              { id: 'list', label: 'List', icon: ListI },
              { id: 'board', label: 'Board', icon: BoardI },
              { id: 'table', label: 'Table', icon: TableI },
              { id: 'calendar', label: 'Calendar', icon: CalI },
            ].map((tab) => {
              const Icon = tab.icon;
              const active = view === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setView(tab.id as ViewMode)}
                  className={`inline-flex items-center gap-1.5 px-3 py-1 rounded-lg text-xs font-medium transition cursor-pointer ${
                    active ? 'bg-white text-[#6d57ff] shadow-2xs border border-[#e6e7f0]' : 'text-slate-600 hover:text-slate-900'
                  }`}
                >
                  <Icon className="w-3.5 h-3.5" />
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>

          <div className="flex flex-wrap items-center gap-1.5 text-xs">
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search tasks…"
              className="w-40 sm:w-48 bg-white border border-[#e6e7f0] rounded-lg px-2.5 py-1 text-xs text-slate-800 placeholder:text-slate-400 focus:outline-none focus:border-[#6d57ff]"
            />
            <select
              value={spaceFilter}
              onChange={(e) => setSpaceFilter(e.target.value)}
              aria-label="Filter by space"
              className="bg-white border border-[#e6e7f0] rounded-lg px-2.5 py-1 text-xs text-slate-700 focus:outline-none focus:border-[#6d57ff]"
            >
              <option value="all">All Spaces</option>
              {spaces.map((sp) => (
                <option key={sp.id} value={sp.id}>{sp.name}</option>
              ))}
            </select>
            <select
              value={priorityFilter}
              onChange={(e) => setPriorityFilter(e.target.value)}
              aria-label="Filter by priority"
              className="bg-white border border-[#e6e7f0] rounded-lg px-2.5 py-1 text-xs text-slate-700 focus:outline-none focus:border-[#6d57ff]"
            >
              <option value="all">All Priorities</option>
              {PRIORITIES.filter((p) => p.id).map((p) => (
                <option key={p.id} value={p.id}>{p.label}</option>
              ))}
            </select>
            {view === 'list' && (
              <select
                value={groupBy}
                onChange={(e) => setGroupBy(e.target.value as GroupBy)}
                aria-label="Group by"
                className="bg-white border border-[#e6e7f0] rounded-lg px-2.5 py-1 text-xs text-slate-700 focus:outline-none focus:border-[#6d57ff]"
              >
                <option value="status">Group: Status</option>
                <option value="space">Group: Space</option>
                <option value="priority">Group: Priority</option>
              </select>
            )}
            <button
              type="button"
              onClick={() => setHideDone((v) => !v)}
              className={`px-2.5 py-1 rounded-lg border text-xs font-medium transition cursor-pointer ${
                hideDone ? 'm-active-tint border-[#6d57ff]/30 text-[#6d57ff]' : 'bg-white border-[#e6e7f0] text-slate-600 hover:text-slate-900'
              }`}
            >
              {hideDone ? 'Showing open' : 'Hide done'}
            </button>
          </div>
        </div>
        {error && <p className="text-xs text-rose-600">{error}</p>}
      </div>

      {/* Body Area */}
      <div className="flex-1 min-h-0 overflow-auto p-5">
        {loading ? (
          <p className="text-xs text-slate-400">Loading tasks…</p>
        ) : (
          <>
            {/* ==================== 1. CLICKUP LIST VIEW ==================== */}
            {view === 'list' && (
              <div className="max-w-5xl mx-auto space-y-5">
                {groups.map((g) => {
                  const collapsed = !!collapsedGroups[g.key];
                  return (
                    <section key={g.key} className="bg-white/95 border border-[#e6e7f0] rounded-2xl shadow-2xs overflow-hidden">
                      <div className="flex items-center justify-between px-4 py-2.5 bg-[#f6f6fb]/75 border-b border-[#e6e7f0]">
                        <button
                          type="button"
                          onClick={() => setCollapsedGroups((p) => ({ ...p, [g.key]: !collapsed }))}
                          className="flex items-center gap-2 text-left cursor-pointer"
                        >
                          {collapsed ? <ChevRightI className="w-3.5 h-3.5 text-slate-400" /> : <ChevDownI className="w-3.5 h-3.5 text-slate-400" />}
                          <span className={`inline-flex items-center gap-1.5 text-[10.5px] font-bold tracking-wider px-2.5 py-0.5 rounded-md border ${g.badgeClass}`}>
                            <span className={`w-1.5 h-1.5 rounded-full ${g.dot}`} />
                            {g.label}
                          </span>
                          <span className="text-xs font-medium text-slate-400 tabular-nums">{g.items.length}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => { setInlineAddGroup(g.key); setInlineTitle(''); setCollapsedGroups((p) => ({ ...p, [g.key]: false })); }}
                          className="inline-flex items-center gap-1 text-[11px] font-medium text-slate-500 hover:text-[#6d57ff] px-2 py-1 rounded-lg hover:bg-white transition cursor-pointer"
                        >
                          <PlusI className="w-3 h-3" /> Add Task
                        </button>
                      </div>

                      {!collapsed && (
                        <div>
                          {g.items.length > 0 && (
                            <div className="hidden sm:grid grid-cols-[1fr_110px_115px_95px_105px] gap-3 px-4 py-1.5 text-[10.5px] font-semibold uppercase tracking-wider text-slate-400 border-b border-[#e6e7f0]">
                              <span>Name</span>
                              <span>Space</span>
                              <span>Status</span>
                              <span>Priority</span>
                              <span>Due date</span>
                            </div>
                          )}

                          <div className="divide-y divide-[#e6e7f0]">
                            {g.items.map((t) => {
                              const st = statusMeta(t.status);
                              const pr = prioMeta(t.priority);
                              const subs = subtasksByParent.get(t.id) || [];
                              const isExp = !!expandedParents[t.id];
                              const overdue = t.due_on && t.due_on < todayIso && st.id !== 'done';
                              return (
                                <React.Fragment key={t.id}>
                                  <div className="grid grid-cols-1 sm:grid-cols-[1fr_110px_115px_95px_105px] gap-2 sm:gap-3 items-center px-4 py-2.5 hover:bg-[#f6f6fb]/70 transition">
                                    <div className="flex items-center gap-2 min-w-0">
                                      {subs.length > 0 ? (
                                        <button
                                          type="button"
                                          onClick={() => setExpandedParents((p) => ({ ...p, [t.id]: !isExp }))}
                                          className="p-0.5 text-slate-400 hover:text-slate-700 cursor-pointer"
                                          title="Toggle subtasks"
                                        >
                                          {isExp ? <ChevDownI className="w-3.5 h-3.5" /> : <ChevRightI className="w-3.5 h-3.5" />}
                                        </button>
                                      ) : <span className="w-4 shrink-0" />}
                                      <button
                                        type="button"
                                        onClick={() => patchTask(t.id, { status: st.id === 'done' ? 'todo' : 'done' })}
                                        title={st.id === 'done' ? 'Reopen task' : 'Mark done'}
                                        className={`w-4 h-4 rounded-full border flex items-center justify-center shrink-0 cursor-pointer transition ${
                                          st.id === 'done' ? 'bg-emerald-500 border-emerald-500 text-white' : 'border-slate-300 hover:border-[#6d57ff]'
                                        }`}
                                      >
                                        {st.id === 'done' && <CheckI className="w-2.5 h-2.5" />}
                                      </button>
                                      <button
                                        type="button"
                                        onClick={() => setSelectedTaskId(t.id)}
                                        className={`text-left text-[13px] font-medium truncate hover:text-[#6d57ff] cursor-pointer ${
                                          st.id === 'done' ? 'line-through text-slate-400' : 'text-slate-800'
                                        }`}
                                      >
                                        {t.title}
                                      </button>
                                      {subs.length > 0 && (
                                        <span className="text-[10.5px] px-1.5 py-0.2 rounded-full bg-[#f6f6fb] border border-[#e6e7f0] text-slate-500 shrink-0 tabular-nums">
                                          {subs.filter((s) => normalizeStatus(s.status) === 'done').length}/{subs.length}
                                        </span>
                                      )}
                                    </div>

                                    <div>
                                      <button
                                        type="button"
                                        onClick={() => onOpenSpace?.(t.space_id)}
                                        className="text-[11px] font-medium text-slate-600 hover:text-[#6d57ff] bg-[#f6f6fb] border border-[#e6e7f0] px-2 py-0.5 rounded-md truncate max-w-full cursor-pointer"
                                      >
                                        {t.space_name}
                                      </button>
                                    </div>

                                    <div>
                                      <select
                                        value={st.id}
                                        onChange={(e) => patchTask(t.id, { status: e.target.value })}
                                        className={`text-[11px] font-semibold px-2 py-0.5 rounded-md border cursor-pointer focus:outline-none ${st.badge}`}
                                      >
                                        {STATUSES.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
                                      </select>
                                    </div>

                                    <div>
                                      <select
                                        value={t.priority || ''}
                                        onChange={(e) => patchTask(t.id, { priority: e.target.value })}
                                        className={`text-[11px] font-medium px-2 py-0.5 rounded-md border border-[#e6e7f0] bg-white cursor-pointer focus:outline-none ${pr.flag}`}
                                      >
                                        {PRIORITIES.map((p) => <option key={p.id || 'none'} value={p.id}>{p.label}</option>)}
                                      </select>
                                    </div>

                                    <div className="flex items-center">
                                      <input
                                        type="date"
                                        value={t.due_on || ''}
                                        onChange={(e) => patchTask(t.id, { due_on: e.target.value })}
                                        className={`text-[11px] bg-transparent focus:outline-none cursor-pointer ${overdue ? 'text-rose-600 font-semibold' : 'text-slate-500'}`}
                                      />
                                    </div>
                                  </div>

                                  {isExp && subs.map((sub) => {
                                    const sst = statusMeta(sub.status);
                                    return (
                                      <div key={sub.id} className="flex items-center gap-3 pl-12 pr-4 py-1.5 bg-[#f6f6fb]/45 text-xs">
                                        <button
                                          type="button"
                                          onClick={() => patchTask(sub.id, { status: sst.id === 'done' ? 'todo' : 'done' })}
                                          className={`w-3.5 h-3.5 rounded border flex items-center justify-center shrink-0 cursor-pointer ${
                                            sst.id === 'done' ? 'bg-emerald-500 border-emerald-500 text-white' : 'border-slate-300'
                                          }`}
                                        >
                                          {sst.id === 'done' && <CheckI className="w-2.5 h-2.5" />}
                                        </button>
                                        <button
                                          type="button"
                                          onClick={() => setSelectedTaskId(sub.id)}
                                          className={`flex-1 text-left truncate hover:text-[#6d57ff] cursor-pointer ${sst.id === 'done' ? 'line-through text-slate-400' : 'text-slate-700'}`}
                                        >
                                          {sub.title}
                                        </button>
                                        <span className={`text-[10px] px-1.5 py-0.2 rounded border ${sst.badge}`}>{sst.label}</span>
                                      </div>
                                    );
                                  })}
                                </React.Fragment>
                              );
                            })}

                            {inlineAddGroup === g.key ? (
                              <form
                                onSubmit={(e) => { e.preventDefault(); submitInline(g); }}
                                className="flex items-center gap-2 px-4 py-2 bg-[#f6f6fb]/60"
                              >
                                <input
                                  autoFocus
                                  value={inlineTitle}
                                  onChange={(e) => setInlineTitle(e.target.value)}
                                  onKeyDown={(e) => { if (e.key === 'Escape') setInlineAddGroup(null); }}
                                  placeholder="Task name… (Enter to save, Esc to cancel)"
                                  className="flex-1 bg-white border border-[#e6e7f0] rounded-lg px-2.5 py-1 text-xs focus:outline-none focus:border-[#6d57ff]"
                                />
                                <button type="submit" className="px-3 py-1 rounded-lg m-brand-btn text-xs font-medium cursor-pointer">Save</button>
                                <button type="button" onClick={() => setInlineAddGroup(null)} className="px-2 py-1 text-xs text-slate-500">Cancel</button>
                              </form>
                            ) : (
                              <button
                                type="button"
                                onClick={() => { setInlineAddGroup(g.key); setInlineTitle(''); }}
                                className="w-full text-left px-4 py-2 text-xs text-slate-400 hover:text-[#6d57ff] hover:bg-[#f6f6fb]/60 transition cursor-pointer"
                              >
                                + Add task
                              </button>
                            )}
                          </div>
                        </div>
                      )}
                    </section>
                  );
                })}
              </div>
            )}

            {/* ==================== 2. CLICKUP BOARD (KANBAN) VIEW ==================== */}
            {view === 'board' && (
              <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-4 items-start">
                {STATUSES.map((col) => {
                  const colTasks = topTasks.filter((t) => normalizeStatus(t.status) === col.id);
                  return (
                    <div
                      key={col.id}
                      onDragOver={(e) => e.preventDefault()}
                      onDrop={() => { if (dragTaskId) { patchTask(dragTaskId, { status: col.id }); setDragTaskId(null); } }}
                      className="bg-[#f6f6fb]/90 border border-[#e6e7f0] rounded-2xl p-3 flex flex-col gap-2.5 min-h-[340px]"
                    >
                      <div className="flex items-center justify-between px-1">
                        <span className={`inline-flex items-center gap-1.5 text-[10.5px] font-bold uppercase tracking-wider px-2.5 py-0.5 rounded-md border ${col.badge}`}>
                          <span className={`w-1.5 h-1.5 rounded-full ${col.dot}`} />
                          {col.label}
                        </span>
                        <span className="text-xs font-semibold text-slate-400 tabular-nums">{colTasks.length}</span>
                      </div>

                      <div className="space-y-2">
                        {colTasks.map((t) => {
                          const pr = prioMeta(t.priority);
                          const subs = subtasksByParent.get(t.id) || [];
                          const overdue = t.due_on && t.due_on < todayIso && col.id !== 'done';
                          return (
                            <div
                              key={t.id}
                              draggable
                              onDragStart={() => setDragTaskId(t.id)}
                              onDragEnd={() => setDragTaskId(null)}
                              onClick={() => setSelectedTaskId(t.id)}
                              className="bg-white border border-[#e6e7f0] hover:border-[#6d57ff]/40 rounded-xl p-3 shadow-2xs hover:shadow-sm transition cursor-pointer space-y-2"
                            >
                              <div className="flex items-center justify-between gap-2 text-[10.5px]">
                                <span className="font-medium text-slate-500 bg-[#f6f6fb] border border-[#e6e7f0] px-1.5 py-0.2 rounded truncate">{t.space_name}</span>
                                {t.priority && (
                                  <span className={`inline-flex items-center gap-1 px-1.5 py-0.2 rounded border text-[10px] font-semibold ${pr.badge}`}>
                                    <FlagI className="w-2.5 h-2.5" />{t.priority}
                                  </span>
                                )}
                              </div>
                              <p className={`text-[13px] font-medium leading-snug ${col.id === 'done' ? 'line-through text-slate-400' : 'text-slate-900'}`}>
                                {t.title}
                              </p>
                              <div className="flex items-center justify-between text-[11px] text-slate-400 pt-1">
                                <div className="flex items-center gap-2">
                                  {t.due_on && <span className={overdue ? 'text-rose-600 font-semibold' : ''}>Due {t.due_on}</span>}
                                  {subs.length > 0 && (
                                    <span className="tabular-nums">{subs.filter((s) => normalizeStatus(s.status) === 'done').length}/{subs.length} sub</span>
                                  )}
                                </div>
                                <div className="flex items-center gap-1" onClick={(e) => e.stopPropagation()}>
                                  {col.id !== 'todo' && (
                                    <button
                                      type="button"
                                      title="Move back"
                                      onClick={() => {
                                        const idx = STATUSES.findIndex((s) => s.id === col.id);
                                        if (idx > 0) patchTask(t.id, { status: STATUSES[idx - 1].id });
                                      }}
                                      className="p-0.5 rounded hover:bg-[#f6f6fb] text-slate-400 hover:text-slate-700 cursor-pointer"
                                    >
                                      <ChevLeftI className="w-3.5 h-3.5" />
                                    </button>
                                  )}
                                  {col.id !== 'done' && (
                                    <button
                                      type="button"
                                      title="Advance status"
                                      onClick={() => {
                                        const idx = STATUSES.findIndex((s) => s.id === col.id);
                                        if (idx < STATUSES.length - 1) patchTask(t.id, { status: STATUSES[idx + 1].id });
                                      }}
                                      className="p-0.5 rounded hover:bg-[#f6f6fb] text-slate-400 hover:text-[#6d57ff] cursor-pointer"
                                    >
                                      <ChevRightI className="w-3.5 h-3.5" />
                                    </button>
                                  )}
                                </div>
                              </div>
                            </div>
                          );
                        })}
                      </div>

                      {inlineAddGroup === `board:${col.id}` ? (
                        <form
                          onSubmit={(e) => { e.preventDefault(); submitInline({ defaultStatus: col.id }); }}
                          className="space-y-1.5 bg-white border border-[#e6e7f0] rounded-xl p-2"
                        >
                          <input
                            autoFocus
                            value={inlineTitle}
                            onChange={(e) => setInlineTitle(e.target.value)}
                            onKeyDown={(e) => { if (e.key === 'Escape') setInlineAddGroup(null); }}
                            placeholder="Task name…"
                            className="w-full text-xs focus:outline-none"
                          />
                          <div className="flex justify-end gap-1">
                            <button type="button" onClick={() => setInlineAddGroup(null)} className="px-2 py-0.5 text-[11px] text-slate-500">Cancel</button>
                            <button type="submit" className="px-2.5 py-0.5 rounded-md m-brand-btn text-[11px] font-medium cursor-pointer">Add</button>
                          </div>
                        </form>
                      ) : (
                        <button
                          type="button"
                          onClick={() => { setInlineAddGroup(`board:${col.id}`); setInlineTitle(''); }}
                          className="w-full py-1.5 rounded-xl border border-dashed border-[#e6e7f0] hover:border-[#6d57ff]/50 text-xs font-medium text-slate-400 hover:text-[#6d57ff] transition cursor-pointer"
                        >
                          + Add Task
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            )}

            {/* ==================== 3. CLICKUP TABLE VIEW ==================== */}
            {view === 'table' && (
              <div className="max-w-6xl mx-auto bg-white border border-[#e6e7f0] rounded-2xl shadow-2xs overflow-hidden">
                <div className="overflow-x-auto">
                  <table className="w-full text-left border-collapse text-xs">
                    <thead>
                      <tr className="bg-[#f6f6fb] border-b border-[#e6e7f0] text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                        {[
                          { id: 'title', label: 'Task' },
                          { id: 'space_name', label: 'Space' },
                          { id: 'status', label: 'Status' },
                          { id: 'priority', label: 'Priority' },
                          { id: 'due_on', label: 'Due Date' },
                        ].map((c) => (
                          <th key={c.id} className="px-3.5 py-2.5">
                            <button
                              type="button"
                              onClick={() => {
                                if (sortCol === c.id) setSortAsc((v) => !v);
                                else { setSortCol(c.id as any); setSortAsc(true); }
                              }}
                              className="inline-flex items-center gap-1 hover:text-slate-900 cursor-pointer"
                            >
                              <span>{c.label}</span>
                              {sortCol === c.id && <span>{sortAsc ? '↑' : '↓'}</span>}
                            </button>
                          </th>
                        ))}
                        <th className="px-3.5 py-2.5">Start Date</th>
                        <th className="px-3.5 py-2.5">Subtasks</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-[#e6e7f0]">
                      {sortedTableTasks.map((t) => {
                        const st = statusMeta(t.status);
                        const pr = prioMeta(t.priority);
                        const subs = subtasksByParent.get(t.id) || [];
                        return (
                          <tr key={t.id} className="hover:bg-[#f6f6fb]/65 transition">
                            <td className="px-3.5 py-2.5 font-medium text-slate-900 max-w-[280px]">
                              <button type="button" onClick={() => setSelectedTaskId(t.id)} className="text-left hover:text-[#6d57ff] truncate block w-full cursor-pointer">
                                {t.title}
                              </button>
                            </td>
                            <td className="px-3.5 py-2.5">
                              <span className="px-2 py-0.5 rounded-md bg-[#f6f6fb] border border-[#e6e7f0] text-slate-600 font-medium">{t.space_name}</span>
                            </td>
                            <td className="px-3.5 py-2.5">
                              <select value={st.id} onChange={(e) => patchTask(t.id, { status: e.target.value })} className={`text-[11px] font-semibold px-2 py-0.5 rounded-md border ${st.badge}`}>
                                {STATUSES.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
                              </select>
                            </td>
                            <td className="px-3.5 py-2.5">
                              <select value={t.priority || ''} onChange={(e) => patchTask(t.id, { priority: e.target.value })} className={`text-[11px] font-medium px-2 py-0.5 rounded-md border border-[#e6e7f0] bg-white ${pr.flag}`}>
                                {PRIORITIES.map((p) => <option key={p.id || 'none'} value={p.id}>{p.label}</option>)}
                              </select>
                            </td>
                            <td className="px-3.5 py-2.5">
                              <input type="date" value={t.due_on || ''} onChange={(e) => patchTask(t.id, { due_on: e.target.value })} className="bg-transparent text-slate-600 focus:outline-none" />
                            </td>
                            <td className="px-3.5 py-2.5">
                              <input type="date" value={t.start_on || ''} onChange={(e) => patchTask(t.id, { start_on: e.target.value })} className="bg-transparent text-slate-600 focus:outline-none" />
                            </td>
                            <td className="px-3.5 py-2.5 text-slate-500 tabular-nums">
                              {subs.length ? `${subs.filter((s) => normalizeStatus(s.status) === 'done').length}/${subs.length}` : '—'}
                            </td>
                          </tr>
                        );
                      })}
                      {sortedTableTasks.length === 0 && (
                        <tr><td colSpan={7} className="px-4 py-8 text-center text-slate-400">No tasks match your filters.</td></tr>
                      )}
                    </tbody>
                  </table>
                </div>
              </div>
            )}

            {/* ==================== 4. CLICKUP CALENDAR VIEW ==================== */}
            {view === 'calendar' && (() => {
              const year = calMonth.getFullYear();
              const month = calMonth.getMonth();
              const firstDay = new Date(year, month, 1).getDay();
              const daysInMonth = new Date(year, month + 1, 0).getDate();
              const cells: (number | null)[] = [];
              for (let i = 0; i < firstDay; i++) cells.push(null);
              for (let d = 1; d <= daysInMonth; d++) cells.push(d);
              while (cells.length % 7 !== 0) cells.push(null);
              const unscheduled = topTasks.filter((t) => !t.due_on && !t.start_on);

              return (
                <div className="max-w-6xl mx-auto grid grid-cols-1 lg:grid-cols-[1fr_240px] gap-4 items-start">
                  <div className="bg-white border border-[#e6e7f0] rounded-2xl shadow-2xs overflow-hidden">
                    <div className="flex items-center justify-between px-4 py-3 border-b border-[#e6e7f0] bg-[#f6f6fb]/70">
                      <h2 className="text-sm font-semibold text-slate-900">
                        {calMonth.toLocaleDateString([], { month: 'long', year: 'numeric' })}
                      </h2>
                      <div className="flex items-center gap-1">
                        <button type="button" onClick={() => setCalMonth(new Date(year, month - 1, 1))} className="p-1.5 rounded-lg bg-white border border-[#e6e7f0] hover:bg-[#f6f6fb] cursor-pointer"><ChevLeftI className="w-3.5 h-3.5" /></button>
                        <button type="button" onClick={() => setCalMonth(new Date(new Date().getFullYear(), new Date().getMonth(), 1))} className="px-2.5 py-1 rounded-lg bg-white border border-[#e6e7f0] text-xs font-medium hover:bg-[#f6f6fb] cursor-pointer">Today</button>
                        <button type="button" onClick={() => setCalMonth(new Date(year, month + 1, 1))} className="p-1.5 rounded-lg bg-white border border-[#e6e7f0] hover:bg-[#f6f6fb] cursor-pointer"><ChevRightI className="w-3.5 h-3.5" /></button>
                      </div>
                    </div>
                    <div className="grid grid-cols-7 border-b border-[#e6e7f0] bg-[#f6f6fb]/40 text-[10.5px] font-semibold uppercase tracking-wider text-slate-400">
                      {['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].map((d) => (
                        <div key={d} className="px-2.5 py-1.5 border-r last:border-r-0 border-[#e6e7f0]">{d}</div>
                      ))}
                    </div>
                    <div className="grid grid-cols-7">
                      {cells.map((day, idx) => {
                        const iso = day ? `${year}-${String(month + 1).padStart(2, '0')}-${String(day).padStart(2, '0')}` : '';
                        const dayTasks = day ? topTasks.filter((t) => (t.due_on || t.start_on) === iso) : [];
                        const isToday = iso === todayIso;
                        return (
                          <div key={idx} className={`min-h-[96px] p-1.5 border-b border-r border-[#e6e7f0] ${day ? 'bg-white' : 'bg-[#f6f6fb]/50'} group`}>
                            {day && (
                              <>
                                <div className="flex items-center justify-between mb-1">
                                  <span className={`text-[11px] font-semibold w-5 h-5 rounded-full flex items-center justify-center ${isToday ? 'm-brand-btn' : 'text-slate-500'}`}>
                                    {day}
                                  </span>
                                  <button
                                    type="button"
                                    onClick={() => {
                                      setNewDraft({ title: '', space_id: spaceFilter !== 'all' ? spaceFilter : (spaces[0]?.id || ''), status: 'todo', priority: '', start_on: '', due_on: iso, body: '' });
                                      setCreatingModal(true);
                                    }}
                                    className="opacity-0 group-hover:opacity-100 p-0.5 rounded hover:bg-[#f6f6fb] text-slate-400 hover:text-[#6d57ff] cursor-pointer"
                                    title={`Add task due ${iso}`}
                                  >
                                    <PlusI className="w-3 h-3" />
                                  </button>
                                </div>
                                <div className="space-y-1">
                                  {dayTasks.map((t) => {
                                    const st = statusMeta(t.status);
                                    return (
                                      <button
                                        key={t.id}
                                        type="button"
                                        onClick={() => setSelectedTaskId(t.id)}
                                        className={`w-full text-left px-1.5 py-0.5 rounded text-[10.5px] font-medium truncate border cursor-pointer ${st.badge}`}
                                      >
                                        {t.title}
                                      </button>
                                    );
                                  })}
                                </div>
                              </>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </div>

                  {/* Unscheduled Sidebar */}
                  <div className="bg-white border border-[#e6e7f0] rounded-2xl p-3 space-y-2 shadow-2xs">
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-semibold text-slate-800">Unscheduled</span>
                      <span className="text-[11px] text-slate-400 tabular-nums">{unscheduled.length}</span>
                    </div>
                    {unscheduled.length === 0 ? (
                      <p className="text-[11px] text-slate-400 py-2">All tasks have dates.</p>
                    ) : (
                      <div className="space-y-1 max-h-[460px] overflow-y-auto">
                        {unscheduled.map((t) => (
                          <button
                            key={t.id}
                            type="button"
                            onClick={() => setSelectedTaskId(t.id)}
                            className="w-full text-left px-2.5 py-1.5 rounded-lg border border-[#e6e7f0] bg-[#f6f6fb]/70 hover:bg-white text-xs text-slate-700 truncate cursor-pointer"
                          >
                            {t.title}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              );
            })()}
          </>
        )}
      </div>

      {/* ==================== TASK DETAIL DRAWER ==================== */}
      {selectedTask && (
        <TaskDetailDrawer
          task={selectedTask}
          subtasks={subtasksByParent.get(selectedTask.id) || []}
          onClose={() => setSelectedTaskId(null)}
          onPatch={(p) => patchTask(selectedTask.id, p)}
          onDelete={() => deleteTask(selectedTask.id)}
          onPatchSubtask={patchTask}
          onDeleteSubtask={deleteTask}
          onAddSubtask={(title) => createTask({ title, space_id: selectedTask.space_id, parent_id: selectedTask.id, status: 'todo' })}
          onAskTask={onAskTask ? () => onAskTask(selectedTask) : undefined}
        />
      )}

      {/* ==================== NEW TASK MODAL ==================== */}
      {creatingModal && (
        <div className="fixed inset-0 z-50 bg-slate-900/30 backdrop-blur-xs flex items-center justify-center p-4" onMouseDown={(e) => e.target === e.currentTarget && setCreatingModal(false)}>
          <form
            onSubmit={async (e) => {
              e.preventDefault();
              await createTask(newDraft);
              setCreatingModal(false);
            }}
            className="w-full max-w-lg bg-white border border-[#e6e7f0] rounded-2xl shadow-2xl overflow-hidden"
          >
            <div className="flex items-center justify-between px-5 py-3.5 border-b border-[#e6e7f0]">
              <h2 className="text-sm font-semibold text-slate-900">New Task</h2>
              <button type="button" onClick={() => setCreatingModal(false)} className="p-1 rounded-lg text-slate-400 hover:bg-slate-100"><XI /></button>
            </div>
            <div className="p-5 space-y-3 text-xs">
              <input
                autoFocus
                required
                value={newDraft.title}
                onChange={(e) => setNewDraft({ ...newDraft, title: e.target.value })}
                placeholder="Task name…"
                className="w-full text-sm font-medium border border-[#e6e7f0] rounded-xl px-3 py-2 focus:outline-none focus:border-[#6d57ff]"
              />
              <textarea
                rows={3}
                value={newDraft.body}
                onChange={(e) => setNewDraft({ ...newDraft, body: e.target.value })}
                placeholder="Description or acceptance criteria…"
                className="w-full border border-[#e6e7f0] rounded-xl px-3 py-2 resize-none focus:outline-none focus:border-[#6d57ff]"
              />
              <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
                <label className="space-y-1">
                  <span className="text-[11px] font-medium text-slate-500">Space</span>
                  <select value={newDraft.space_id} onChange={(e) => setNewDraft({ ...newDraft, space_id: e.target.value })} className="w-full border border-[#e6e7f0] rounded-lg px-2 py-1.5 bg-white">
                    {spaces.length === 0 && <option value="">Personal (auto)</option>}
                    {spaces.map((sp) => <option key={sp.id} value={sp.id}>{sp.name}</option>)}
                  </select>
                </label>
                <label className="space-y-1">
                  <span className="text-[11px] font-medium text-slate-500">Status</span>
                  <select value={newDraft.status} onChange={(e) => setNewDraft({ ...newDraft, status: e.target.value })} className="w-full border border-[#e6e7f0] rounded-lg px-2 py-1.5 bg-white">
                    {STATUSES.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
                  </select>
                </label>
                <label className="space-y-1">
                  <span className="text-[11px] font-medium text-slate-500">Priority</span>
                  <select value={newDraft.priority} onChange={(e) => setNewDraft({ ...newDraft, priority: e.target.value })} className="w-full border border-[#e6e7f0] rounded-lg px-2 py-1.5 bg-white">
                    {PRIORITIES.map((p) => <option key={p.id || 'none'} value={p.id}>{p.label}</option>)}
                  </select>
                </label>
                <label className="space-y-1">
                  <span className="text-[11px] font-medium text-slate-500">Start Date</span>
                  <input type="date" value={newDraft.start_on} onChange={(e) => setNewDraft({ ...newDraft, start_on: e.target.value })} className="w-full border border-[#e6e7f0] rounded-lg px-2 py-1.5 bg-white" />
                </label>
                <label className="space-y-1">
                  <span className="text-[11px] font-medium text-slate-500">Due Date</span>
                  <input type="date" value={newDraft.due_on} onChange={(e) => setNewDraft({ ...newDraft, due_on: e.target.value })} className="w-full border border-[#e6e7f0] rounded-lg px-2 py-1.5 bg-white" />
                </label>
              </div>
            </div>
            <div className="flex justify-end gap-2 px-5 py-3 border-t border-[#e6e7f0] bg-[#f6f6fb]/60">
              <button type="button" onClick={() => setCreatingModal(false)} className="px-3.5 py-1.5 rounded-lg border border-[#e6e7f0] bg-white text-xs font-medium text-slate-700">Cancel</button>
              <button type="submit" disabled={!newDraft.title.trim()} className="px-4 py-1.5 rounded-lg m-brand-btn text-xs font-semibold disabled:opacity-40 cursor-pointer">Create Task</button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}

function TaskDetailDrawer({
  task,
  subtasks,
  onClose,
  onPatch,
  onDelete,
  onPatchSubtask,
  onDeleteSubtask,
  onAddSubtask,
  onAskTask,
}: {
  task: TaskItem;
  subtasks: TaskItem[];
  onClose: () => void;
  onPatch: (p: Partial<TaskItem>) => void;
  onDelete: () => void;
  onPatchSubtask: (id: string, p: Partial<TaskItem>) => void;
  onDeleteSubtask: (id: string) => void;
  onAddSubtask: (title: string) => Promise<void>;
  onAskTask?: () => void;
}) {
  const [title, setTitle] = useState(task.title);
  const [body, setBody] = useState(task.body || '');
  const [preview, setPreview] = useState(false);
  const [subTitle, setSubTitle] = useState('');
  const [confirmDel, setConfirmDel] = useState(false);

  useEffect(() => {
    setTitle(task.title);
    setBody(task.body || '');
    setConfirmDel(false);
  }, [task.id, task.title, task.body]);

  const st = statusMeta(task.status);
  return (
    <div className="fixed inset-0 z-40 flex justify-end bg-slate-900/15" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="w-full max-w-lg bg-white border-l border-[#e6e7f0] shadow-2xl flex flex-col h-full">
        <div className="flex items-center justify-between px-5 py-3.5 border-b border-[#e6e7f0] bg-[#f6f6fb]/60">
          <div className="flex items-center gap-2 text-xs text-slate-500">
            <span className="font-medium text-[#6d57ff]">{task.space_name}</span>
            {task.parent_title && <><span>/</span><span className="truncate max-w-[160px]">{task.parent_title}</span></>}
          </div>
          <div className="flex items-center gap-1.5">
            {onAskTask && (
              <button type="button" onClick={onAskTask} className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg m-active-tint border border-[#e6e7f0] text-[#6d57ff] text-xs font-medium cursor-pointer">
                <SparkI className="w-3.5 h-3.5" /> Ask Musaid
              </button>
            )}
            {confirmDel ? (
              <button type="button" onClick={onDelete} className="px-2.5 py-1 rounded-lg bg-rose-600 text-white text-xs font-semibold cursor-pointer">Confirm Delete</button>
            ) : (
              <button type="button" onClick={() => setConfirmDel(true)} title="Delete task" className="p-1.5 rounded-lg text-slate-400 hover:text-rose-600 hover:bg-rose-50 cursor-pointer"><TrashI className="w-4 h-4" /></button>
            )}
            <button type="button" onClick={onClose} aria-label="Close drawer" className="p-1.5 rounded-lg text-slate-400 hover:bg-slate-100 cursor-pointer"><XI /></button>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto p-5 space-y-5">
          <input
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            onBlur={() => { if (title.trim() && title.trim() !== task.title) onPatch({ title: title.trim() }); }}
            onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); }}
            className="w-full text-lg font-semibold text-slate-900 focus:outline-none border-b border-transparent focus:border-[#e6e7f0] pb-1"
          />

          <div className="grid grid-cols-2 gap-3 text-xs">
            <div className="space-y-1">
              <span className="text-[11px] font-medium text-slate-400">Status</span>
              <select value={st.id} onChange={(e) => onPatch({ status: e.target.value })} className={`w-full font-semibold px-2.5 py-1.5 rounded-lg border ${st.badge}`}>
                {STATUSES.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
              </select>
            </div>
            <div className="space-y-1">
              <span className="text-[11px] font-medium text-slate-400">Priority</span>
              <select value={task.priority || ''} onChange={(e) => onPatch({ priority: e.target.value })} className="w-full font-medium px-2.5 py-1.5 rounded-lg border border-[#e6e7f0] bg-white">
                {PRIORITIES.map((p) => <option key={p.id || 'none'} value={p.id}>{p.label}</option>)}
              </select>
            </div>
            <div className="space-y-1">
              <span className="text-[11px] font-medium text-slate-400">Start Date</span>
              <input type="date" value={task.start_on || ''} onChange={(e) => onPatch({ start_on: e.target.value })} className="w-full px-2.5 py-1.5 rounded-lg border border-[#e6e7f0] bg-white" />
            </div>
            <div className="space-y-1">
              <span className="text-[11px] font-medium text-slate-400">Due Date</span>
              <input type="date" value={task.due_on || ''} onChange={(e) => onPatch({ due_on: e.target.value })} className="w-full px-2.5 py-1.5 rounded-lg border border-[#e6e7f0] bg-white" />
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-slate-700">Description</span>
              <button type="button" onClick={() => setPreview((v) => !v)} className="text-[11px] text-[#6d57ff] hover:underline cursor-pointer">
                {preview ? 'Edit' : 'Preview'}
              </button>
            </div>
            {preview ? (
              <div className="md text-xs text-slate-700 p-3 rounded-xl border border-[#e6e7f0] bg-[#f6f6fb]/60 min-h-[96px]" dangerouslySetInnerHTML={{ __html: md(body || '*No description yet.*') }} />
            ) : (
              <textarea
                rows={4}
                value={body}
                onChange={(e) => setBody(e.target.value)}
                onBlur={() => { if (body !== (task.body || '')) onPatch({ body }); }}
                placeholder="Add notes, checklist, or links (Markdown supported)…"
                className="w-full text-xs text-slate-800 border border-[#e6e7f0] rounded-xl p-3 focus:outline-none focus:border-[#6d57ff] resize-y"
              />
            )}
          </div>

          {/* Subtasks */}
          <div className="space-y-2 pt-2 border-t border-[#e6e7f0]">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-slate-700">Subtasks</span>
              <span className="text-[11px] text-slate-400 tabular-nums">
                {subtasks.filter((s) => normalizeStatus(s.status) === 'done').length}/{subtasks.length}
              </span>
            </div>
            <div className="space-y-1">
              {subtasks.map((sub) => {
                const done = normalizeStatus(sub.status) === 'done';
                return (
                  <div key={sub.id} className="group flex items-center gap-2 px-2.5 py-1.5 rounded-lg border border-[#e6e7f0] bg-[#f6f6fb]/60 text-xs">
                    <button
                      type="button"
                      onClick={() => onPatchSubtask(sub.id, { status: done ? 'todo' : 'done' })}
                      className={`w-4 h-4 rounded border flex items-center justify-center shrink-0 cursor-pointer ${
                        done ? 'bg-emerald-500 border-emerald-500 text-white' : 'border-slate-300 bg-white'
                      }`}
                    >
                      {done && <CheckI className="w-2.5 h-2.5" />}
                    </button>
                    <span className={`flex-1 truncate ${done ? 'line-through text-slate-400' : 'text-slate-700'}`}>{sub.title}</span>
                    <button
                      type="button"
                      onClick={() => onDeleteSubtask(sub.id)}
                      className="opacity-0 group-hover:opacity-100 text-slate-400 hover:text-rose-600 cursor-pointer"
                      aria-label="Delete subtask"
                    >
                      <XI className="w-3.5 h-3.5" />
                    </button>
                  </div>
                );
              })}
            </div>
            <form
              onSubmit={async (e) => {
                e.preventDefault();
                if (!subTitle.trim()) return;
                const t = subTitle.trim();
                setSubTitle('');
                await onAddSubtask(t);
              }}
              className="flex items-center gap-2 pt-1"
            >
              <input
                value={subTitle}
                onChange={(e) => setSubTitle(e.target.value)}
                placeholder="+ Add subtask…"
                className="flex-1 text-xs border border-[#e6e7f0] rounded-lg px-2.5 py-1.5 focus:outline-none focus:border-[#6d57ff]"
              />
              <button type="submit" disabled={!subTitle.trim()} className="px-3 py-1.5 rounded-lg m-brand-btn text-xs font-medium disabled:opacity-40 cursor-pointer">Add</button>
            </form>
          </div>
        </div>
      </div>
    </div>
  );
}
