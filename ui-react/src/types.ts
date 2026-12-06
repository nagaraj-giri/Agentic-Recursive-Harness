export interface ModifiedFileEntry {
  path: string;
  op: 'create' | 'write' | 'edit' | string;
  before: string;
  after: string;
  updated_at: number;
  chat_id?: string | null;
  job_id?: string | null;
}

export interface SideQuestionItem {
  id: number | string;
  q: string;
  a: string;
  at: number;
  error?: boolean;
}

export interface TerminalEntry {
  cmd: string;
  cwd: string;
  code: number;
  stdout: string;
  stderr: string;
  at: number;
}

export interface PanelViewingItem {
  job?: string;
  file?: string;
  title?: string;
  localPath?: string;
}

export type RightPaneMode =
  | 'overview'
  | 'review'
  | 'files'
  | 'terminal'
  | 'browser'
  | 'side-question'
  | 'plugins'
  | 'viewer';

export interface ChatPanelState {
  mode: RightPaneMode;
  searchQuery: string;
  browserUrl: string;
  browserOpen: boolean;
  viewing: PanelViewingItem | null;
  selectedDiffPath: string | null;
  terminalHistory: TerminalEntry[];
  terminalCwd: string;
  openFileCwd: string;
  openFileFilter: string;
}

export const DEFAULT_PANEL_STATE: ChatPanelState = {
  mode: 'overview',
  searchQuery: '',
  browserUrl: '',
  browserOpen: false,
  viewing: null,
  selectedDiffPath: null,
  terminalHistory: [],
  terminalCwd: '~',
  openFileCwd: 'Desktop\\app\\arh',
  openFileFilter: '',
};

export interface ChatUploadItem {
  name: string;
  size?: number;
  path?: string;
}

export interface ChatContext {
  memoryUsed?: { id?: string; kind?: string; text?: string; score?: number }[];
  profileUsed?: boolean;
  turn?: { effort?: string; verified?: boolean; changed?: boolean; checks?: unknown };
  links?: string[];
  learned?: { text: string }[];
  updated?: { text: string; was?: string }[];
  sites?: string[];
  connectors?: string[];
  skills?: string[];
  uploads?: (string | ChatUploadItem)[];
  modifiedFiles?: ModifiedFileEntry[];
  sideQuestions?: SideQuestionItem[];
}

export interface ChatThread {
  id: string;
  title: string;
  subtitle?: string;
  updated?: string;
  messages: any[];
  context?: ChatContext;
  panelState?: Partial<ChatPanelState>;
  jobIds?: string[];
  spaceId?: string | null;
  pinned?: boolean;
  archived?: boolean;
}

export interface McpServerStatus {
  name: string;
  transport: string;
  enabled: boolean;
  connected: boolean;
  url_or_cmd: string;
  tools: string[];
  skills: string[];
  error?: string | null;
  auth_required: boolean;
}

export interface McpServerListItem {
  status: McpServerStatus;
  config: Record<string, unknown>;
}
