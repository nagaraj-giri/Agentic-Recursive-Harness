import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from './api';
import type { ChatThread } from './types';

export interface SlashCommandDef {
  id: string;
  cmd: string;
  title: string;
  desc: string;
  tag: string;
  instruction: string;
  allowEmpty?: boolean;
  defaultPrompt?: string;
}

export const SLASH_COMMANDS: SlashCommandDef[] = [
  {
    id: 'plan',
    cmd: '/plan',
    title: 'Plan & Decompose',
    desc: 'Create a step-by-step plan and wait for alignment before editing',
    tag: 'Workflow',
    instruction: '[Mode: Plan — Produce a concise, numbered step-by-step execution plan with files/tools involved and risks before making changes.]',
  },
  {
    id: 'grill-me',
    cmd: '/grill-me',
    title: 'Grill Me',
    desc: 'Interactive interview to resolve ambiguities before building',
    tag: 'Workflow',
    instruction: '[Mode: Grill Me — Interview the user with focused clarifying questions (1 round at a time) to lock down architecture and edge cases before executing.]',
  },
  {
    id: 'goal',
    cmd: '/goal',
    title: 'Goal Mode',
    desc: 'Stay thorough and verify every acceptance criterion until done',
    tag: 'Execution',
    instruction: '[Mode: Goal — Work methodically through every requirement, verify outputs with real tools/tests, and do not stop until complete.]',
  },
  {
    id: 'browser',
    cmd: '/browser',
    title: 'Built-in Browser',
    desc: 'Navigate and extract live web pages via browser.navigate / browser.extract',
    tag: 'Tool',
    instruction: '[Mode: Browser — Use the built-in browser tools (browser.navigate, browser.extract) to inspect the target URL or web app.]',
  },
  {
    id: 'code',
    cmd: '/code',
    title: 'MCP 2.0 Code Mode',
    desc: 'Execute multi-step JS/TS orchestration inside the code.exec sandbox',
    tag: 'Sandbox',
    instruction: '[Mode: Code Mode — Prefer code.exec (in-process JS/TS sandbox) to chain tool calls, filter data, and batch actions cleanly.]',
  },
  {
    id: 'research',
    cmd: '/research',
    title: 'Deep Research',
    desc: 'Enable deep research mode and verify sources carefully',
    tag: 'Toggle',
    instruction: '[Mode: Deep Research]',
  },
  {
    id: 'compact',
    cmd: '/compact',
    title: 'Compact Context',
    desc: 'Summarize this conversation into key decisions, state & next steps',
    tag: 'Context',
    allowEmpty: true,
    defaultPrompt: 'Summarize our conversation so far into concise bullet points: key decisions made, current build/file state, open issues, and immediate next steps.',
    instruction: '[Mode: Compact — Produce a crisp structured handoff summary of decisions, modified files, test results, and next steps.]',
  },
  {
    id: 'schedule',
    cmd: '/schedule',
    title: 'Schedule Task',
    desc: 'Create a recurring cron rule (every N / daily / weekdays) or open Scheduled',
    tag: 'Proactive',
    instruction: '[Mode: Schedule — Help set up or run a recurring Space schedule (every N, daily HH:MM, or weekdays HH:MM) and verify the configuration.]',
  },
];

export interface MentionAttachment {
  id: string;
  kind: 'file' | 'folder' | 'chat' | 'space' | 'tool' | 'memory';
  label: string;
  sublabel?: string;
  value: string;
  snippet?: string;
}

export interface ComposerTrigger {
  type: 'slash' | 'mention';
  start: number;
  end: number;
  query: string;
}

export function detectComposerTrigger(text: string, caret: number | null | undefined): ComposerTrigger | null {
  const pos = typeof caret === 'number' && caret >= 0 ? Math.min(caret, text.length) : text.length;
  const before = text.slice(0, pos);
  let i = before.length - 1;
  while (i >= 0 && !/\s/.test(before[i])) i--;
  const tokenStart = i + 1;
  const token = before.slice(tokenStart);
  if (!token) return null;
  if (token.startsWith('/')) {
    const q = token.slice(1);
    if (q.includes('/')) return null;
    return { type: 'slash', start: tokenStart, end: pos, query: q };
  }
  if (token.startsWith('@')) {
    const q = token.slice(1);
    return { type: 'mention', start: tokenStart, end: pos, query: q };
  }
  return null;
}

