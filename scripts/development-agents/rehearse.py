#!/usr/bin/env python3
"""Exercise two disposable development agents without provider logins."""

import argparse
import os
import subprocess
import tempfile
import time
from pathlib import Path

from participant import (
    agent,
    group,
    membership,
    owner,
    probe,
    provision,
    retire,
    start_node,
    verify,
)
from runtime import (
    allocate,
    assignment,
    cleanup_fixture,
    dev,
    local_engine,
    require,
    start_dev,
    stop,
    wait_for,
)


def check(state):
    c, sub = state["channel"], state["stream"]
    task = owner(
        state, "task", "request", c, "Check disposable fixture", "--mention", state["identity"]
    )["id"]
    if not state.get("helper"):
        wait_for(lambda: any(t["task"] == task for t in agent(state, "task", "list", c)["tasks"]))
    print(probe(state, task), flush=True)
    wait_for(
        lambda: any(
            t["task"] == task and t["state"] == "succeeded" and t["progress"]
            for t in owner(state, "task", "list", c)["tasks"]
        )
    )
    wait_for(
        lambda: any(
            m.get("text") == f"Fixture reviewed for {task}"
            and m["author"] == state["identity"]
            and m["owner"] == state["owner"]
            for m in owner(state, "message", "history", c, "--sub", sub)["items"]
        )
    )
    print("Main task and sub-channel report received", flush=True)


def trial(state, path):
    state["stream"] = state["streams"][path]
    allocate(state)
    start_node(state, provision(state))
    start_dev(state)
    dev(
        state,
        "sh",
        "-ec",
        'git init -q; git checkout -qb "$1"; echo sample > example',
        "init",
        state["branch"],
    )
    check(state)


def rehearse(base, directory):
    settings = group(directory, "disposable")
    pairs = []
    try:
        for host, path in zip(("codex", "claude"), settings["streams"]):
            s = assignment(base, host, True)
            s.update(settings)
            pairs.append(s)
            trial(s, path)
        first, second = pairs
        owner(first, "subchannel", "rename", first["channel"], first["stream"], "renamed")
        wait_for(
            lambda: any(
                x["id"] == first["stream"] and x["name"] == "renamed"
                for x in agent(first, "subchannel", "list", first["channel"])["subchannels"]
            )
        )
        check(first)
        stop(first)
        start_node(first)
        start_dev(first)
        require(dev(first, "cat", "example") == "sample", "Lost dirty checkout")
        print(probe(first), flush=True)
        owner(first, "channel", "revoke", first["channel"], first["identity"])
        require(not membership(first), "Revocation pending")
        stop(first)
        verify(second)
        helper = assignment(base, "codex", True)
        helper.update(settings, helper=True, volumes=["work", "build"])
        pairs.append(helper)
        trial(helper, "code-review")
        retire(helper)
        require(not membership(helper), "Temporary review still active")
        verify(second)
        second["deadline"] = time.time() - 1
        try:
            verify(second)
        except RuntimeError as e:
            require(str(e) == "Assignment expired", "Unexpected stop reason")
        else:
            raise RuntimeError("Deadline ignored")
        print("PASS: rename, restart, independent revocation, helper and deadline checks")
    finally:
        for state in pairs:
            cleanup_fixture(state)


if __name__ == "__main__":
    os.umask(0o077)
    local_engine()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="airc-test-") as directory:
        prefix = ["airc", "--state-dir", directory]
        subprocess.run([*prefix, "init"], check=True, stdout=subprocess.DEVNULL)
        with subprocess.Popen(
            [*prefix, "daemon", "run", "--no-relay"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        ) as primary:
            try:
                wait_for(lambda: owner({"owner_dir": directory}, "daemon", "status"))
                rehearse(args.base, Path(directory))
            finally:
                primary.terminate()
