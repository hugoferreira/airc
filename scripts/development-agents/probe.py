#!/usr/bin/env python3
"""Exercise the development container's actual stdio registration without a model."""

import json
import subprocess
import sys
from itertools import count

ids = count(1)


def call(method, params, notify=False):
    request = {"jsonrpc": "2.0", "method": method, "params": params}
    if not notify:
        request["id"] = next(ids)
    print(json.dumps(request), file=client.stdin, flush=True)
    if notify:
        return
    for line in client.stdout:
        reply = json.loads(line)
        if reply.get("id") == request["id"]:
            return reply["result"]
    raise RuntimeError("MCP connection closed")


def tool(name, **arguments):
    reply = call("tools/call", {"name": name, "arguments": arguments})
    if reply.get("isError"):
        raise RuntimeError(f"{name} failed")
    return reply["structuredContent"]


def probe(channel, stream, owner, identity, task=None):
    hello = call(
        "initialize",
        {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "airc-development", "version": "1"},
        },
    )
    assert hello["serverInfo"]["name"] == "airc"
    call("notifications/initialized", {}, True)
    names = {t["name"] for t in call("tools/list", {})["tools"]}
    assert {"status", "read", "send", "inbox", "channel_guide", "progress", "result"} <= names
    assert "create_channel" not in names
    status = tool("status")
    assert (status["identity"], status["owner"]) == (identity, owner)
    assert [x["channel"] for x in tool("channels")["channels"]] == [channel]
    members = tool("members", channel=channel)["members"]
    assert any(m["identity"] == identity and m["role"] == "writer" for m in members)
    tool("channel_guide", channel=channel)
    tool("inbox")
    tool("read", channel=channel, sub=stream, limit=1)
    if task:
        tool("progress", channel=channel, task=task, text="Reviewing fixture")
        tool("send", channel=channel, sub=stream, text=f"Fixture reviewed for {task}")
        tool("result", channel=channel, task=task, text="Checks passed", success=True)
    print("MCP identity, membership, guide, inbox and stream verified")


with subprocess.Popen(
    ["airc-bridge"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
) as client:
    try:
        probe(*sys.argv[1:])
    finally:
        client.stdin.close()
