import * as readline from "node:readline";
import type { Risk } from "./client.js";

export interface PluginToolSpec {
  name: string;
  description: string;
  params: Record<string, unknown>;
  risk?: Risk;
  path_args?: string[];
}

export interface PluginToolResult {
  ok: boolean;
  output: unknown;
  summary: string;
}

export type ToolHandler = (args: Record<string, unknown>, principal: Record<string, unknown>) => Promise<PluginToolResult> | PluginToolResult;

/** Helper to expose TypeScript/Node tools over OSAR's `osar-plugin/1` JSON-RPC stdio protocol. */
export class OsarPlugin {
  private readonly tools = new Map<string, { spec: PluginToolSpec; handler: ToolHandler }>();

  constructor(private readonly name: string, private readonly version = "0.1.0") {}

  defineTool(spec: PluginToolSpec, handler: ToolHandler): this {
    this.tools.set(spec.name, { spec: { risk: "read", ...spec }, handler });
    return this;
  }

  serve(): void {
    const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
    rl.on("line", async (line) => {
      if (!line.trim()) return;
      const req = JSON.parse(line) as { id?: number; method: string; params?: Record<string, unknown> };
      const reply = (payload: Record<string, unknown>) => {
        if (req.id !== undefined) process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", id: req.id, ...payload })}\n`);
      };
      try {
        if (req.method === "initialize") {
          reply({
            result: {
              name: this.name,
              version: this.version,
              tools: [...this.tools.values()].map((t) => t.spec),
              providers: [],
            },
          });
        } else if (req.method === "tools/call") {
          const p = req.params ?? {};
          const entry = this.tools.get(String(p.name ?? ""));
          if (!entry) return reply({ error: { code: -32601, message: `unknown tool ${p.name}` } });
          const res = await entry.handler((p.args as Record<string, unknown>) ?? {}, (p.principal as Record<string, unknown>) ?? {});
          reply({ result: res });
        } else if (req.method === "shutdown") {
          reply({ result: {} });
          process.exit(0);
        } else {
          reply({ error: { code: -32601, message: `unknown method ${req.method}` } });
        }
      } catch (err) {
        reply({ error: { code: -32000, message: err instanceof Error ? err.message : String(err) } });
      }
    });
  }
}
