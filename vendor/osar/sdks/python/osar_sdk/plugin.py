"""Decorator-based `osar-plugin/1` stdio plugin builder with automatic JSON Schema inference."""
from __future__ import annotations

import inspect
import json
import sys
from typing import Any, Callable, get_type_hints


def _py_type_to_schema(ann: Any) -> dict[str, Any]:
    if ann is int:
        return {"type": "integer"}
    if ann is float:
        return {"type": "number"}
    if ann is bool:
        return {"type": "boolean"}
    if ann is list or getattr(ann, "__origin__", None) is list:
        return {"type": "array"}
    if ann is dict or getattr(ann, "__origin__", None) is dict:
        return {"type": "object"}
    return {"type": "string"}


def _infer_schema(fn: Callable[..., Any]) -> dict[str, Any]:
    sig = inspect.signature(fn)
    hints = get_type_hints(fn)
    props: dict[str, Any] = {}
    required: list[str] = []
    for pname, param in sig.parameters.items():
        if pname == "principal":
            continue
        props[pname] = _py_type_to_schema(hints.get(pname, str))
        if param.default is inspect.Parameter.empty:
            required.append(pname)
    return {"type": "object", "properties": props, "required": required}


class OsarPlugin:
    def __init__(self, name: str, version: str = "0.1.0") -> None:
        self.name = name
        self.version = version
        self._tools: dict[str, tuple[dict[str, Any], Callable[..., Any]]] = {}

    def tool(self, name: str | None = None, description: str | None = None, risk: str = "read") -> Callable[[Callable[..., Any]], Callable[..., Any]]:
        def decorator(fn: Callable[..., Any]) -> Callable[..., Any]:
            tname = name or fn.__name__
            spec = {
                "name": tname,
                "description": description or (inspect.getdoc(fn) or tname),
                "params": _infer_schema(fn),
                "risk": risk,
            }
            self._tools[tname] = (spec, fn)
            return fn
        return decorator

    def serve(self) -> None:
        for line in sys.stdin:
            line = line.strip()
            if not line:
                continue
            req = json.loads(line)
            rid = req.get("id")
            method = req.get("method", "")
            params = req.get("params") or {}
            try:
                if method == "initialize":
                    res: Any = {"name": self.name, "version": self.version, "tools": [s for s, _ in self._tools.values()], "providers": []}
                elif method == "tools/call":
                    tname = params.get("name", "")
                    if tname not in self._tools:
                        raise KeyError(f"unknown tool {tname}")
                    _, fn = self._tools[tname]
                    args = dict(params.get("args") or {})
                    if "principal" in inspect.signature(fn).parameters:
                        args["principal"] = params.get("principal") or {}
                    out = fn(**args)
                    res = out if isinstance(out, dict) and "ok" in out else {"ok": True, "output": out, "summary": str(out)[:200]}
                elif method == "shutdown":
                    res = {}
                    if rid is not None:
                        print(json.dumps({"jsonrpc": "2.0", "id": rid, "result": res}), flush=True)
                    break
                else:
                    raise ValueError(f"unknown method {method}")
                if rid is not None:
                    print(json.dumps({"jsonrpc": "2.0", "id": rid, "result": res}), flush=True)
            except Exception as exc:  # noqa: BLE001
                if rid is not None:
                    print(json.dumps({"jsonrpc": "2.0", "id": rid, "error": {"code": -32000, "message": str(exc)}}), flush=True)
