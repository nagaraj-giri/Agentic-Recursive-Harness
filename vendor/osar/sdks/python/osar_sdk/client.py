"""Zero-dependency Python client for OSAR HTTP/SSE API."""
from __future__ import annotations

import json
import urllib.parse
import urllib.request
from typing import Any, Iterator


class OsarClient:
    def __init__(
        self,
        token: str,
        base_url: str = "http://127.0.0.1:7400",
        user: str | None = None,
        project_id: str | None = None,
        timeout: float = 60.0,
    ) -> None:
        self.base_url = base_url.rstrip("/")
        self.token = token
        self.user = user
        self.project_id = project_id
        self.timeout = timeout

    def _headers(self, extra: dict[str, str] | None = None) -> dict[str, str]:
        h = {"Authorization": f"Bearer {self.token}", "Content-Type": "application/json"}
        if self.user:
            h["X-OSAR-User"] = self.user
        if self.project_id:
            h["X-OSAR-Project"] = self.project_id
        if extra:
            h.update(extra)
        return h

    def _req(self, method: str, path: str, body: Any = None) -> Any:
        data = json.dumps(body).encode("utf-8") if body is not None else None
        req = urllib.request.Request(f"{self.base_url}{path}", data=data, headers=self._headers(), method=method)
        with urllib.request.urlopen(req, timeout=self.timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def health(self) -> dict[str, Any]:
        return self._req("GET", "/v1/health")

    def submit_job(
        self,
        text: str,
        agent: str | None = None,
        dry_run: bool = False,
        project_id: str | None = None,
        attachments: list[dict[str, Any]] | None = None,
    ) -> dict[str, Any]:
        payload: dict[str, Any] = {"text": text, "dry_run": dry_run}
        if agent is not None:
            payload["agent"] = agent
        if project_id is not None:
            payload["project_id"] = project_id
        if attachments:
            payload["attachments"] = attachments
        return self._req("POST", "/v1/jobs", payload)

    def get_job(self, job_id: str) -> dict[str, Any]:
        return self._req("GET", f"/v1/jobs/{urllib.parse.quote(job_id)}")

    def reply_job(self, job_id: str, text: str) -> dict[str, Any]:
        return self._req("POST", f"/v1/jobs/{urllib.parse.quote(job_id)}/reply", {"text": text})

    def cancel_job(self, job_id: str) -> dict[str, Any]:
        return self._req("POST", f"/v1/jobs/{urllib.parse.quote(job_id)}/cancel", {})

    def fork_job(self, job_id: str, from_step: int, edit: str | None = None) -> dict[str, Any]:
        payload: dict[str, Any] = {"from_step": from_step}
        if edit is not None:
            payload["edit"] = edit
        return self._req("POST", f"/v1/jobs/{urllib.parse.quote(job_id)}/fork", payload)

    def run_workflow(self, graph: dict[str, Any], state: dict[str, Any] | None = None) -> dict[str, Any]:
        return self._req("POST", "/v1/workflows/run", {"graph": graph, "state": state or {}})

    def list_approvals(self, status: str = "pending") -> list[dict[str, Any]]:
        return self._req("GET", f"/v1/approvals?status={urllib.parse.quote(status)}")

    def decide_approval(self, approval_id: str, approve: bool) -> dict[str, Any]:
        return self._req("POST", f"/v1/approvals/{urllib.parse.quote(approval_id)}", {"approve": approve})

    def list_agents(self) -> list[dict[str, Any]]:
        return self._req("GET", "/v1/agents")

    def usage(self, group: str = "agent") -> dict[str, Any]:
        return self._req("GET", f"/v1/telemetry/usage?group={urllib.parse.quote(group)}")

    def audit(self, limit: int = 100) -> dict[str, Any]:
        return self._req("GET", f"/v1/audit?limit={limit}")

    def subscribe_events(self, job_id: str | None = None) -> Iterator[dict[str, Any]]:
        qs = f"?job={urllib.parse.quote(job_id)}" if job_id else ""
        req = urllib.request.Request(
            f"{self.base_url}/v1/events{qs}",
            headers=self._headers({"Accept": "text/event-stream"}),
            method="GET",
        )
        with urllib.request.urlopen(req, timeout=None) as resp:
            for raw in resp:
                line = raw.decode("utf-8", errors="replace").strip()
                if line.startswith("data:"):
                    data = line[5:].strip()
                    if data:
                        yield json.loads(data)