export function stripTriggerFromText(text: string, trigger: ComposerTrigger): string {
  const left = text.slice(0, trigger.start);
  const right = text.slice(trigger.end);
  const joined = left + right.replace(/^\s+/, left.endsWith(' ') || !left ? '' : ' ');
  return joined.replace(/\s{2,}/g, ' ').trimStart();
}

export function parseLeadingSlash(text: string): { cmd: SlashCommandDef | null; rest: string } {
  const m = String(text || '').match(/^\s*(\/[a-z-]+)(?:\s+([\s\S]*))?$/i);
  if (!m) return { cmd: null, rest: text };
  const token = m[1].toLowerCase();
  const found = SLASH_COMMANDS.find((c) => c.cmd === token) || null;
  if (!found) return { cmd: null, rest: text };
  return { cmd: found, rest: (m[2] || '').trim() };
}

export async function resolveMentionsPayload(
  mentions: MentionAttachment[],
  threads: ChatThread[] = []
): Promise<{ blocks: string[]; uploadPaths: string[]; skillNames: string[] }> {
  const blocks: string[] = [];
  const uploadPaths: string[] = [];
  const skillNames: string[] = [];

  for (const m of mentions) {
    if (m.kind === 'file') {
      uploadPaths.push(m.value);
      try {
        const res = await api.localReadFile(m.value);
        const body = String(res?.text || '').slice(0, 12000);
        blocks.push(`[Mentioned File: ${m.value}]\n\`\`\`\n${body}${res?.truncated ? '\n... (truncated)' : ''}\n\`\`\``);
      } catch {
        blocks.push(`[Mentioned File: ${m.value}]`);
      }
    } else if (m.kind === 'folder') {
      uploadPaths.push(m.value);
      try {
        const res = await api.localListDir(m.value);
        const names = (res?.entries || []).slice(0, 40).map((e) => (e.is_dir ? `${e.name}/` : e.name));
        blocks.push(`[Mentioned Folder: ${m.value}]\nEntries: ${names.join(', ')}`);
      } catch {
        blocks.push(`[Mentioned Folder: ${m.value}]`);
      }
    } else if (m.kind === 'chat') {
      const th = threads.find((t) => t.id === m.value);
      if (th) {
        const recent = (th.messages || [])
          .filter((msg) => !msg.isError && (msg.sender === 'user' || msg.realText))
          .slice(-6)
          .map((msg) => `${msg.sender === 'user' ? 'User' : 'Musaid'}: ${String(msg.sender === 'user' ? msg.text : msg.realText).slice(0, 500)}`)
          .join('\n');
        blocks.push(`[Mentioned Chat: "${th.title}" (${th.id})]\n${recent || '(empty chat)'}`);
      }
    } else if (m.kind === 'space') {
      blocks.push(`[Mentioned Space: ${m.label} (${m.value})]`);
    } else if (m.kind === 'tool') {
      skillNames.push(m.value);
      blocks.push(`[Requested Tool/Skill: ${m.value}]${m.sublabel ? ` — ${m.sublabel}` : ''}`);
    } else if (m.kind === 'memory') {
      blocks.push(`[Mentioned Memory: ${m.value}]`);
    }
  }
  return { blocks, uploadPaths, skillNames };
}

const KIND_BADGE: Record<MentionAttachment['kind'], { label: string; cls: string }> = {
  file: { label: 'File', cls: 'bg-sky-50 text-sky-700 border-sky-200/70' },
  folder: { label: 'Folder', cls: 'bg-amber-50 text-amber-700 border-amber-200/70' },
  chat: { label: 'Chat', cls: 'bg-indigo-50 text-[#635BFF] border-indigo-200/70' },
  space: { label: 'Space', cls: 'bg-emerald-50 text-emerald-700 border-emerald-200/70' },
  tool: { label: 'Tool', cls: 'bg-violet-50 text-violet-700 border-violet-200/70' },
  memory: { label: 'Memory', cls: 'bg-rose-50 text-rose-700 border-rose-200/70' },
};

