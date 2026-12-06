// Settings → Providers: connect each AI provider with an API key or by signing in, then pull its live model list.
// @ts-nocheck
import React, { useEffect, useMemo, useState } from 'react';
import { api, inv } from './api';

export const CATALOG = [
  { id: 'anthropic', name: 'Anthropic', preset: 'anthropic', keyUrl: 'https://console.anthropic.com/settings/keys', app: 'claude-code', appName: 'Claude Code', appNote: 'Use your Claude Pro or Max plan' },
  { id: 'openai', name: 'OpenAI', preset: 'openai', keyUrl: 'https://platform.openai.com/api-keys', app: 'codex', appName: 'Codex', appNote: 'Use your ChatGPT plan' },
  { id: 'gemini', name: 'Google Gemini / Antigravity', preset: 'gemini', keyUrl: 'https://aistudio.google.com/apikey', app: 'antigravity', appName: 'Antigravity (agy)', appNote: 'Use your Google Antigravity account' },
  { id: 'kimi', name: 'Kimi (Moonshot)', preset: 'kimi', keyUrl: 'https://platform.moonshot.ai/console/api-keys', app: 'kimi', appName: 'Kimi CLI', appNote: 'Use your Kimi account' },
  { id: 'deepseek', name: 'DeepSeek', preset: 'deepseek', keyUrl: 'https://platform.deepseek.com/api_keys' },
  { id: 'zai', name: 'Z.ai (GLM)', preset: 'zai', keyUrl: 'https://z.ai/manage-apikey/apikey-list', plans: [{ preset: 'zai', label: 'Pay as you go' }, { preset: 'zai-coding', label: 'GLM Coding Plan' }] },
  { id: 'openrouter', name: 'OpenRouter', preset: 'openrouter', keyUrl: 'https://openrouter.ai/settings/keys', oauth: true },
  { id: 'nvidia', name: 'NVIDIA', preset: 'nvidia', keyUrl: 'https://build.nvidia.com/settings/api-keys' },
  { id: 'ollama', name: 'Ollama (local)', preset: 'ollama', local: true },
];
export const APP_NAMES = { antigravity: 'Antigravity', 'claude-code': 'Claude Code', codex: 'Codex', 'gemini-cli': 'Gemini CLI', kimi: 'Kimi CLI', 'qwen-code': 'Qwen Code' };
export const providerLabel = (id) => {
  if (id?.startsWith('cli:')) return APP_NAMES[id.slice(4)] || id.slice(4);
  return CATALOG.find((c) => c.id === id)?.name || id;
};

const Chip = ({ ok, children }) => (
  <span className={`text-[10px] font-semibold px-2 py-0.5 rounded-full ${ok ? 'bg-emerald-50 text-emerald-700 border border-emerald-200' : 'bg-slate-100 text-slate-500 border border-slate-200'}`}>{children}</span>
);
const btn = 'text-xs font-semibold px-3 py-1.5 rounded-lg border transition disabled:opacity-50';
const primary = `${btn} bg-[#635BFF] text-white border-[#635BFF] hover:opacity-95`;
const ghost = `${btn} bg-white text-slate-700 border-indigo-100 hover:border-indigo-300`;

