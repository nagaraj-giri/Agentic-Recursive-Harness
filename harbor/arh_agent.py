"""Harbor `BaseInstalledAgent` adapter for ARH (Agentic Recursive Harness).

Supports both Terminal-Bench 2.0 and SWE-bench / SWE-bench Verified under Harbor,
with `--ak` agent kwargs for controlled A/B experiments:
  --ak mode=auto|freehand|structured
  --ak tools=lean|core|full|minimal
  --ak memory=on|off|holdout
  --ak memory_holdout=0.25
  --ak skills=on|off
  --ak persist=true|false
  --ak max_turns=150
  --ak provider=<id>
  --ak prebuilt_url=<https://.../arh-linux-x86_64>
  --ak repo_url=<git-url>
  --ak git_rev=<commit-or-tag>
"""

from __future__ import annotations

import base64
import json
import os
import shlex
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

# Gracefully subclass Harbor's `BaseInstalledAgent` when running inside Harbor,
# while remaining importable and unit-testable in standalone environments.
try:
    from harbor.agents.installed.base import BaseInstalledAgent, ExecInput  # type: ignore
except ImportError:  # pragma: no cover - fallback when `harbor` is not pip-installed

    @dataclass
    class ExecInput:  # type: ignore[no-redef]
        command: str
        cwd: str | None = None
        env: dict[str, str] | None = None
        timeout_sec: int | None = None

    class BaseInstalledAgent:  # type: ignore[no-redef]
        def __init__(self, logs_dir: Path | str = "/tmp/arh_harbor_logs", model_name: str | None = None, **kwargs: Any) -> None:
            self.logs_dir = Path(logs_dir)
            self.model_name = model_name
            self._kwargs = kwargs

        async def exec_as_agent(self, environment: Any, command: str, env: dict[str, str] | None = None, timeout_sec: int | None = None) -> Any:
            return await environment.exec(command=command, env=env, timeout_sec=timeout_sec)

try:
    from harbor.models.agent.context import AgentContext  # type: ignore
except ImportError:  # pragma: no cover

    @dataclass
    class AgentContext:  # type: ignore[no-redef]
        n_input_tokens: int | None = None
        n_cache_tokens: int | None = None
        n_output_tokens: int | None = None
        cost_usd: float | None = None
        metadata: dict[str, Any] | None = field(default_factory=dict)


FORWARDED_API_KEYS: tuple[str, ...] = (
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "OPENROUTER_API_KEY",
    "DEEPSEEK_API_KEY",
    "GROQ_API_KEY",
    "MISTRAL_API_KEY",
    "XAI_API_KEY",
    "TOGETHER_API_KEY",
    "FIREWORKS_API_KEY",
    "OLLAMA_API_KEY",
    "BRAVE_API_KEY",
)

PROVIDER_ALIASES: dict[str, str] = {
    "anthropic": "anthropic",
    "claude": "anthropic",
    "openai": "openai",
    "google": "gemini",
    "gemini": "gemini",
    "vertex_ai": "gemini",
    "deepseek": "deepseek",
    "openrouter": "openrouter",
    "groq": "groq",
    "mistral": "mistral",
    "xai": "xai",
    "together": "together",
    "together_ai": "together",
    "fireworks": "fireworks",
    "fireworks_ai": "fireworks",
    "ollama": "ollama",
}

CONTAINER_REPORT_PATH = "/logs/agent/arh_report.json"
CONTAINER_PROMPT_PATH = "/tmp/arh_instruction.txt"


def parse_provider_and_model(model_name: str | None, explicit_provider: str | None = None) -> tuple[str, str]:
    """Split Harbor's `provider/model` identifier into ARH `(provider_id, model_id)`."""
    raw = (model_name or "").strip()
    if explicit_provider and explicit_provider.strip():
        prov = explicit_provider.strip()
        if "/" in raw:
            prefix, rest = raw.split("/", 1)
            if PROVIDER_ALIASES.get(prefix.lower()) == prov.lower() or prefix.lower() == prov.lower():
                return prov, rest
        return prov, raw

    if "/" in raw:
        prefix, rest = raw.split("/", 1)
        mapped = PROVIDER_ALIASES.get(prefix.lower())
        if mapped:
            # OpenRouter keeps `vendor/model` in the model identifier after `openrouter/`
            return mapped, rest
        # Unknown 2-part prefix with openrouter key -> openrouter
        if os.environ.get("OPENROUTER_API_KEY"):
            return "openrouter", raw
        return prefix.lower(), rest

    low = raw.lower()
    if low.startswith("claude"):
        return "anthropic", raw
    if low.startswith(("gpt-", "o1", "o3", "o4", "codex")):
        return "openai", raw
    if low.startswith("gemini"):
        return "gemini", raw
    if low.startswith("deepseek"):
        return "deepseek", raw
    return (explicit_provider or "openai"), raw