interface ComposerPaletteProps {
  trigger: ComposerTrigger | null;
  placement?: 'top' | 'bottom';
  threads?: ChatThread[];
  activeThreadId?: string | null;
  spaces?: { id: string; name: string; description?: string }[];
  tools?: { name: string; description?: string }[];
  onPickSlash: (cmd: SlashCommandDef) => void;
  onPickMention: (item: MentionAttachment) => void;
  onClose: () => void;
  selectedIndex: number;
  onCountChange?: (count: number) => void;
  onSelectByIndexRef?: React.MutableRefObject<((idx: number) => boolean) | null>;
}

export function ComposerPalette({
  trigger,
  placement = 'bottom',
  threads = [],
  activeThreadId = null,
  spaces = [],
  tools = [],
  onPickSlash,
  onPickMention,
  onClose,
  selectedIndex,
  onCountChange,
  onSelectByIndexRef,
}: ComposerPaletteProps) {
  const [fileHits, setFileHits] = useState<{ name: string; rel: string; path: string; is_dir: boolean }[]>([]);
  const [memHits, setMemHits] = useState<{ id?: string; text: string; kind?: string }[]>([]);
  const [loadingFiles, setLoadingFiles] = useState(false);

  // Query local workspace files and memory facts when `@` mention is active
  useEffect(() => {
    if (!trigger || trigger.type !== 'mention') {
      setFileHits([]);
      setMemHits([]);
      return;
    }
    let alive = true;
    const q = trigger.query.trim();
    setLoadingFiles(true);
    const t = setTimeout(() => {
      api.localFindFiles(q, undefined, 10)
        .then((res) => { if (alive) setFileHits(Array.isArray(res?.matches) ? res.matches : []); })
        .catch(() => { if (alive) setFileHits([]); })
        .finally(() => { if (alive) setLoadingFiles(false); });

      if (q.length >= 2) {
        api.memSearch(q, 4)
          .then((res) => { if (alive) setMemHits(Array.isArray(res) ? res : []); })
          .catch(() => { if (alive) setMemHits([]); });
      } else {
        setMemHits([]);
      }
    }, 90);
    return () => { alive = false; clearTimeout(t); };
  }, [trigger?.type, trigger?.query]);

  const slashItems = useMemo(() => {
    if (!trigger || trigger.type !== 'slash') return [];
    const q = trigger.query.trim().toLowerCase();
    return SLASH_COMMANDS.filter((c) => !q || c.cmd.slice(1).includes(q) || c.title.toLowerCase().includes(q) || c.desc.toLowerCase().includes(q));
  }, [trigger]);

  const mentionItems = useMemo((): MentionAttachment[] => {
    if (!trigger || trigger.type !== 'mention') return [];
    const q = trigger.query.trim().toLowerCase();
    const out: MentionAttachment[] = [];

    for (const f of fileHits) {
      out.push({
        id: `${f.is_dir ? 'folder' : 'file'}:${f.path}`,
        kind: f.is_dir ? 'folder' : 'file',
        label: f.name,
        sublabel: f.rel || f.path,
        value: f.path,
      });
    }

    for (const th of threads) {
      if (th.id === activeThreadId || th.archived) continue;
      if (!q || (th.title || '').toLowerCase().includes(q)) {
        out.push({
          id: `chat:${th.id}`,
          kind: 'chat',
          label: th.title || 'Untitled chat',
          sublabel: th.updated ? `Chat · ${th.updated}` : 'Chat',
          value: th.id,
        });
      }
      if (out.filter((x) => x.kind === 'chat').length >= 5) break;
    }

    for (const sp of spaces) {
      if (!q || sp.name.toLowerCase().includes(q)) {
        out.push({
          id: `space:${sp.id}`,
          kind: 'space',
          label: sp.name,
          sublabel: sp.description || 'Space',
          value: sp.id,
        });
      }
      if (out.filter((x) => x.kind === 'space').length >= 3) break;
    }

    for (const tl of tools) {
      if (!q || tl.name.toLowerCase().includes(q) || (tl.description || '').toLowerCase().includes(q)) {
        out.push({
          id: `tool:${tl.name}`,
          kind: 'tool',
          label: tl.name,
          sublabel: tl.description || 'Harness tool',
          value: tl.name,
        });
      }
      if (out.filter((x) => x.kind === 'tool').length >= 6) break;
    }

    for (const m of memHits) {
      const txt = String(m?.text || '').trim();
      if (!txt) continue;
      out.push({
        id: `mem:${m.id || txt.slice(0, 24)}`,
        kind: 'memory',
        label: txt.length > 52 ? txt.slice(0, 51) + '…' : txt,
        sublabel: m.kind || 'Memory',
        value: txt,
      });
    }

    return out.slice(0, 16);
  }, [trigger, fileHits, threads, activeThreadId, spaces, tools, memHits]);

  const count = trigger?.type === 'slash' ? slashItems.length : trigger?.type === 'mention' ? mentionItems.length : 0;

  useEffect(() => {
    onCountChange?.(count);
  }, [count, onCountChange]);

  useEffect(() => {
    if (!onSelectByIndexRef) return;
    onSelectByIndexRef.current = (idx: number) => {
      if (!trigger) return false;
      if (trigger.type === 'slash' && slashItems.length) {
        const picked = slashItems[((idx % slashItems.length) + slashItems.length) % slashItems.length];
        onPickSlash(picked);
        return true;
      }
      if (trigger.type === 'mention' && mentionItems.length) {
        const picked = mentionItems[((idx % mentionItems.length) + mentionItems.length) % mentionItems.length];
        onPickMention(picked);
        return true;
      }
      return false;
    };
  }, [trigger, slashItems, mentionItems, onPickSlash, onPickMention, onSelectByIndexRef]);

  if (!trigger) return null;

  const posClass = placement === 'top' ? 'bottom-full mb-2 left-0' : 'top-full mt-2 left-0';

  return (
    <div
      role="listbox"
      aria-label={trigger.type === 'slash' ? 'Slash commands' : 'Mention context'}
      className={`absolute ${posClass} z-50 w-[min(430px,92vw)] bg-white rounded-2xl shadow-xl shadow-indigo-500/10 border border-indigo-100 overflow-hidden select-none`}
    >
      <div className="flex items-center justify-between px-3 py-1.5 bg-[#FAF9FE] border-b border-indigo-50 text-[10.5px] font-semibold text-slate-500">
        <span>
          {trigger.type === 'slash' ? 'Slash Commands (/)' : 'Attach Context (@ files, chats, spaces, tools, memory)'}
        </span>
        <span className="text-[10px] text-slate-400">↑↓ · Enter · Esc</span>
      </div>

      <div className="max-h-64 overflow-y-auto p-1.5 space-y-0.5">
        {trigger.type === 'slash' ? (
          slashItems.length === 0 ? (
            <p className="px-3 py-3 text-xs text-slate-400">No matching slash command. Press Esc to close.</p>
          ) : (
            slashItems.map((c, idx) => {
              const active = idx === (selectedIndex % slashItems.length);
              return (
                <button
                  key={c.id}
                  type="button"
                  role="option"
                  aria-selected={active}
                  onMouseDown={(e) => { e.preventDefault(); onPickSlash(c); }}
                  className={`w-full flex items-center gap-2.5 px-2.5 py-2 rounded-xl text-left transition cursor-pointer ${
                    active ? 'bg-indigo-50/90 text-slate-900' : 'hover:bg-slate-50 text-slate-700'
                  }`}
                >
                  <span className="font-mono text-[12px] font-bold text-[#635BFF] shrink-0 min-w-[78px]">{c.cmd}</span>
                  <div className="flex-1 min-w-0">
                    <div className="text-[12.5px] font-semibold text-slate-800 truncate">{c.title}</div>
                    <div className="text-[11px] text-slate-400 truncate">{c.desc}</div>
                  </div>
                  <span className="text-[10px] font-medium px-1.5 py-0.5 rounded-full bg-white border border-indigo-100 text-slate-500 shrink-0">
                    {c.tag}
                  </span>
                </button>
              );
            })
          )
        ) : mentionItems.length === 0 ? (
          <p className="px-3 py-3 text-xs text-slate-400">
            {loadingFiles ? 'Searching workspace & memory…' : 'No matching files, chats, tools, or memories.'}
          </p>
        ) : (
          mentionItems.map((it, idx) => {
            const active = idx === (selectedIndex % mentionItems.length);
            const badge = KIND_BADGE[it.kind];
            return (
              <button
                key={it.id}
                type="button"
                role="option"
                aria-selected={active}
                onMouseDown={(e) => { e.preventDefault(); onPickMention(it); }}
                className={`w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-xl text-left transition cursor-pointer ${
                  active ? 'bg-indigo-50/90 text-slate-900' : 'hover:bg-slate-50 text-slate-700'
                }`}
              >
                <span className={`text-[10px] font-semibold px-1.5 py-0.5 rounded-md border shrink-0 w-12 text-center ${badge.cls}`}>
                  {badge.label}
                </span>
                <div className="flex-1 min-w-0">
                  <div className="text-[12.5px] font-medium text-slate-800 truncate">{it.label}</div>
                  {it.sublabel && <div className="text-[10.5px] text-slate-400 truncate">{it.sublabel}</div>}
                </div>
              </button>
            );
          })
        )}
      </div>
    </div>
  );
}

