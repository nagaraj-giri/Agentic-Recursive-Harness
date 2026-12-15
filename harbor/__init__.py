"""Harbor custom agent adapter for ARH (Agentic Recursive Harness).

Usage with Harbor CLI (Terminal-Bench 2.0 / SWE-bench Verified):
    harbor run -d terminal-bench@2.0 \\
      -m anthropic/claude-sonnet-4-5 \\
      -a harbor.arh_agent:ArhAgent \\
      --ak mode=freehand

Paired A/B sweeps across Harbor tasks:
    python -m harbor.run_ab --dataset terminal-bench@2.0 \\
      --model anthropic/claude-sonnet-4-5 --axis mode
"""

from .arh_agent import ArhAgent, parse_provider_and_model

__all__ = ["ArhAgent", "parse_provider_and_model"]
