"""Minimal stdio JSON-RPC driver for `figcraft-cli mcp` (protocol 2025-06-18).

Usage as a library:
    with FigCraft() as fc:
        fc.call_tool("figcraft", {...})
"""
import json
import os
import subprocess
import sys

CLI = r"C:\Program Files\ArtCraft\FigCraft\figcraft-cli.exe"
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
# FigCraft files and PNG exports are local-only (git-ignored): development/launcher-ui/.
UI_ROOT = os.path.abspath(os.path.join(ROOT, "..", "..", "development", "launcher-ui"))


class FigCraft:
    def __init__(self, roots=(ROOT, UI_ROOT), log=None):
        args = [CLI, "mcp"]
        for r in roots:
            args += ["--automation-read-root", r, "--automation-write-root", r]
        self.proc = subprocess.Popen(
            args,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, encoding="utf-8", bufsize=1,
        )
        self.next_id = 0
        self.log = log

    def __enter__(self):
        self.request("initialize", {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "design-driver", "version": "0.1.0"},
        })
        self.notify("notifications/initialized", {})
        return self

    def __exit__(self, *exc):
        try:
            self.proc.stdin.close()
        except OSError:
            pass
        try:
            self.proc.wait(timeout=20)
        except subprocess.TimeoutExpired:
            self.proc.kill()

    def notify(self, method, params):
        self.proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": method, "params": params}) + "\n")
        self.proc.stdin.flush()

    def request(self, method, params):
        self.next_id += 1
        rid = self.next_id
        self.proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": rid, "method": method, "params": params}) + "\n")
        self.proc.stdin.flush()
        while True:
            line = self.proc.stdout.readline()
            if not line:
                err = self.proc.stderr.read()
                raise RuntimeError("figcraft mcp closed: " + err)
            msg = json.loads(line)
            if msg.get("id") == rid:
                if "error" in msg:
                    raise RuntimeError(json.dumps(msg["error"]))
                return msg["result"]

    def call_tool(self, name, args):
        res = self.request("tools/call", {"name": name, "arguments": args})
        if res.get("isError"):
            raise RuntimeError(f"{name} {json.dumps(args)[:300]} -> {json.dumps(res)[:800]}")
        return res


def export_png(figfile, page, out_dir, scale=1, roots=(ROOT, UI_ROOT)):
    """Export every top-level frame of a page as PNG with the FigCraft command line (headless).

    The built-in fonts are used, so the images are the same on every machine. Returns the files written."""
    os.makedirs(out_dir, exist_ok=True)
    args = [CLI, "--no-system-fonts", "export", figfile, "--page", page, "--out", out_dir, "--format", "png",
            "--scale", str(scale)]
    for r in roots:
        args += ["--automation-read-root", r, "--automation-write-root", r]
    res = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", timeout=600)
    if res.returncode != 0:
        raise RuntimeError("figcraft-cli export failed: " + res.stderr[-800:])
    return sorted(os.listdir(out_dir))


if __name__ == "__main__":
    with FigCraft() as fc:
        tools = fc.request("tools/list", {})
        for t in tools["tools"]:
            print(t["name"], "-", (t.get("description") or "")[:300].replace("\n", " "))
            print("   ", json.dumps(t.get("inputSchema"))[:600])
