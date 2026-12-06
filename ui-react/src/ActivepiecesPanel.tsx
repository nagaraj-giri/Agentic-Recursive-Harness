import React, { useEffect, useMemo, useState } from 'react';
import { api } from './api';

type PieceItem = {
  name: string;
  displayName: string;
  description: string;
  logoUrl?: string;
  categories?: string[];
  actions?: number;
  triggers?: number;
  authType?: string;
};

type ApStatus = {
  base_url: string;
  mcp_url: string;
  reachable: boolean;
  oauth_ready: boolean;
  oauth?: { connected?: boolean; has_refresh?: boolean; resource?: string };
  mcp_server?: { connected?: boolean; tools?: string[]; skills?: string[]; error?: string } | null;
};

export type PluginBundle = {
  id: string;
  name: string;
  tagline: string;
  category: string;
  connectors: string[];
  skills: string[];
  toolCount: number;
  accent: string;
};

const STORAGE_KEY = 'musaid_activepieces_url';
const INSTALLED_BUNDLES_KEY = 'musaid_installed_plugin_bundles';
const LOGS_STORAGE_KEY = 'musaid_plugin_activity_logs';

export type PluginLogEntry = {
  id: string;
  ts: number;
  target: string;
  kind: 'plugin' | 'connector' | 'oauth' | 'mcp';
  action: string;
  status: 'ok' | 'error' | 'info';
  detail?: string;
};

function readLocalLogs(): PluginLogEntry[] {
  try {
    const raw = JSON.parse(localStorage.getItem(LOGS_STORAGE_KEY) || '[]');
    return Array.isArray(raw) ? raw : [];
  } catch {
    return [];
  }
}

export function appendPluginLog(entry: Omit<PluginLogEntry, 'id' | 'ts'>) {
  const next: PluginLogEntry = {
    id: 'pl-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 6),
    ts: Date.now(),
    ...entry,
  };
  const updated = [next, ...readLocalLogs()].slice(0, 200);
  localStorage.setItem(LOGS_STORAGE_KEY, JSON.stringify(updated));
  window.dispatchEvent(new CustomEvent('musaid:plugin-logs'));
  return next;
}

