import { useEffect, useRef, useState } from "react";
import { api, type Provider } from "./api";
import { md } from "./md";
import type { Chat } from "./store";

interface Props {
  chats: Chat[];
  setChats: React.Dispatch<React.SetStateAction<Chat[]>>;
  chatId: string;
  setChatId: (id: string) => void;
  providers: Provider[];
  defaultProvider: string;
  prefs: { effort: string; approval: string };
  setPrefs: (p: { effort: string; approval: string }) => void;
  jobSteps: Record<string, any[]>;
  onOpenDrawer: (jobId: string, file?: string) => void;
  startNew: (mode: "chat" | "task", prompt?: string) => Chat;
}

export default function Chat({ chats, setChats, chatId, setChatId, providers, defaultProvider, prefs, setPrefs, jobSteps, onOpenDrawer, startNew }: Props) {
  const chat = chats.find((c) => c.id === chatId) ?? chats[0];
  const [input, setInput] = useState("");
  const [models, setModels] = useState<any[]>([]);
  const [busy, setBusy] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const pid = chat?.provider || defaultProvider;
    if (pid) api.models(pid).then(setModels).catch(() => setModels([]));
    else setModels([]);
  }, [chat?.provider, defaultProvider]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight });
  }, [chat?.messages]);

  if (!chat) return <div className="p-8 text-slate-400">No chat selected.</div>;

  const patch = (fn: (c: Chat) => Chat) => setChats((cs) => cs.map((c) => (c.id === chat.id ? fn(c) : c)));

  const send = async () => {
    const text = input.trim();
    if (!text || busy) return;
    setInput("");
    const mode = chat.mode;
    patch((c) => ({ ...c, title: c.messages.length === 0 ? text.slice(0, 48) : c.title, messages: [...c.messages, { role: "user", content: text }] }));

    if (mode === "task") {
      setBusy(true);
      try {
        const job = await api.submitJob(text, chat.id);
        patch((c) => ({ ...c, messages: [...c.messages, { role: "system", content: `Task ${job.id} started — plan, progress and delivery post here.`, jobId: job.id }] }));
      } catch (e) {
        patch((c) => ({ ...c, messages: [...c.messages, { role: "system", content: `Task failed to start: ${e}` }] }));
      }
      setBusy(false);
      return;
    }

    setBusy(true);
    const history = chat.messages.filter((m) => (m.role === "user" || m.role === "assistant") && m.content.trim()).map((m) => ({ role: m.role, content: m.content }));
    history.push({ role: "user", content: text });
    patch((c) => ({ ...c, messages: [...c.messages, { role: "assistant", content: "", streaming: true, label: c.provider || defaultProvider || "ARH" }] }));
    try {
      await api.chatStream(chat.id, history, chat.provider || undefined, chat.model || undefined);
    } catch (e) {
      patch((c) => {
        const msgs = [...c.messages];
        const m = msgs[msgs.length - 1];
        if (m && m.role === "assistant") msgs[msgs.length - 1] = { ...m, streaming: false, content: m.content + `\n\n*Error: ${e}*` };
        return { ...c, messages: msgs };
      });
    }
    setBusy(false);
  };

  const pill = "text-xs border border-indigo-100 bg-white rounded-full px-2.5 py-1 outline-none focus:border-brand";

  return (
    <div className="h-full flex flex-col">
      {/* pill bar */}
      <div className="flex items-center gap-2 px-4 py-2 border-b border-indigo-100 bg-white/50 flex-wrap">
        <select value={chat.provider} onChange={(e) => patch((c) => ({ ...c, provider: e.target.value }))} className={pill}>
          <option value="">default ({defaultProvider || "none"})</option>
          {providers.map((p) => <option key={p.id} value={p.id}>{p.id}{p.kind === "cli" ? " · subscription" : ""}</option>)}
        </select>
        <select value={chat.model} onChange={(e) => patch((c) => ({ ...c, model: e.target.value }))} className={pill}>
          <option value="">default model</option>
          {models.map((m) => <option key={m.id} value={m.id}>{m.name || m.id}</option>)}
        </select>
        <select value={prefs.effort} onChange={(e) => setPrefs({ ...prefs, effort: e.target.value })} className={pill} title="Reasoning effort">
          {["Low", "Medium", "High"].map((x) => <option key={x}>{x}</option>)}
        </select>
        <select value={prefs.approval} onChange={(e) => setPrefs({ ...prefs, approval: e.target.value })} className={pill} title="Approval mode">
          {["Ask First", "Auto"].map((x) => <option key={x}>{x}</option>)}
        </select>
        <div className="flex-1" />
        <div className="flex rounded-full border border-indigo-100 overflow-hidden text-xs font-semibold">
          <button onClick={() => patch((c) => ({ ...c, mode: "chat" }))} className={`px-3 py-1 ${chat.mode === "chat" ? "bg-brand text-white" : "bg-white text-slate-500"}`}>Chat</button>
          <button onClick={() => patch((c) => ({ ...c, mode: "task" }))} className={`px-3 py-1 ${chat.mode === "task" ? "bg-brand text-white" : "bg-white text-slate-500"}`}>Task</button>
        </div>
      </div>

      {/* messages */}
      <div ref={scrollRef} className="flex-1 overflow-y-auto px-4 py-6">
        <div className="max-w-3xl mx-auto flex flex-col gap-5">
          {chat.messages.length === 0 && (
            <div className="text-center text-slate-400 mt-20">
              <div className="text-2xl text-ink font-semibold">Where should we begin?</div>
              <div className="text-sm mt-2">Chat streams from any provider. Switch to <b>Task</b> for the full plan → build → QA → deliver harness.</div>
            </div>
          )}
          {chat.messages.map((m, i) => {
            if (m.role === "user") return <div key={i} className="flex justify-end"><div className="bg-white border border-indigo-100 rounded-2xl px-4 py-2.5 max-w-[80%] text-[14px] whitespace-pre-wrap shadow-sm">{m.content}</div></div>;
            if (m.role === "system") return <div key={i} className="text-[12.5px] text-slate-500 bg-indigo-50/60 border border-dashed border-indigo-200 rounded-xl px-3 py-2 whitespace-pre-wrap">{m.content}{m.jobId && <button onClick={() => onOpenDrawer(m.jobId!)} className="ml-2 text-brand font-semibold hover:underline">view artifacts →</button>}</div>;
            const steps = m.jobId ? jobSteps[m.jobId] ?? [] : [];
            return (
              <div key={i}>
                <div className="text-[11px] font-bold uppercase tracking-wide text-brand mb-1">{m.label || "ARH"}</div>
                {steps.length > 0 && <ThinkingTrace steps={steps} />}
                <div className="md text-[14px]" dangerouslySetInnerHTML={{ __html: md(m.content) + (m.streaming ? '<span class="cursor"></span>' : "") }} />
                {m.meta && <div className="text-[11px] text-slate-400 mt-1">{m.meta}</div>}
              </div>
            );
          })}
        </div>
      </div>

      {/* composer */}
      <div className="px-4 pb-5 pt-1">
        <div className="max-w-3xl mx-auto bg-white border border-indigo-100 rounded-2xl shadow-sm p-3 focus-within:border-brand">
          <textarea value={input} onChange={(e) => setInput(e.target.value)} rows={3}
            onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); } }}
            placeholder={chat.mode === "task" ? "Describe a task for the harness…" : "Message ARH…"}
            className="w-full resize-none outline-none text-[15px] px-1 bg-transparent" />
          <div className="flex items-center justify-between mt-1">
            <span className="text-[11px] text-slate-400">{chat.mode === "task" ? "full harness: plan → build → QA → deliver" : "streams from the selected provider"}</span>
            <button onClick={send} disabled={busy} className="bg-gradient-to-r from-brand to-brand2 text-white text-sm font-semibold rounded-lg px-5 py-1.5 disabled:opacity-50">{busy ? "…" : "Send"}</button>
          </div>
        </div>
      </div>
    </div>
  );
}

function ThinkingTrace({ steps }: { steps: any[] }) {
  const [open, setOpen] = useState(false);
  const tools = steps.filter((s) => s.tool).length;
  return (
    <div className="mb-2 border border-indigo-100 rounded-xl bg-indigo-50/40 text-[12px] overflow-hidden">
      <button onClick={() => setOpen(!open)} className="w-full flex items-center gap-2 px-3 py-1.5 text-slate-600 hover:bg-indigo-50">
        <span className="text-brand">✦</span>
        <span className="font-medium">Agent activity</span>
        <span className="text-slate-400">· {steps.length} steps{tools ? `, ${tools} tool calls` : ""}</span>
        <span className="ml-auto text-slate-400">{open ? "▴" : "▾"}</span>
      </button>
      {open && (
        <div className="px-3 pb-2 flex flex-col gap-1">
          {steps.map((s, i) => (
            <div key={i} className="flex gap-2 text-slate-600">
              <span className="text-brand">{s.tool ? "⚒" : s.action === "done" ? "✓" : "·"}</span>
              <span className="truncate">{s.tool ? `${s.tool}` : s.action ?? "step"}{s.summary ? ` — ${String(s.summary).slice(0, 80)}` : ""}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
