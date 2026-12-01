export interface ChatMsg {
  role: "user" | "assistant" | "system";
  content: string;
  streaming?: boolean;
  label?: string;
  meta?: string;
  jobId?: string;
}
export interface Chat {
  id: string;
  title: string;
  messages: ChatMsg[];
  provider: string;
  model: string;
  mode: "chat" | "task";
}
export interface Notif {
  id: string;
  type: "completed" | "failed" | "approval" | "artifact" | "scheduled";
  title: string;
  detail: string;
  at: number;
  unread: boolean;
  jobId?: string;
  chatId?: string;
}
export interface Profile {
  name: string;
  mobile: string;
  email: string;
  bio: string;
}

const read = <T>(k: string, fallback: T): T => {
  try {
    const v = localStorage.getItem(k);
    return v ? (JSON.parse(v) as T) : fallback;
  } catch {
    return fallback;
  }
};
const write = (k: string, v: unknown) => localStorage.setItem(k, JSON.stringify(v));

export const store = {
  chats: () => read<Chat[]>("arh.chats.v2", []),
  saveChats: (c: Chat[]) => write("arh.chats.v2", c.slice(0, 100)),
  notifs: () => read<Notif[]>("arh.notifs", []),
  saveNotifs: (n: Notif[]) => write("arh.notifs", n.slice(0, 100)),
  profile: () => read<Profile>("arh.profile", { name: "Raj", mobile: "", email: "", bio: "" }),
  saveProfile: (p: Profile) => write("arh.profile", p),
  prefs: () => read<{ effort: string; approval: string }>("arh.prefs", { effort: "Medium", approval: "Ask First" }),
  savePrefs: (p: { effort: string; approval: string }) => write("arh.prefs", p),
};

export const newChat = (mode: "chat" | "task" = "chat"): Chat => ({
  id: "chat-" + Date.now().toString(36) + Math.floor(Math.random() * 1e4).toString(36),
  title: "New chat",
  messages: [],
  provider: "",
  model: "",
  mode,
});

export const greeting = (): { headline: string; sub: string } => {
  const h = new Date().getHours();
  const pick = (a: string[]) => a[Math.floor(Math.random() * a.length)];
  if (h >= 5 && h < 12) return { headline: `Good morning — ${pick(["let's grind!", "ready to build?"])} ☀️`, sub: "ARH · your agent harness" };
  if (h >= 12 && h < 17) return { headline: `Good afternoon — ${pick(["what's cooking?", "time to ship!"])} 🚀`, sub: "ARH · your agent harness" };
  if (h >= 17 && h < 22) return { headline: `Good evening — ${pick(["wrapping up or deep focus?", "let's finish strong!"])} ✨`, sub: "ARH · your agent harness" };
  return { headline: `Hello, night owl — ${pick(["late-night build mode!", "what's cooking tonight?"])} 🦉`, sub: "ARH · your agent harness" };
};