function fmtLogTime(ts: number): string {
  if (!ts) return '';
  return new Date(ts).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

function useEntityLogs(matchTerms: string[]) {
  const [logs, setLogs] = useState<PluginLogEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const key = matchTerms.map((t) => t.toLowerCase()).join('|');

  const load = async () => {
    setLoading(true);
    const terms = matchTerms.map((t) => t.toLowerCase()).filter(Boolean);
    const local = readLocalLogs().filter((l) => {
      if (!terms.length) return true;
      const hay = `${l.target} ${l.action} ${l.detail || ''}`.toLowerCase();
      return terms.some((t) => hay.includes(t));
    });

    let backend: PluginLogEntry[] = [];
    try {
      const raw = await api.audit(80);
      const rows = Array.isArray(raw) ? raw : Array.isArray(raw?.entries) ? raw.entries : [];
      backend = rows
        .map((r: any, idx: number): PluginLogEntry => {
          const ts = Number(r.ts || r.timestamp || r.created_at || Date.now());
          const target = String(r.target || r.subject || r.actor || 'gateway');
          const action = String(r.action || r.event || 'audit');
          const detail = typeof r.detail === 'string' ? r.detail : r.detail ? JSON.stringify(r.detail) : '';
          return {
            id: String(r.id || `aud-${idx}-${ts}`),
            ts,
            target,
            kind: 'mcp',
            action,
            status: action.toLowerCase().includes('err') || action.toLowerCase().includes('fail') ? 'error' : 'info',
            detail,
          };
        })
        .filter((l: PluginLogEntry) => {
          if (!terms.length) return true;
          const hay = `${l.target} ${l.action} ${l.detail || ''}`.toLowerCase();
          return terms.some((t) => hay.includes(t));
        });
    } catch {
      // ignore if audit endpoint is unavailable
    }

    const merged = [...local, ...backend]
      .sort((a, b) => b.ts - a.ts)
      .slice(0, 30);
    setLogs(merged);
    setLoading(false);
  };

  useEffect(() => {
    load();
    const onEvt = () => load();
    window.addEventListener('musaid:plugin-logs', onEvt);
    return () => window.removeEventListener('musaid:plugin-logs', onEvt);
  }, [key]);

  return { logs, loading, reload: load };
}

function EntityLogsBox({ title, matchTerms }: { title: string; matchTerms: string[] }) {
  const { logs, loading, reload } = useEntityLogs(matchTerms);
  return (
    <div className="rounded-xl bg-[#f8f8fc] border border-[#e6e7f0] p-3 space-y-2">
      <div className="flex items-center justify-between">
        <span className="text-[10px] font-semibold uppercase tracking-wider text-slate-500">
          {title} ({logs.length})
        </span>
        <button
          type="button"
          onClick={reload}
          disabled={loading}
          className="text-[10px] font-medium text-[#6d57ff] hover:underline cursor-pointer"
        >
          {loading ? 'Refreshing…' : 'Refresh'}
        </button>
      </div>
      {logs.length === 0 ? (
        <p className="text-[11px] text-slate-400 italic py-1">No activity logs recorded yet.</p>
      ) : (
        <div className="max-h-36 overflow-y-auto space-y-1.5 pr-0.5">
          {logs.map((l) => (
            <div key={l.id} className="rounded-lg bg-white border border-[#eef0f6] px-2.5 py-1.5 text-[11px] space-y-0.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 min-w-0">
                  <span
                    className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                      l.status === 'ok' ? 'bg-emerald-500' : l.status === 'error' ? 'bg-rose-500' : 'bg-[#6d57ff]'
                    }`}
                  />
                  <span className="font-semibold text-slate-800 truncate">{l.action}</span>
                </div>
                <span className="text-[10px] text-slate-400 tabular-nums shrink-0">{fmtLogTime(l.ts)}</span>
              </div>
              {l.detail && <p className="text-[10px] text-slate-500 line-clamp-2 break-words">{l.detail}</p>}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export const PLUGIN_BUNDLES: PluginBundle[] = [
  {
    id: 'google-workspace',
    name: 'Google Workspace',
    tagline: 'Read, draft, and organize Gmail, Drive files, and Sheets with preset coworking skills.',
    category: 'Productivity',
    connectors: ['Gmail', 'Google Drive', 'Google Sheets'],
    skills: ['Inbox Triage', 'Doc Summarizer', 'Sheet Sync'],
    toolCount: 42,
    accent: '#635BFF',
  },
  {
    id: 'engineering-github',
    name: 'Engineering & DevOps',
    tagline: 'Triage issues, review PRs, and track sprint tickets across GitHub, Linear, and Jira.',
    category: 'Developer Tools',
    connectors: ['GitHub', 'Linear', 'Jira Cloud'],
    skills: ['PR Reviewer', 'Issue Triage', 'Release Notes'],
    toolCount: 45,
    accent: '#8B5CF6',
  },
  {
    id: 'team-comms',
    name: 'Team Communication',
    tagline: 'Summarize channels, draft updates, and route approvals across Slack and Gmail.',
    category: 'Communication',
    connectors: ['Slack', 'Gmail'],
    skills: ['Daily Standup Digest', 'Channel Recap', 'Approval Router'],
    toolCount: 34,
    accent: '#EC4899',
  },
  {
    id: 'project-ops',
    name: 'Project & Knowledge Ops',
    tagline: 'Keep ClickUp tasks, Notion docs, and Airtable bases synchronized with your Spaces.',
    category: 'Productivity',
    connectors: ['ClickUp', 'Notion', 'Airtable'],
    skills: ['Task Breakdown', 'Meeting Notes to Tasks', 'Wiki Updater'],
    toolCount: 38,
    accent: '#F59E0B',
  },
  {
    id: 'crm-revenue',
    name: 'CRM & Revenue',
    tagline: 'Track deals, customer health, and invoices across HubSpot and Stripe.',
    category: 'Sales & CRM',
    connectors: ['HubSpot', 'Stripe'],
    skills: ['Deal Brief', 'Invoice Lookup', 'Pipeline Digest'],
    toolCount: 38,
    accent: '#10B981',
  },
];

function cleanCategory(cat: string): string {
  return cat
    .replace(/_/g, ' ')
    .toLowerCase()
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

function useActivepiecesEngine(onMcpUpdated?: () => void) {
  const [baseUrl, setBaseUrl] = useState<string>(
    () => localStorage.getItem(STORAGE_KEY) || 'http://localhost:8080',
  );
  const [status, setStatus] = useState<ApStatus | null>(null);
  const [pieces, setPieces] = useState<PieceItem[]>([]);
  const [piecesLive, setPiecesLive] = useState(false);
  const [loading, setLoading] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = async (urlOverride?: string) => {
    const target = (urlOverride ?? baseUrl).trim() || 'http://localhost:8080';
    localStorage.setItem(STORAGE_KEY, target);
    setLoading(true);
    setError(null);
    try {
      const [st, pc] = await Promise.all([
        api.activepiecesStatus(target),
        api.activepiecesPieces(target),
      ]);
      setStatus(st);
      setPieces(pc?.pieces || []);
      setPiecesLive(Boolean(pc?.live));
    } catch (e: any) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    refresh();
  }, []);

  const connectOAuth = async (sourceName = 'Workspace') => {
    const target = baseUrl.trim() || 'http://localhost:8080';
    setConnecting(true);
    setError(null);
    appendPluginLog({ target: sourceName, kind: 'oauth', action: 'OAuth started', status: 'info', detail: `Authorizing against ${target}` });
    try {
      await api.activepiecesOauthConnect(target);
      await refresh(target);
      onMcpUpdated?.();
      appendPluginLog({ target: sourceName, kind: 'oauth', action: 'OAuth connected', status: 'ok', detail: `Connected MCP gateway at ${target}/mcp` });
      return true;
    } catch (e: any) {
      const msg = String(e);
      setError(msg);
      appendPluginLog({ target: sourceName, kind: 'oauth', action: 'OAuth failed', status: 'error', detail: msg });
      return false;
    } finally {
      setConnecting(false);
    }
  };

  const disconnect = async () => {
    setConnecting(true);
    setError(null);
    try {
      await api.activepiecesDisconnect();
      await refresh();
      onMcpUpdated?.();
      appendPluginLog({ target: 'Activepieces', kind: 'oauth', action: 'Disconnected', status: 'info', detail: 'Revoked OAuth token and removed MCP server' });
    } catch (e: any) {
      setError(String(e));
    } finally {
      setConnecting(false);
    }
  };

  const openConnectionsOAuth = (connectorName?: string) => {
    const base = (baseUrl.trim() || 'http://localhost:8080').replace(/\/+$/, '');
    if (connectorName) {
      appendPluginLog({ target: connectorName, kind: 'connector', action: 'Opened OAuth screen', status: 'info', detail: `${base}/connections` });
    }
    api.openExternal(`${base}/connections`).catch(() => {});
  };

  const isConnected = Boolean(status?.oauth?.connected && status?.mcp_server?.connected);

  return {
    baseUrl,
    setBaseUrl,
    status,
    pieces,
    piecesLive,
    loading,
    connecting,
    error,
    isConnected,
    refresh,
    connectOAuth,
    disconnect,
    openConnectionsOAuth,
  };
}

/** TAB 1: PLUGINS (Combo of Connectors + Preset Skills + Tools) */
export function PluginsBundlesView({ onMcpUpdated }: { onMcpUpdated?: () => void }) {
  const engine = useActivepiecesEngine(onMcpUpdated);
  const [search, setSearch] = useState('');
  const [installedIds, setInstalledIds] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(INSTALLED_BUNDLES_KEY) || '[]');
    } catch {
      return [];
    }
  });
  const [activeBundle, setActiveBundle] = useState<PluginBundle | null>(null);

  const toggleInstall = (id: string, name?: string) => {
    setInstalledIds((prev) => {
      const removing = prev.includes(id);
      const next = removing ? prev.filter((x) => x !== id) : [...prev, id];
      localStorage.setItem(INSTALLED_BUNDLES_KEY, JSON.stringify(next));
      appendPluginLog({
        target: name || id,
        kind: 'plugin',
        action: removing ? 'Plugin removed' : 'Plugin added',
        status: removing ? 'info' : 'ok',
        detail: removing ? `Removed ${name || id} bundle` : `Added ${name || id} bundle to workspace`,
      });
      return next;
    });
  };

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return PLUGIN_BUNDLES;
    return PLUGIN_BUNDLES.filter(
      (b) =>
        b.name.toLowerCase().includes(q) ||
        b.tagline.toLowerCase().includes(q) ||
        b.connectors.some((c) => c.toLowerCase().includes(q)) ||
        b.skills.some((s) => s.toLowerCase().includes(q)),
    );
  }, [search]);

  return (
    <div className="space-y-5">
      <div className="flex items-center gap-2 bg-white/95 border border-[#e6e7f0] rounded-2xl px-3.5 py-2 shadow-2xs focus-within:border-[#6d57ff] transition">
        <svg viewBox="0 0 24 24" className="w-4 h-4 text-slate-400 shrink-0" fill="none" stroke="currentColor" strokeWidth="2">
          <circle cx="11" cy="11" r="8" />
          <path d="m21 21-4.3-4.3" />
        </svg>
        <input
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder="Search plugins, included connectors, or preset skills…"
          className="flex-1 bg-transparent text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none"
        />
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3.5">
        {filtered.map((bundle) => {
          const added = installedIds.includes(bundle.id);
          return (
            <div
              key={bundle.id}
              onClick={() => setActiveBundle(bundle)}
              className="bg-white/95 rounded-2xl border border-[#e6e7f0] hover:border-[#6d57ff]/50 p-4 shadow-2xs hover:shadow-sm transition cursor-pointer flex flex-col justify-between gap-3.5 group"
            >
              <div className="space-y-2.5">
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span
                      className="w-9 h-9 rounded-xl flex items-center justify-center text-xs font-bold text-white shrink-0 shadow-2xs"
                      style={{ background: bundle.accent }}
                    >
                      {bundle.name.slice(0, 2).toUpperCase()}
                    </span>
                    <div className="min-w-0">
                      <h3 className="text-xs font-semibold text-slate-900 group-hover:text-[#6d57ff] truncate">
                        {bundle.name}
                      </h3>
                      <span className="text-[10px] text-slate-400">
                        {bundle.category} · {bundle.toolCount} tools
                      </span>
                    </div>
                  </div>
                  <span
                    className={`px-2.5 py-1 rounded-full text-[11px] font-semibold border shrink-0 transition ${
                      added
                        ? 'bg-emerald-50 text-emerald-700 border-emerald-200'
                        : 'bg-[#f6f6fb] group-hover:bg-[#6d57ff] text-slate-700 group-hover:text-white border-[#e6e7f0] group-hover:border-transparent'
                    }`}
                  >
                    {added ? 'Added' : 'Add'}
                  </span>
                </div>
                <p className="text-[11px] text-slate-500 leading-relaxed line-clamp-2">{bundle.tagline}</p>
              </div>

              <div className="space-y-1.5 pt-2 border-t border-[#eef0f6]">
                <div className="flex flex-wrap gap-1">
                  {bundle.connectors.map((c) => (
                    <span key={c} className="text-[10px] font-medium px-2 py-0.5 rounded-full bg-[#f6f6fb] border border-[#e6e7f0] text-slate-600">
                      {c}
                    </span>
                  ))}
                </div>
                <div className="flex flex-wrap gap-1">
                  {bundle.skills.map((s) => (
                    <span key={s} className="text-[10px] font-medium px-2 py-0.5 rounded-full bg-indigo-50/70 text-[#6d57ff]">
                      ✦ {s}
                    </span>
                  ))}
                </div>
              </div>
            </div>
          );
        })}
      </div>

      {activeBundle && (
        <div
          onClick={() => setActiveBundle(null)}
          className="fixed inset-0 z-50 bg-slate-900/30 backdrop-blur-[2px] flex items-center justify-center p-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-md bg-white rounded-2xl border border-[#e6e7f0] shadow-2xl p-5 space-y-4"
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <h3 className="text-sm font-semibold text-slate-900">{activeBundle.name}</h3>
                <p className="text-xs text-slate-500 mt-0.5">{activeBundle.tagline}</p>
              </div>
              <button type="button" onClick={() => setActiveBundle(null)} className="text-slate-400 hover:text-slate-700 text-sm cursor-pointer">
                ✕
              </button>
            </div>

            <div className="rounded-xl bg-[#f8f8fc] border border-[#e6e7f0] p-3 space-y-2 text-xs">
              <div>
                <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-400 mb-1">Included Connectors</div>
                <div className="flex flex-wrap gap-1.5">
                  {activeBundle.connectors.map((c) => (
                    <span key={c} className="px-2 py-0.5 rounded-full bg-white border border-[#e6e7f0] text-slate-700 font-medium text-[11px]">{c}</span>
                  ))}
                </div>
              </div>
              <div>
                <div className="text-[10px] font-semibold uppercase tracking-wider text-slate-400 mb-1">Preset Skills</div>
                <div className="flex flex-wrap gap-1.5">
                  {activeBundle.skills.map((s) => (
                    <span key={s} className="px-2 py-0.5 rounded-full bg-indigo-50 text-[#6d57ff] font-medium text-[11px]">✦ {s}</span>
                  ))}
                </div>
              </div>
            </div>

            {engine.error && (
              <div className="rounded-xl bg-rose-50 border border-rose-200 px-3 py-2 text-xs text-rose-700">
                {engine.error}
              </div>
            )}

            <EntityLogsBox
              title={`Logs · ${activeBundle.name}`}
              matchTerms={[activeBundle.name, activeBundle.id, ...activeBundle.connectors]}
            />

            <div className="flex flex-wrap justify-end gap-2">
              <button
                type="button"
                onClick={() => {
                  toggleInstall(activeBundle.id, activeBundle.name);
                  setActiveBundle(null);
                }}
                className="px-3.5 py-1.5 rounded-xl bg-white border border-[#e6e7f0] hover:border-[#6d57ff] text-xs font-semibold text-slate-700 cursor-pointer"
              >
                {installedIds.includes(activeBundle.id) ? 'Remove Plugin' : 'Add Plugin'}
              </button>
              <button
                type="button"
                onClick={async () => {
                  if (!installedIds.includes(activeBundle.id)) toggleInstall(activeBundle.id, activeBundle.name);
                  if (!engine.isConnected) {
                    const ok = await engine.connectOAuth(activeBundle.name);
                    if (ok) engine.openConnectionsOAuth(activeBundle.name);
                  } else {
                    engine.openConnectionsOAuth(activeBundle.name);
                  }
                }}
                disabled={engine.connecting}
                className="px-3.5 py-1.5 rounded-xl m-brand-btn text-xs font-semibold cursor-pointer disabled:opacity-60"
              >
                {engine.connecting ? 'Opening OAuth…' : 'Authorize Connectors (OAuth) ↗'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

/** TAB 2: CONNECTORS (Clean Antigravity-style shelves — click any connector to OAuth) */
export function ConnectorsCatalogView({ onMcpUpdated }: { onMcpUpdated?: () => void }) {
  const engine = useActivepiecesEngine(onMcpUpdated);
  const [search, setSearch] = useState('');
  const [activeCategory, setActiveCategory] = useState('ALL');
  const [selectedPiece, setSelectedPiece] = useState<PieceItem | null>(null);

  const categories = useMemo(() => {
    const set = new Set<string>();
    for (const p of engine.pieces) {
      for (const c of p.categories || []) set.add(c);
    }
    return ['ALL', ...Array.from(set).slice(0, 7)];
  }, [engine.pieces]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return engine.pieces.filter((p) => {
      if (activeCategory !== 'ALL' && !(p.categories || []).includes(activeCategory)) return false;
      if (!q) return true;
      return (
        p.displayName.toLowerCase().includes(q) ||
        p.name.toLowerCase().includes(q) ||
        (p.description || '').toLowerCase().includes(q)
      );
    });
  }, [engine.pieces, search, activeCategory]);

  const shelves = useMemo(() => {
    if (search.trim() || activeCategory !== 'ALL') {
      return [
        {
          id: 'results',
          title: activeCategory === 'ALL' ? `Matching Connectors (${filtered.length})` : cleanCategory(activeCategory),
          items: filtered.slice(0, 36),
        },
      ];
    }
    const groups = new Map<string, PieceItem[]>();
    for (const p of filtered) {
      const primary = (p.categories && p.categories[0]) || 'OTHER';
      if (!groups.has(primary)) groups.set(primary, []);
      const arr = groups.get(primary)!;
      if (arr.length < 6) arr.push(p);
    }
    return Array.from(groups.entries()).map(([id, items]) => ({
      id,
      title: cleanCategory(id),
      items,
    }));
  }, [filtered, search, activeCategory]);

  return (
    <div className="space-y-5">
      <div className="space-y-2.5">
        <div className="flex items-center gap-2 bg-white/95 border border-[#e6e7f0] rounded-2xl px-3.5 py-2 shadow-2xs focus-within:border-[#6d57ff] transition">
          <svg viewBox="0 0 24 24" className="w-4 h-4 text-slate-400 shrink-0" fill="none" stroke="currentColor" strokeWidth="2">
            <circle cx="11" cy="11" r="8" />
            <path d="m21 21-4.3-4.3" />
          </svg>
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search connectors (Gmail, Slack, GitHub, ClickUp, HubSpot…)"
            className="flex-1 bg-transparent text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none"
          />
        </div>

        <div className="flex flex-wrap gap-1.5">
          {categories.map((cat) => (
            <button
              key={cat}
              type="button"
              onClick={() => setActiveCategory(cat)}
              className={`px-2.5 py-1 rounded-full text-[11px] font-medium border cursor-pointer transition ${
                activeCategory === cat
                  ? 'm-active-tint border-[#6d57ff]/30 text-[#6d57ff]'
                  : 'bg-white border-[#e6e7f0] text-slate-600 hover:border-slate-300'
              }`}
            >
              {cat === 'ALL' ? 'All' : cleanCategory(cat)}
            </button>
          ))}
        </div>
      </div>

      <div className="space-y-6">
        {shelves.map((shelf) => (
          <section key={shelf.id} className="space-y-2.5">
            <div className="flex items-center justify-between px-0.5">
              <h2 className="text-sm font-semibold text-slate-900 tracking-tight">{shelf.title}</h2>
              {activeCategory === 'ALL' && !search.trim() && (
                <button
                  type="button"
                  onClick={() => setActiveCategory(shelf.id)}
                  className="text-[11px] font-medium text-[#6d57ff] hover:underline cursor-pointer"
                >
                  See all →
                </button>
              )}
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
              {shelf.items.map((piece) => (
                <div
                  key={piece.name}
                  onClick={() => setSelectedPiece(piece)}
                  className="bg-white/95 rounded-2xl border border-[#e6e7f0] hover:border-[#6d57ff]/50 p-4 shadow-2xs hover:shadow-sm transition cursor-pointer flex flex-col justify-between gap-3 group"
                >
                  <div className="flex items-start justify-between gap-2.5">
                    <div className="flex items-center gap-2.5 min-w-0">
                      {piece.logoUrl ? (
                        <img src={piece.logoUrl} alt="" className="w-8 h-8 rounded-xl object-contain bg-[#f8f8fc] p-1 border border-[#eef0f6] shrink-0" />
                      ) : (
                        <span className="w-8 h-8 rounded-xl bg-[#f6f6fb] border border-[#e6e7f0] flex items-center justify-center text-xs font-bold text-[#6d57ff] shrink-0">
                          {piece.displayName.slice(0, 2).toUpperCase()}
                        </span>
                      )}
                      <div className="min-w-0">
                        <div className="text-xs font-semibold text-slate-900 group-hover:text-[#6d57ff] truncate">
                          {piece.displayName}
                        </div>
                        <div className="text-[10px] text-slate-400">
                          {piece.actions || 0} actions · {piece.triggers || 0} triggers
                        </div>
                      </div>
                    </div>
                    <span className="px-2.5 py-1 rounded-full text-[11px] font-semibold bg-[#f6f6fb] group-hover:bg-[#6d57ff] text-slate-700 group-hover:text-white border border-[#e6e7f0] group-hover:border-transparent transition shrink-0">
                      Connect
                    </span>
                  </div>
                  <p className="text-[11px] text-slate-500 line-clamp-2 leading-relaxed">
                    {piece.description || 'Connect to your workspace via OAuth'}
                  </p>
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>

      {selectedPiece && (
        <div
          onClick={() => setSelectedPiece(null)}
          className="fixed inset-0 z-50 bg-slate-900/30 backdrop-blur-[2px] flex items-center justify-center p-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-md bg-white rounded-2xl border border-[#e6e7f0] shadow-2xl p-5 space-y-4"
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <h3 className="text-sm font-semibold text-slate-900">Connect {selectedPiece.displayName}</h3>
                <p className="text-xs text-slate-500 mt-0.5">{selectedPiece.description}</p>
              </div>
              <button type="button" onClick={() => setSelectedPiece(null)} className="text-slate-400 hover:text-slate-700 text-sm cursor-pointer">
                ✕
              </button>
            </div>

            {engine.error && (
              <div className="rounded-xl bg-rose-50 border border-rose-200 px-3 py-2 text-xs text-rose-700">
                {engine.error}
              </div>
            )}

            <EntityLogsBox
              title={`Logs · ${selectedPiece.displayName}`}
              matchTerms={[selectedPiece.displayName, selectedPiece.name]}
            />

            <div className="flex flex-wrap justify-end gap-2">
              <button
                type="button"
                onClick={() => setSelectedPiece(null)}
                className="px-3 py-1.5 rounded-xl border border-[#e6e7f0] text-xs font-medium text-slate-600 cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={async () => {
                  if (!engine.isConnected) {
                    const ok = await engine.connectOAuth(selectedPiece.displayName);
                    if (ok) engine.openConnectionsOAuth(selectedPiece.displayName);
                  } else {
                    engine.openConnectionsOAuth(selectedPiece.displayName);
                    setSelectedPiece(null);
                  }
                }}
                disabled={engine.connecting}
                className="px-3.5 py-1.5 rounded-xl m-brand-btn text-xs font-semibold cursor-pointer disabled:opacity-60"
              >
                {engine.connecting ? 'Redirecting to OAuth…' : `Connect ${selectedPiece.displayName} (OAuth) ↗`}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

/** Tucked inside Advanced (MCP) tab for local/self-hosted engine configuration */
export function LocalEngineAdvancedCard({ onMcpUpdated }: { onMcpUpdated?: () => void }) {
  const engine = useActivepiecesEngine(onMcpUpdated);

  return (
    <div className="bg-white/95 rounded-2xl border border-[#e6e7f0] p-4 shadow-2xs space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-2">
            <span className="text-xs font-bold text-slate-900">Local Connector Engine (Activepieces MCP)</span>
            <span
              className={`text-[10px] font-semibold px-2 py-0.5 rounded-full ${
                engine.isConnected
                  ? 'bg-emerald-50 text-emerald-700'
                  : engine.status?.reachable
                  ? 'bg-amber-50 text-amber-700'
                  : 'bg-slate-100 text-slate-500'
              }`}
            >
              {engine.isConnected ? 'Connected' : engine.status?.reachable ? 'Reachable (OAuth Needed)' : 'Offline'}
            </span>
          </div>
          <p className="text-[11px] text-slate-500 mt-0.5">
            Powers 1-click OAuth connectors in the Plugins &amp; Connectors tabs via local self-hosted Activepieces.
          </p>
        </div>
        <div className="flex items-center gap-1.5">
          {engine.isConnected ? (
            <button
              type="button"
              onClick={engine.disconnect}
              disabled={engine.connecting}
              className="px-2.5 py-1 rounded-xl border border-rose-200 text-rose-600 hover:bg-rose-50 text-[11px] font-semibold cursor-pointer"
            >
              Disconnect
            </button>
          ) : (
            <button
              type="button"
              onClick={() => engine.connectOAuth('Activepieces')}
              disabled={engine.connecting}
              className="px-3 py-1 rounded-xl m-brand-btn text-[11px] font-semibold cursor-pointer"
            >
              {engine.connecting ? 'Authorizing…' : 'Authorize Local Engine'}
            </button>
          )}
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <input
          value={engine.baseUrl}
          onChange={(e) => engine.setBaseUrl(e.target.value)}
          placeholder="http://localhost:8080"
          className="flex-1 min-w-[200px] bg-white border border-[#e6e7f0] rounded-xl px-3 py-1.5 text-xs font-mono text-slate-800 focus:outline-none focus:border-[#6d57ff]"
        />
        <button
          type="button"
          onClick={() => engine.refresh()}
          disabled={engine.loading}
          className="px-3 py-1.5 rounded-xl bg-indigo-50 text-[#6d57ff] text-xs font-semibold cursor-pointer"
        >
          {engine.loading ? 'Checking…' : 'Check'}
        </button>
      </div>

      {engine.error && (
        <div className="rounded-xl bg-rose-50 border border-rose-200 px-3 py-2 text-xs text-rose-700">
          {engine.error}
        </div>
      )}

      <pre className="bg-slate-900 text-slate-100 rounded-xl p-2.5 text-[11px] overflow-x-auto select-all">
{`docker run -d --name activepieces -p 8080:80 -v ~/.activepieces:/root/.activepieces -e AP_DB_TYPE=PGLITE -e AP_REDIS_TYPE=MEMORY -e AP_FRONTEND_URL=http://localhost:8080 -e AP_EXECUTION_MODE=UNSANDBOXED activepieces/activepieces:latest`}
      </pre>

      <EntityLogsBox title="All Plugin & Connector Logs" matchTerms={[]} />
    </div>
  );
}