class ArhAgent(BaseInstalledAgent):
    """Harbor installed-agent adapter running `arh run --auto-approve` inside task containers."""

    SUPPORTS_ATIF: bool = False

    def __init__(
        self,
        logs_dir: Path,
        model_name: str | None = None,
        mode: str = "auto",
        tools: str | None = None,
        memory: str = "on",
        memory_holdout: float | str | None = None,
        skills: str = "on",
        persist: bool | str = False,
        max_turns: int | str | None = None,
        provider: str | None = None,
        binary_path: str = "arh",
        prebuilt_url: str | None = None,
        repo_url: str = "https://github.com/nagaraj-giri/Agentic-Recursive-Harness.git",
        git_rev: str | None = None,
        workdir: str | None = None,
        **kwargs: Any,
    ) -> None:
        super().__init__(logs_dir=logs_dir, model_name=model_name, **kwargs)
        self.mode = mode.strip().lower() if mode else "auto"
        if self.mode not in ("auto", "freehand", "structured"):
            raise ValueError(f"Invalid ARH mode '{self.mode}'; expected auto|freehand|structured")
        self.tools = tools.strip().lower() if tools else None
        self.memory = memory.strip().lower() if memory else "on"
        self.memory_holdout = float(memory_holdout) if memory_holdout is not None else None
        self.skills = skills.strip().lower() if skills else "on"
        self.persist = str(persist).lower() in ("1", "true", "yes", "on")
        self.max_turns = int(max_turns) if max_turns is not None else None
        self.explicit_provider = provider
        self.binary_path = binary_path
        self.prebuilt_url = prebuilt_url
        self.repo_url = repo_url
        self.git_rev = git_rev
        self.workdir = workdir

    @staticmethod
    def name() -> str:
        return "arh"

    def version(self) -> str | None:
        return "0.1.0"

    @property
    def _install_agent_template_path(self) -> Path:
        return Path(__file__).parent / "install-arh.sh.j2"

    @property
    def _template_variables(self) -> dict[str, Any]:
        variables: dict[str, Any] = {"repo_url": self.repo_url}
        if self.prebuilt_url:
            variables["prebuilt_url"] = self.prebuilt_url
        if self.git_rev:
            variables["git_rev"] = self.git_rev
        return variables

    def build_env(self) -> dict[str, str]:
        """Construct container environment variables for API auth and A/B harness controls."""
        env: dict[str, str] = {"ARH_AUTO_APPROVE": "1"}
        for key in FORWARDED_API_KEYS:
            val = os.environ.get(key)
            if val:
                env[key] = val
        # Alias GOOGLE_API_KEY -> GEMINI_API_KEY if only GOOGLE_API_KEY is set
        if "GEMINI_API_KEY" not in env and "GOOGLE_API_KEY" in env:
            env["GEMINI_API_KEY"] = env["GOOGLE_API_KEY"]

        if self.tools:
            env["ARH_TOOLS"] = self.tools

        if self.memory in ("off", "0", "false", "none"):
            env["ARH_MEMORY_RECALL"] = "off"
        elif self.memory == "holdout":
            env["ARH_MEMORY_RECALL"] = "on"
            env["ARH_MEMORY_HOLDOUT"] = str(self.memory_holdout if self.memory_holdout is not None else 0.5)
        else:
            env["ARH_MEMORY_RECALL"] = "on"
            if self.memory_holdout is not None:
                env["ARH_MEMORY_HOLDOUT"] = str(self.memory_holdout)

        if self.skills in ("off", "0", "false", "none"):
            env["ARH_SKILLS"] = "off"
        else:
            env["ARH_SKILLS"] = "on"

        if self.max_turns is not None:
            env["ARH_MAX_TURNS"] = str(self.max_turns)

        return env

    def build_shell_command(self, instruction: str, report_path: str = CONTAINER_REPORT_PATH) -> str:
        """Stage `instruction` via base64 to avoid shell-quoting bugs, then invoke `arh run`."""
        b64 = base64.b64encode(instruction.encode("utf-8")).decode("ascii")
        provider_id, model_id = parse_provider_and_model(self.model_name, self.explicit_provider)

        cmd_parts: list[str] = [shlex.quote(self.binary_path)]
        if not self.persist:
            cmd_parts.append("--no-persist")
        if self.workdir:
            cmd_parts.extend(["-C", shlex.quote(self.workdir)])
        if provider_id:
            cmd_parts.extend(["--provider", shlex.quote(provider_id)])
        if model_id:
            cmd_parts.extend(["--model", shlex.quote(model_id)])
        cmd_parts.extend(["--mode", shlex.quote(self.mode)])

        cmd_parts.extend([
            "run",
            "--auto-approve",
            "--prompt-file",
            shlex.quote(CONTAINER_PROMPT_PATH),
            "--report",
            shlex.quote(report_path),
        ])
        if self.skills in ("off", "0", "false", "none"):
            cmd_parts.append("--no-skills")

        arh_cli = " ".join(cmd_parts)
        log_dir = shlex.quote(str(Path(report_path).parent))
        return (
            f"mkdir -p {log_dir} && "
            f"printf '%s' '{b64}' | base64 -d > {shlex.quote(CONTAINER_PROMPT_PATH)} && "
            f"{arh_cli} 2>&1 | tee /logs/agent/arh_stdout.txt"
        )

    def create_run_agent_commands(self, instruction: str) -> list[ExecInput]:
        """Harbor `ExecInput` hook compatibility (Harbor 0.1.x / Terminal-Bench)."""
        return [
            ExecInput(
                command=self.build_shell_command(instruction),
                cwd=self.workdir,
                env=self.build_env(),
            )
        ]

    async def install(self, environment: Any) -> None:
        """Harbor 0.2+ async container installation lifecycle hook."""
        # Prefer BaseInstalledAgent template installer if parent implements it
        parent_install = getattr(super(), "install", None)
        if callable(parent_install):
            await parent_install(environment)
            return
        script = self._install_agent_template_path.read_text(encoding="utf-8")
        # Strip simple Jinja blocks when executed directly without Jinja rendering
        lines = [ln for ln in script.splitlines() if not ln.strip().startswith("{%")]
        await self.exec_as_agent(environment, command="\n".join(lines))

    async def run(self, instruction: str, environment: Any, context: AgentContext) -> None:
        """Harbor 0.2+ async task execution lifecycle hook."""
        parent_run = getattr(super(), "run", None)
        if callable(parent_run) and hasattr(super(), "create_run_agent_commands"):
            await parent_run(instruction, environment, context)
            return
        await self.exec_as_agent(
            environment,
            command=self.build_shell_command(instruction),
            env=self.build_env(),
        )
        self.populate_context_post_run(context)

    def populate_context_post_run(self, context: AgentContext) -> None:
        """Read `/logs/agent/arh_report.json` (mapped to `self.logs_dir / 'arh_report.json'`) into Harbor's `AgentContext`."""
        report_file = Path(self.logs_dir) / "arh_report.json"
        if not report_file.is_file():
            return
        try:
            data = json.loads(report_file.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            return

        context.n_input_tokens = int(data.get("input_tokens", 0))
        context.n_cache_tokens = int(data.get("cached_input_tokens", 0))
        context.n_output_tokens = int(data.get("output_tokens", 0))
        cost = data.get("cost_usd")
        if cost is not None:
            context.cost_usd = float(cost)

        meta = dict(context.metadata or {})
        meta.update({
            "schema_version": data.get("schema_version"),
            "status": data.get("status"),
            "ok": data.get("ok"),
            "provider": data.get("provider"),
            "model": data.get("model"),
            "mode_requested": data.get("mode_requested"),
            "mode_resolved": data.get("mode_resolved"),
            "tool_profile": data.get("tool_profile"),
            "sandbox": data.get("sandbox"),
            "turns_used": data.get("turns_used"),
            "tool_calls_made": data.get("tool_calls_made"),
            "parallel_batches": data.get("parallel_batches"),
            "pruned_count": data.get("pruned_count"),
            "cache_hit_ratio": data.get("cache_hit_ratio"),
            "elapsed_ms": data.get("elapsed_ms"),
            "hit_turn_limit": data.get("hit_turn_limit"),
            "memory_recall_enabled": data.get("memory_recall_enabled"),
            "skills_enabled": data.get("skills_enabled"),
        })
        context.metadata = meta