export function ComposerActiveChips({
  activeSlash,
  onClearSlash,
  mentions = [],
  onRemoveMention,
  attachedFiles = [],
  onRemoveFile,
  designSystem,
  onClearDesignSystem,
  researchEnabled,
  onClearResearch,
}: {
  activeSlash?: SlashCommandDef | null;
  onClearSlash?: () => void;
  mentions?: MentionAttachment[];
  onRemoveMention?: (id: string) => void;
  attachedFiles?: { name: string }[];
  onRemoveFile?: (idx: number) => void;
  designSystem?: string | null;
  onClearDesignSystem?: () => void;
  researchEnabled?: boolean;
  onClearResearch?: () => void;
}) {
  const hasAny = Boolean(activeSlash || mentions.length || attachedFiles.length || designSystem || researchEnabled);
  if (!hasAny) return null;
  return (
    <div className="flex flex-wrap items-center gap-1.5 pb-1.5">
      {activeSlash && (
        <span className="inline-flex items-center gap-1 text-[11px] font-semibold bg-[#EEF0FF] text-[#635BFF] border border-indigo-200 px-2 py-0.5 rounded-full">
          <span className="font-mono">{activeSlash.cmd}</span>
          {onClearSlash && (
            <button type="button" onClick={onClearSlash} aria-label="Remove command" className="hover:text-slate-900 ml-0.5 cursor-pointer">×</button>
          )}
        </span>
      )}
      {researchEnabled && (
        <span className="inline-flex items-center gap-1 text-[11px] font-medium bg-indigo-50 text-[#635BFF] border border-indigo-100 px-2 py-0.5 rounded-full">
          Research
          {onClearResearch && <button type="button" onClick={onClearResearch} className="hover:text-slate-900 cursor-pointer">×</button>}
        </span>
      )}
      {designSystem && (
        <span className="inline-flex items-center gap-1 text-[11px] font-medium bg-indigo-50 text-[#635BFF] border border-indigo-100 px-2 py-0.5 rounded-full">
          Design: {designSystem}
          {onClearDesignSystem && <button type="button" onClick={onClearDesignSystem} className="hover:text-slate-900 cursor-pointer">×</button>}
        </span>
      )}
      {mentions.map((m) => {
        const badge = KIND_BADGE[m.kind];
        return (
          <span key={m.id} className={`inline-flex items-center gap-1 text-[11px] font-medium border px-2 py-0.5 rounded-full ${badge.cls}`} title={m.sublabel || m.value}>
            <span className="opacity-75">@</span>
            <span className="truncate max-w-[160px]">{m.label}</span>
            {onRemoveMention && (
              <button type="button" onClick={() => onRemoveMention(m.id)} aria-label={`Remove ${m.label}`} className="hover:text-slate-900 ml-0.5 cursor-pointer">×</button>
            )}
          </span>
        );
      })}
      {attachedFiles.map((f, idx) => (
        <span key={`${f.name}-${idx}`} className="inline-flex items-center gap-1 text-[11px] font-medium bg-slate-50 text-slate-700 border border-slate-200 px-2 py-0.5 rounded-full">
          {f.name}
          {onRemoveFile && <button type="button" onClick={() => onRemoveFile(idx)} className="hover:text-rose-600 cursor-pointer">×</button>}
        </span>
      ))}
    </div>
  );
}

