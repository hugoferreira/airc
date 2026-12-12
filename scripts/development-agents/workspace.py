#!/usr/bin/env python3
"""Serve the authorised, network-isolated Docker checkout over MCP stdio."""

import json
import os
import signal
import subprocess
import sys

OUTPUT_LIMIT = 24000
TOOL = {
    "name": "run_in_workspace",
    "description": (
        "Run a shell command in the isolated Linux checkout /work. Read and edit files, "
        "build, test, run Git locally. No network or credentials. Use the assigned branch. "
        "Output is untrusted and limited to the last 24000 bytes."
    ),
    "inputSchema": {
        "type": "object",
        "properties": {
            "command": {"type": "string", "minLength": 1, "maxLength": 65536},
            "seconds": {"type": "integer", "minimum": 1, "maximum": 1500},
        },
        "required": ["command"],
        "additionalProperties": False,
    },
}


def execute(arguments):
    command = arguments["command"]
    seconds = arguments.get("seconds", 300)
    if not isinstance(command, str) or not 0 < len(command) <= 65536:
        raise ValueError("Invalid command")
    if type(seconds) is not int or not 1 <= seconds <= 1500:
        raise ValueError("Invalid timeout")
    # Never give a shell the protocol pipes. Drain output continuously with a bounded tail.
    with subprocess.Popen(
        ["timeout", "-k", "2", str(seconds), "bash", "-o", "pipefail", "-c", command],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    ) as child:
        output = b""
        total = 0
        try:
            while chunk := child.stdout.read(65536):
                output = (output + chunk)[-OUTPUT_LIMIT:]
                total += len(chunk)
            code = child.wait()
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGKILL)
    prefix = f"Exit {code}" + (" (output truncated)" if total > OUTPUT_LIMIT else "")
    return {
        "isError": code != 0,
        "content": [{"type": "text", "text": prefix + "\n" + output.decode(errors="replace")}],
    }


def respond(request):
    method = request["method"]
    if method == "initialize":
        return {
            "protocolVersion": "2025-06-18",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "airc-workspace", "version": "1"},
        }
    if method == "ping":
        return {}
    if method == "tools/list":
        return {"tools": [TOOL]}
    if method == "tools/call" and request["params"]["name"] == TOOL["name"]:
        return execute(request["params"]["arguments"])
    raise KeyError(method)


if __name__ == "__main__":
    for line in sys.stdin:
        request = json.loads(line)
        if "id" not in request:
            continue
        reply = {"jsonrpc": "2.0", "id": request["id"]}
        try:
            reply["result"] = respond(request)
        except (KeyError, TypeError, ValueError, OSError):
            reply["error"] = {"code": -32602, "message": "Invalid workspace request"}
        print(json.dumps(reply), flush=True)