function Models({ id, defaultModel, onDefault }) {
  const [state, setState] = useState({ loading: true, list: [], error: '' });
  const [q, setQ] = useState('');
  const load = () => {
    setState((s) => ({ ...s, loading: true, error: '' }));
    api.models(id).then((list) => setState({ loading: false, list: list || [], error: '' }))
      .catch((e) => setState({ loading: false, list: [], error: String(e) }));
  };
  useEffect(load, [id]);
  const shown = state.list.filter((m) => !q || (m.id + ' ' + (m.name || '')).toLowerCase().includes(q.toLowerCase()));
  return (
    <div className="mt-3 border-t border-indigo-50 pt-3">
      <div className="flex items-center justify-between gap-2 mb-2">
        <p className="text-xs font-bold text-slate-800">Models {state.loading ? '' : <span className="font-semibold text-slate-400">{state.list.length}</span>}</p>
        <div className="flex items-center gap-2">
          {state.list.length > 8 && <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Filter models" aria-label="Filter models" className="text-xs border border-indigo-100 rounded-lg px-2 py-1 w-40 focus:outline-none focus:ring-2 focus:ring-[#635BFF]/40 select-text" />}
          <button onClick={load} className={ghost} disabled={state.loading}>{state.loading ? 'Pulling…' : 'Refresh'}</button>
        </div>
      </div>
      {state.error && <p className="text-xs text-rose-600 break-words">{state.error}</p>}
      {!state.loading && !state.error && !state.list.length && <p className="text-xs text-slate-400">No models returned.</p>}
      <div className="max-h-56 overflow-y-auto grid grid-cols-1 sm:grid-cols-2 gap-1">
        {shown.slice(0, 400).map((m) => (
          <label key={m.id} className={`flex items-center gap-2 px-2 py-1 rounded-lg text-xs cursor-pointer ${defaultModel === m.id ? 'bg-indigo-50 text-[#635BFF] font-semibold' : 'text-slate-700 hover:bg-slate-50'}`} title={m.name && m.name !== m.id ? m.name : m.id}>
            {onDefault && <input type="radio" name={'def-' + id} checked={defaultModel === m.id} onChange={() => onDefault(m.id)} className="accent-[#635BFF]" />}
            <span className="truncate">{m.id}</span>
          </label>
        ))}
      </div>
      {onDefault && <p className="mt-1.5 text-[10px] text-slate-400">The selected model is this provider's default. You can still pick any model in the chat box.</p>}
    </div>
  );
}

function ProviderCard({ c, connected, isDefault, apps, onChanged, setDefault }) {
  const [open, setOpen] = useState(false);
  const [key, setKey] = useState('');
  const [plan, setPlan] = useState(c.plans ? c.plans[0].preset : c.preset);
  const [busy, setBusy] = useState('');
  const [msg, setMsg] = useState(null);
  const app = c.app ? apps.find((a) => a.tool === c.app) : null;
  const appConnected = c.app && connected.cli;
  const keyConnected = connected.key;
  const status = c.local ? (keyConnected ? 'Running' : '') : keyConnected ? 'API key' : appConnected ? `Signed in · ${c.appName}` : '';
  const run = async (label, fn) => {
    setBusy(label); setMsg(null);
    try { const r = await fn(); if (r) setMsg(r); await onChanged(); }
    catch (e) { setMsg({ error: String(e) }); }
    finally { setBusy(''); }
  };
  const saveKey = () => run('key', async () => {
    if (!key.trim()) return { error: 'Paste a key first.' };
    await api.addProvider({ id: c.id, preset: plan, key: key.trim() });
    setKey('');
    const t = await api.testProvider(c.id);
    return t.ok ? { ok: `Connected. Test reply in ${Math.round(t.seconds * 10) / 10}s.` } : { error: 'Saved, but the test failed: ' + t.error };
  });
  return (
    <div className="bg-white border border-indigo-100 rounded-2xl">
      <button onClick={() => setOpen(!open)} aria-expanded={open} className="w-full flex items-center justify-between gap-3 px-4 py-3 text-left">
        <div className="min-w-0">
          <p className="text-sm font-bold text-slate-900">{c.name}{isDefault && <span className="ml-2 text-[10px] font-semibold text-[#635BFF]">Default</span>}</p>
          <p className="text-[11px] text-slate-400">{c.local ? 'Runs on this PC, no key needed' : c.app ? `API key or sign in with ${c.appName}` : c.oauth ? 'API key or sign in with OpenRouter' : 'API key'}</p>
        </div>
        <Chip ok={!!status}>{status || 'Not connected'}</Chip>
      </button>
      {open && (
        <div className="px-4 pb-4 space-y-3">
          {c.local ? (
            <div className="flex items-center gap-2">
              <button className={primary} disabled={!!busy} onClick={() => run('detect', async () => { await inv('detect_providers'); return null; })}>{busy ? 'Checking…' : 'Detect Ollama'}</button>
              <p className="text-[11px] text-slate-500">Start Ollama, then click Detect. Models come from what you have pulled.</p>
            </div>
          ) : (
            <>
              {(c.app || c.oauth) && (
                <div className="rounded-xl bg-[#FAF9FE] border border-indigo-100 p-3">
                  <p className="text-xs font-bold text-slate-800 mb-1">Sign in</p>
                  {c.oauth ? (
                    <div className="flex items-center gap-2 flex-wrap">
                      <button className={primary} disabled={!!busy} onClick={() => run('oauth', async () => { await inv('openrouter_signin'); return { ok: 'Signed in. Your OpenRouter key is saved in Windows Credential Manager.' }; })}>{busy === 'oauth' ? 'Waiting for OpenRouter…' : 'Sign in with OpenRouter'}</button>
                      <p className="text-[11px] text-slate-500">Opens OpenRouter in your browser; approve, then come back.</p>
                    </div>
                  ) : app && !app.installed ? (
                    <div className="flex items-center gap-2 flex-wrap">
                      <button className={ghost} disabled={!!busy} onClick={() => run('install', async () => { await inv('signin_app', { tool: c.app, install: true }); return { ok: `Installing ${c.appName} in a new window. When it finishes, click Check.` }; })}>Install {c.appName}</button>
                      <button className={ghost} disabled={!!busy} onClick={() => run('check', async () => { await inv('detect_providers'); return null; })}>Check</button>
                      <p className="text-[11px] text-slate-500 w-full">{c.appNote}. Needs {c.appName} on this PC.</p>
                    </div>
                  ) : (
                    <div className="flex items-center gap-2 flex-wrap">
                      <button className={primary} disabled={!!busy} onClick={() => run('signin', async () => { await inv('signin_app', { tool: c.app }); return { ok: `${c.appName} opened in a new window. Finish signing in there, then click Check.` }; })}>Sign in with {c.appName}</button>
                      <button className={ghost} disabled={!!busy} onClick={() => run('check', async () => { await inv('detect_providers'); const t = await api.testProvider('cli:' + c.app); return t.ok ? { ok: `${c.appName} works (${Math.round(t.seconds)}s).` } : { error: `${c.appName} is not signed in yet: ${t.error}` }; })}>{busy === 'check' ? 'Checking…' : 'Check'}</button>
                      <p className="text-[11px] text-slate-500 w-full">{c.appNote}. ARH never sees your password.</p>
                    </div>
                  )}
                </div>
              )}
              <div>
                <p className="text-xs font-bold text-slate-800 mb-1">API key</p>
                {c.plans && (
                  <div className="flex gap-1.5 mb-2" role="radiogroup" aria-label="Plan">
                    {c.plans.map((p) => <button key={p.preset} role="radio" aria-checked={plan === p.preset} onClick={() => setPlan(p.preset)} className={`text-[11px] font-semibold px-2.5 py-1 rounded-full border ${plan === p.preset ? 'border-[#635BFF] text-[#635BFF] bg-indigo-50' : 'border-indigo-100 text-slate-600'}`}>{p.label}</button>)}
                  </div>
                )}
                <div className="flex items-center gap-2">
                  <input type="password" value={key} onChange={(e) => setKey(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && saveKey()} autoComplete="off" spellCheck={false}
                    placeholder={keyConnected ? 'Key saved · paste a new one to replace it' : 'Paste your API key'} aria-label={`${c.name} API key`}
                    className="flex-1 text-xs border border-indigo-100 rounded-lg px-3 py-2 focus:outline-none focus:ring-2 focus:ring-[#635BFF]/40 select-text" />
                  <button className={primary} disabled={!!busy || !key.trim()} onClick={saveKey}>{busy === 'key' ? 'Saving…' : 'Save'}</button>
                </div>
                <div className="flex items-center justify-between mt-1">
                  <button onClick={() => inv('open_external', { url: c.keyUrl })} className="text-[11px] font-semibold text-[#635BFF] hover:underline">Get a key ↗</button>
                  <p className="text-[10px] text-slate-400">Stored in Windows Credential Manager, never in plain files.</p>
                </div>
              </div>
            </>
          )}
          {msg?.ok && <p className="text-xs text-emerald-700">{msg.ok}</p>}
          {msg?.error && <p className="text-xs text-rose-600 break-words">{msg.error}</p>}
          {(keyConnected || (c.local && connected.key)) && (
            <div className="flex items-center gap-2">
              {!isDefault && <button className={ghost} onClick={() => setDefault(c.id)}>Make default</button>}
              {keyConnected && !c.local && <button className={`${ghost} text-rose-600`} onClick={() => run('remove', async () => { await api.removeProvider(c.id); return { ok: 'Removed. The key was deleted from Credential Manager.' }; })}>Remove key</button>}
            </div>
          )}
          {(keyConnected || (c.local && connected.key)) && <Models id={c.id} defaultModel={connected.model} onDefault={(m) => run('model', async () => { await api.addProvider({ id: c.id, preset: connected.preset || c.preset, model: m }); return null; })} />}
          {appConnected && <Models id={'cli:' + c.app} />}
        </div>
      )}
    </div>
  );
}

export default function Providers() {
  const [list, setList] = useState([]);
  const [def, setDef] = useState('');
  const [apps, setApps] = useState([]);
  const refresh = async () => {
    const [p, a] = await Promise.all([api.providers().catch(() => ({ providers: [], default: '' })), inv('signin_apps').catch(() => [])]);
    setList(p.providers || []); setDef(p.default || ''); setApps(a || []);
  };
  useEffect(() => { refresh(); }, []);
  const status = (c) => {
    const k = list.find((p) => p.id === c.id);
    const cli = c.app && list.find((p) => p.id === 'cli:' + c.app);
    return { key: !!k, model: k?.default_model, preset: k?.preset, cli: !!cli };
  };
  const setDefault = async (id) => { await api.setDefaultProvider(id); await refresh(); };
  const extra = list.filter((p) => p.id === 'cli:qwen-code');
  return (
    <div className="space-y-3 max-w-3xl">
      <p className="text-xs text-slate-500">Connect providers with your own API key or by signing in. Once connected, ARH pulls every model the provider currently offers.</p>
      {CATALOG.map((c) => <ProviderCard key={c.id} c={c} connected={status(c)} isDefault={def === c.id || (c.app && def === 'cli:' + c.app)} apps={apps} onChanged={refresh} setDefault={setDefault} />)}
      {extra.map((p) => (
        <div key={p.id} className="bg-white border border-indigo-100 rounded-2xl px-4 py-3 flex items-center justify-between">
          <div><p className="text-sm font-bold text-slate-900">{providerLabel(p.id)}</p><p className="text-[11px] text-slate-400">Detected on this PC</p></div>
          <div className="flex items-center gap-2">{def !== p.id && <button className={ghost} onClick={() => setDefault(p.id)}>Make default</button>}<Chip ok>Signed in</Chip></div>
        </div>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ chat model picker (all connected providers, live models)
const cache = new Map();
export function useModelChoice() {
  const [choice, setChoice] = useState(() => { try { return JSON.parse(localStorage.getItem('arh.model') || 'null'); } catch { return null; } });
  useEffect(() => { try { localStorage.setItem('arh.model', JSON.stringify(choice)); } catch {} }, [choice]);
  return [choice, setChoice];
}

export function ModelMenu({ choice, onPick, onClose, placement = 'top' }) {
  const [providers, setProviders] = useState([]);
  const [def, setDef] = useState('');
  const [models, setModels] = useState({});
  const [q, setQ] = useState('');
  useEffect(() => {
    api.providers().then((p) => {
      setProviders(p.providers || []); setDef(p.default || '');
      for (const pr of p.providers || []) {
        if (cache.has(pr.id)) { setModels((m) => ({ ...m, [pr.id]: cache.get(pr.id) })); continue; }
        api.models(pr.id).then((list) => { cache.set(pr.id, list || []); setModels((m) => ({ ...m, [pr.id]: list || [] })); })
          .catch(() => setModels((m) => ({ ...m, [pr.id]: [] })));
      }
    }).catch(() => {});
  }, []);
  const ql = q.toLowerCase();
  const pos = placement === 'bottom' ? 'top-full mt-1.5' : 'bottom-full mb-1.5';
  return (
    <div className={`absolute ${pos} left-0 w-80 max-h-[min(24rem,calc(100vh-220px))] flex flex-col bg-white rounded-xl shadow-lg border border-indigo-100 z-30`}>
      <div className="p-2 border-b border-indigo-50">
        <input autoFocus value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && onClose()} placeholder="Search models" aria-label="Search models"
          className="w-full text-xs border border-indigo-100 rounded-lg px-2.5 py-1.5 focus:outline-none focus:ring-2 focus:ring-[#635BFF]/40 select-text" />
      </div>
      <div className="overflow-y-auto py-1">
        <button type="button" onClick={() => onPick(null)} className={`w-full text-left px-3 py-1.5 text-xs hover:bg-indigo-50 ${!choice ? 'font-bold text-[#635BFF]' : 'text-slate-700'}`}>
          Automatic <span className="text-slate-400 font-normal">· {def ? providerLabel(def) : 'default provider'}</span>
        </button>
        {!providers.length && <p className="px-3 py-2 text-xs text-slate-400">No providers connected. Add one in Settings → Providers.</p>}
        {providers.map((p) => {
          const list = (models[p.id] || []).filter((m) => !ql || m.id.toLowerCase().includes(ql) || providerLabel(p.id).toLowerCase().includes(ql));
          if (ql && !list.length) return null;
          return (
            <div key={p.id}>
              <p className="px-3 pt-2 pb-0.5 text-[10px] font-bold uppercase tracking-wider text-slate-400">{providerLabel(p.id)}{models[p.id] ? ` · ${models[p.id].length}` : ' · loading…'}</p>
              {list.slice(0, 60).map((m) => {
                const on = choice?.provider === p.id && choice?.model === m.id;
                return (
                  <button key={m.id} type="button" onClick={() => onPick({ provider: p.id, model: m.id })} title={m.id}
                    className={`w-full text-left px-3 py-1 text-xs truncate hover:bg-indigo-50 ${on ? 'font-bold text-[#635BFF] bg-indigo-50/60' : 'text-slate-700'}`}>{m.id}</button>
                );
              })}
              {list.length > 60 && <p className="px-3 py-1 text-[10px] text-slate-400">{list.length - 60} more · type to search</p>}
            </div>
          );
        })}
      </div>
    </div>
  );
}
