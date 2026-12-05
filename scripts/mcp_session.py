#!/usr/bin/env python3
"""Drive falcon-mcp from a shell, one call at a time, without an MCP client.

The runtime tools (run_app, interact, reload, ...) keep state in the server
process, so every call must reach the same falcon-mcp. This script starts one
in the background and keeps it alive between shell commands:

    scripts/mcp_session.py start [--bin target/release/falcon-mcp]
    scripts/mcp_session.py call run_app '{"path": "/abs/app", "device": "macos"}'
    scripts/mcp_session.py call interact '{"action": "tap", "find": {"key": "btn_1"}}'
    scripts/mcp_session.py stop

`start` saves the server's first `initialize` response, including its
`instructions` (the intended workflow), to <dir>/init.json, and the tool list
to <dir>/tools.json. Every call is appended to <dir>/calls.log with its time.
The session directory defaults to $FALCON_MCP_SESSION or ./.falcon-mcp-session.

Python 3.8+, standard library only.
"""
import argparse
import hashlib
import json
import os
import socket
import subprocess
import sys
import time

DEFAULT_DIR = os.environ.get("FALCON_MCP_SESSION", ".falcon-mcp-session")


def socket_path(session_dir):
    """A short socket path for the session: Unix socket paths are limited to
    about 104 bytes, which a session directory under a temp folder exceeds."""
    digest = hashlib.sha1(os.path.abspath(session_dir).encode()).hexdigest()[:12]
    return f"/tmp/falcon-mcp-{digest}.sock"


class Server:
    """A falcon-mcp child process spoken to over stdio JSON-RPC."""

    def __init__(self, binary, stderr_path):
        self.proc = subprocess.Popen(
            [binary],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=open(stderr_path, "w"),
            text=True,
            bufsize=1,
        )
        self.next_id = 0
        self.init = self.request(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "mcp_session.py", "version": "1"},
            },
        )
        self.notify("notifications/initialized")

    def notify(self, method):
        self.proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": method}) + "\n")
        self.proc.stdin.flush()

    def request(self, method, params):
        self.next_id += 1
        msg = {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params}
        self.proc.stdin.write(json.dumps(msg) + "\n")
        self.proc.stdin.flush()
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError("falcon-mcp exited")
            reply = json.loads(line)
            if reply.get("id") == self.next_id:
                return reply

    def call(self, tool, args):
        reply = self.request("tools/call", {"name": tool, "arguments": args})
        if "error" in reply:
            return False, reply["error"].get("message", "")
        result = reply["result"]
        parts = []
        for block in result.get("content", []):
            if block.get("type") == "text":
                parts.append(block["text"])
            elif block.get("type") == "image":
                parts.append(f"<image {block.get('mimeType')}, {len(block.get('data', ''))} base64 chars>")
        return not result.get("isError", False), "\n".join(parts)


def serve(args):
    """Run in the background: own the server and answer calls on the socket."""
    os.makedirs(args.dir, exist_ok=True)
    server = Server(args.bin, os.path.join(args.dir, "mcp.err"))
    with open(os.path.join(args.dir, "init.json"), "w") as f:
        json.dump(server.init, f, indent=1)
    with open(os.path.join(args.dir, "tools.json"), "w") as f:
        json.dump(server.request("tools/list", {}), f, indent=1)
    sock_path = socket_path(args.dir)
    if os.path.exists(sock_path):
        os.remove(sock_path)
    listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    listener.bind(sock_path)
    listener.listen(1)
    log = open(os.path.join(args.dir, "calls.log"), "a")
    while True:
        conn, _ = listener.accept()
        with conn, conn.makefile("rw") as stream:
            request = json.loads(stream.readline())
            if request.get("tool") == "__stop__":
                stream.write(json.dumps({"ok": True, "text": "stopped"}) + "\n")
                break
            started = time.time()
            try:
                ok, text = server.call(request["tool"], request["args"])
            except Exception as e:  # report and keep serving
                ok, text = False, repr(e)
            secs = time.time() - started
            log.write(f"=== {request['tool']} {json.dumps(request['args'])} {secs:.2f}s ok={ok}\n{text}\n")
            log.flush()
            stream.write(json.dumps({"ok": ok, "secs": round(secs, 2), "text": text}) + "\n")
    server.proc.stdin.close()
    server.proc.wait(timeout=30)
    listener.close()
    os.remove(sock_path)


def send(session_dir, tool, call_args):
    sock_path = socket_path(session_dir)
    client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        client.connect(sock_path)
    except OSError:
        sys.exit(f"No session at {session_dir}: run `{sys.argv[0]} start` first")
    with client, client.makefile("rw") as stream:
        stream.write(json.dumps({"tool": tool, "args": call_args}) + "\n")
        stream.flush()
        return json.loads(stream.readline())


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--dir", default=DEFAULT_DIR, help="session directory")
    sub = parser.add_subparsers(dest="command", required=True)
    start = sub.add_parser("start", help="start falcon-mcp in the background")
    start.add_argument("--bin", default="falcon-mcp", help="falcon-mcp binary (default: on PATH)")
    sub.add_parser("_serve").add_argument("--bin", default="falcon-mcp")
    call = sub.add_parser("call", help="call one tool and print its result")
    call.add_argument("tool")
    call.add_argument("args", nargs="?", default="{}", help="tool arguments as JSON")
    sub.add_parser("stop", help="stop falcon-mcp (call stop_app first if an app is running)")
    args = parser.parse_args()

    if args.command == "_serve":
        serve(args)
    elif args.command == "start":
        os.makedirs(args.dir, exist_ok=True)
        subprocess.Popen(
            [sys.executable, os.path.abspath(__file__), "--dir", args.dir, "_serve", "--bin", args.bin],
            start_new_session=True,
            stdout=subprocess.DEVNULL,
            stderr=open(os.path.join(args.dir, "session.err"), "w"),
        )
        for _ in range(100):
            if os.path.exists(socket_path(args.dir)):
                break
            time.sleep(0.1)
        else:
            sys.exit(f"falcon-mcp did not start; see {args.dir}/session.err and mcp.err")
        init = json.load(open(os.path.join(args.dir, "init.json")))
        info = init.get("result", {})
        print(f"falcon-mcp {info.get('serverInfo', {}).get('version', '?')} running; session in {args.dir}")
        print(f"Server instructions: {args.dir}/init.json (result.instructions); tools: {args.dir}/tools.json")
    elif args.command == "call":
        reply = send(args.dir, args.tool, json.loads(args.args))
        print(reply["text"])
        sys.exit(0 if reply["ok"] else 1)
    elif args.command == "stop":
        print(send(args.dir, "__stop__", {})["text"])


if __name__ == "__main__":
    main()