export function useComposerAssist({
  text,
  setText,
  inputRef,
  onEnableResearch,
}: {
  text: string;
  setText: (v: string) => void;
  inputRef?: React.RefObject<HTMLTextAreaElement | null>;
  onEnableResearch?: () => void;
}) {
  const [trigger, setTrigger] = useState<ComposerTrigger | null>(null);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [activeSlash, setActiveSlash] = useState<SlashCommandDef | null>(null);
  const [mentions, setMentions] = useState<MentionAttachment[]>([]);
  const countRef = useRef(0);
  const selectByIndexRef = useRef<((idx: number) => boolean) | null>(null);

  const syncTrigger = useCallback((val: string, caret?: number | null) => {
    const next = detectComposerTrigger(val, caret);
    setTrigger(next);
    setSelectedIndex(0);
  }, []);

  const onPickSlash = useCallback(
    (cmd: SlashCommandDef) => {
      const stripped = trigger ? stripTriggerFromText(text, trigger) : text;
      setText(stripped);
      setTrigger(null);
      setSelectedIndex(0);
      if (cmd.id === 'research') {
        onEnableResearch?.();
      } else {
        setActiveSlash(cmd);
      }
      requestAnimationFrame(() => inputRef?.current?.focus());
    },
    [text, trigger, setText, onEnableResearch, inputRef]
  );

  const onPickMention = useCallback(
    (item: MentionAttachment) => {
      const stripped = trigger ? stripTriggerFromText(text, trigger) : text;
      setText(stripped);
      setTrigger(null);
      setSelectedIndex(0);
      setMentions((prev) => (prev.some((m) => m.id === item.id) ? prev : [...prev, item]));
      requestAnimationFrame(() => inputRef?.current?.focus());
    },
    [text, trigger, setText, inputRef]
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLTextAreaElement>): boolean => {
      if (!trigger) return false;
      const n = countRef.current;
      if (e.key === 'Escape') {
        e.preventDefault();
        setTrigger(null);
        return true;
      }
      if (e.key === 'ArrowDown' && n > 0) {
        e.preventDefault();
        setSelectedIndex((i) => (i + 1) % n);
        return true;
      }
      if (e.key === 'ArrowUp' && n > 0) {
        e.preventDefault();
        setSelectedIndex((i) => (i - 1 + n) % n);
        return true;
      }
      if ((e.key === 'Enter' || e.key === 'Tab') && !e.shiftKey) {
        e.preventDefault();
        if (n > 0) selectByIndexRef.current?.(selectedIndex);
        else setTrigger(null);
        return true;
      }
      return false;
    },
    [trigger, selectedIndex]
  );

  const resetAssist = useCallback(() => {
    setTrigger(null);
    setSelectedIndex(0);
    setActiveSlash(null);
    setMentions([]);
  }, []);

  return {
    trigger,
    setTrigger,
    selectedIndex,
    countRef,
    selectByIndexRef,
    activeSlash,
    setActiveSlash,
    mentions,
    setMentions,
    syncTrigger,
    onPickSlash,
    onPickMention,
    handleKeyDown,
    resetAssist,
  };
}
