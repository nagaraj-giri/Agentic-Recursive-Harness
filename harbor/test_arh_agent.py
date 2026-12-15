"""Unit tests for ARH's Harbor adapter (`harbor/arh_agent.py`) and A/B runner (`harbor/run_ab.py`)."""

from __future__ import annotations

import base64
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from harbor.arh_agent import AgentContext, ArhAgent, parse_provider_and_model
from harbor.run_ab import build_harbor_cmd, compare_arm_summaries, format_markdown_summary, summarize_harbor_jobs_dir


class ArhHarborAdapterTests(unittest.TestCase):
    def test_provider_and_model_parsing(self) -> None:
        self.assertEqual(parse_provider_and_model("anthropic/claude-sonnet-4-5"), ("anthropic", "claude-sonnet-4-5"))
        self.assertEqual(parse_provider_and_model("openai/gpt-5"), ("openai", "gpt-5"))
        self.assertEqual(parse_provider_and_model("google/gemini-2.5-pro"), ("gemini", "gemini-2.5-pro"))
        self.assertEqual(
            parse_provider_and_model("openrouter/anthropic/claude-sonnet-4"),
            ("openrouter", "anthropic/claude-sonnet-4"),
        )
        self.assertEqual(parse_provider_and_model("claude-opus-4-6"), ("anthropic", "claude-opus-4-6"))
        self.assertEqual(parse_provider_and_model("deepseek-reasoner"), ("deepseek", "deepseek-reasoner"))

    def test_ab_kwargs_translate_to_arh_env_and_safe_base64_command(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            agent = ArhAgent(
                logs_dir=Path(tmp),
                model_name="anthropic/claude-sonnet-4-5",
                mode="freehand",
                tools="lean",
                memory="holdout",
                memory_holdout=0.25,
                skills="off",
                max_turns=90,
            )
            with patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test", "GOOGLE_API_KEY": "g-key"}, clear=False):
                env = agent.build_env()
            self.assertEqual(env["ANTHROPIC_API_KEY"], "sk-ant-test")
            self.assertEqual(env["GEMINI_API_KEY"], "g-key")
            self.assertEqual(env["ARH_TOOLS"], "lean")
            self.assertEqual(env["ARH_MEMORY_RECALL"], "on")
            self.assertEqual(env["ARH_MEMORY_HOLDOUT"], "0.25")
            self.assertEqual(env["ARH_SKILLS"], "off")
            self.assertEqual(env["ARH_MAX_TURNS"], "90")

            tricky_prompt = "Fix bug with 'single quotes', \"double quotes\", $PATH, and `backticks`\nLine 2"
            cmds = agent.create_run_agent_commands(tricky_prompt)
            self.assertEqual(len(cmds), 1)
            cmd_str = cmds[0].command
            expected_b64 = base64.b64encode(tricky_prompt.encode("utf-8")).decode("ascii")
            self.assertIn(expected_b64, cmd_str)
            self.assertIn("--mode freehand", cmd_str)
            self.assertIn("--provider anthropic", cmd_str)
            self.assertIn("--model claude-sonnet-4-5", cmd_str)
            self.assertIn("--auto-approve", cmd_str)
            self.assertIn("--no-skills", cmd_str)
            self.assertIn("--report /logs/agent/arh_report.json", cmd_str)

    def test_populate_context_post_run_backfills_tokens_cost_and_metadata(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            logs_dir = Path(tmp)
            report = {
                "schema_version": "arh.run_report.v1",
                "ok": True,
                "status": "completed",
                "provider": "anthropic",
                "model": "claude-sonnet-4-5",
                "mode_requested": "auto",
                "mode_resolved": "freehand",
                "tool_profile": "lean",
                "sandbox": "host",
                "input_tokens": 18400,
                "cached_input_tokens": 14200,
                "output_tokens": 1600,
                "cost_usd": 0.0425,
                "turns_used": 7,
                "tool_calls_made": 9,
                "parallel_batches": 2,
                "pruned_count": 1,
                "cache_hit_ratio": 0.7717,
                "elapsed_ms": 19300,
                "hit_turn_limit": False,
                "memory_recall_enabled": True,
                "skills_enabled": True,
            }
            (logs_dir / "arh_report.json").write_text(json.dumps(report), encoding="utf-8")
            agent = ArhAgent(logs_dir=logs_dir, model_name="anthropic/claude-sonnet-4-5")
            ctx = AgentContext()
            agent.populate_context_post_run(ctx)

            self.assertEqual(ctx.n_input_tokens, 18400)
            self.assertEqual(ctx.n_cache_tokens, 14200)
            self.assertEqual(ctx.n_output_tokens, 1600)
            self.assertAlmostEqual(ctx.cost_usd or 0.0, 0.0425)
            assert ctx.metadata is not None
            self.assertEqual(ctx.metadata["mode_resolved"], "freehand")
            self.assertEqual(ctx.metadata["tool_profile"], "lean")
            self.assertEqual(ctx.metadata["turns_used"], 7)

    def test_harbor_ab_runner_builds_commands_and_aggregates_results(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            jobs = Path(tmp)
            cmd = build_harbor_cmd(
                "terminal-bench@2.0",
                "anthropic/claude-sonnet-4-5",
                "freehand",
                {"mode": "freehand"},
                jobs,
                n_concurrent=2,
                n_attempts=3,
            )
            self.assertIn("harbor.arh_agent:ArhAgent", cmd)
            self.assertIn("mode=freehand", cmd)

            # Create fake Harbor trial result.json files for Arm A and Arm B
            for arm, rewards in (("structured", {"t1": 1.0, "t2": 0.0}), ("freehand", {"t1": 1.0, "t2": 1.0})):
                for task_id, rew in rewards.items():
                    tdir = jobs / arm / f"trial_{task_id}"
                    tdir.mkdir(parents=True, exist_ok=True)
                    (tdir / "result.json").write_text(
                        json.dumps({
                            "task_name": task_id,
                            "verifier_result": {"rewards": {"reward": rew}},
                            "agent_result": {
                                "n_input_tokens": 1000,
                                "n_cache_tokens": 800,
                                "n_output_tokens": 200,
                                "cost_usd": 0.01,
                            },
                        }),
                        encoding="utf-8",
                    )

            sum_a = summarize_harbor_jobs_dir(jobs / "structured")
            sum_b = summarize_harbor_jobs_dir(jobs / "freehand")
            rep = compare_arm_summaries("mode", "structured", sum_a, "freehand", sum_b)
            self.assertAlmostEqual(rep["lift_pass_rate_pts"], 50.0)
            self.assertEqual(rep["b_wins"], 1)
            self.assertEqual(rep["a_wins"], 0)
            md = format_markdown_summary(rep)
            self.assertIn("+50.0", md)


if __name__ == "__main__":
    unittest.main()
