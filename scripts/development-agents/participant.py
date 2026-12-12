"""AiRC provisioning and supervision for the local Docker launcher."""

import hashlib
import json
import subprocess
from contextlib import contextmanager
from pathlib import Path

from runtime import (
    coding,
    container,
    dev,
    locked,
    mount,
    remaining,
    require,
    run,
    wait_for,
    worker,
)

ROOT = Path.home() / ".local" / "state" / "airc-development"
ADJECTIVES = [
    "Sceptical",
    "Bold",
    "Caffeinated",
    "Cheerful",
    "Curious",
    "Daring",
    "Delighted",
    "Dramatic",
    "Earnest",
    "Eccentric",
    "Enthusiastic",
    "Fearless",
    "Grumpy",
    "Happy",
    "Impatient",
    "Jolly",
    "Mischievous",
    "Optimistic",
    "Patient",
    "Perplexed",
    "Pensive",
    "Playful",
    "Puzzled",
    "Quiet",
    "Reluctant",
    "Sad",
    "Sarcastic",
    "Sleepy",
    "Stoic",
    "Surprised",
    "Tenacious",
    "Witty",
]
THINKERS = [
    "Aristotle",
    "Babbage",
    "Bohr",
    "Cantor",
    "Curie",
    "Darwin",
    "Descartes",
    "Dirac",
    "Einstein",
    "Euler",
    "Faraday",
    "Feynman",
    "Franklin",
    "Galileo",
    "Gauss",
    "Gödel",
    "Hopper",
    "Hypatia",
    "Nietzsche",
    "Kant",
    "Kepler",
    "Leibniz",
    "Lovelace",
    "Maxwell",
    "Newton",
    "Noether",
    "Pascal",
    "Plato",
    "Ramanujan",
    "Russell",
    "Socrates",
    "Turing",
]


def agent_name(identity, taken):
    """Pick a stable starting pair and skip names already visible to the owner."""
    used = {name.casefold() for name in taken}
    size = len(ADJECTIVES) * len(THINKERS)
    start = int.from_bytes(hashlib.sha256(identity.encode()).digest(), "big") % size
    for offset in range(size):
        adjective, thinker = divmod((start + offset) % size, len(THINKERS))
        name = f"{ADJECTIVES[adjective]} {THINKERS[thinker]}"
        if name.casefold() not in used:
            return name
    raise RuntimeError("All agent display names are in use")


def cli(prefix, *args):
    return json.loads(run(*prefix, "--json", "--no-input", *args, timeout=8))["result"]


def owner(state, *args):
    return cli(["airc", "--state-dir", state["owner_dir"]], *args)


def node_prefix(state):
    return ["docker", "exec", "-i", state["name"] + "-node", "airc", "--state-dir", "/state"]


def agent(state, *args):
    return cli(node_prefix(state), *args)


def group(directory, name):
    s = {"owner_dir": str(directory)}
    status = owner(s, "daemon", "status")
    require(status["identity"] == status["owner"], "Create the group as its owner")
    s["owner"] = status["identity"]
    s["channel"] = c = owner(s, "channel", "create", name)["channel"]
    parent = owner(s, "subchannel", "create", c, "roadmap")["id"]
    s["streams"] = {
        "roadmap.open-adrs": owner(s, "subchannel", "create", c, "open-adrs", "--parent", parent)[
            "id"
        ],
        "code-review": owner(s, "subchannel", "create", c, "code-review")["id"],
    }
    owner(s, "subchannel", "subscribe", c, *s["streams"].values())
    return s


def provision(state):
    if state.get("helper"):
        admission = owner(
            state,
            "sub",
            "create",
            state["channel"],
            "--role",
            "writer",
            "--kind",
            "agent",
            "--subscribe",
            state["stream"],
        )
        state["identity"] = admission["identity"]
        state["deadline"] = min(state["deadline"], admission["expires_ms"] / 1000)
        return None

    def offline(*args):
        return json.loads(
            container(
                state,
                "init",
                "daemon",
                "--network=none",
                mount(state, "state"),
                command=["airc", "--state-dir", "/state", "--no-input", "--json", *args],
            )
        )["result"]

    identity = offline("init")
    state["identity"] = identity["identity"]
    require(identity["identity"] != state["owner"], "Agent requires its own identity")
    current = offline("identity", "show")
    require(current["contact"] == identity["contact"], "Fresh contact changed")
    claim = owner(
        state,
        "identity",
        "delegate",
        current["contact"],
        "--kind",
        "agent",
        "--expires-days",
        "1",
        "--channel",
        state["channel"],
    )
    state["deadline"] = min(state["deadline"], claim["not_after_ms"] / 1000)
    adopted = offline("identity", "adopt", claim["delegation"])
    check_identity(state, adopted)
    return adopted["contact"]


def check_identity(state, status):
    require(
        status["identity"] == state["identity"]
        and status["owner"] == state["owner"]
        and status["kind"] == "agent",
        "Wrong acting identity or accountable owner",
    )


def membership(state, local=owner):
    members = local(state, "channel", "members", state["channel"])["members"]
    return any(
        m["identity"] == state["identity"]
        and m["owner"] == state["owner"]
        and m["kind"] == "agent"
        and m["role"] == "writer"
        and m["history"] == "new"
        for m in members
    )


def retire(state):
    if "identity" not in state:
        return
    require(owner(state, "daemon", "status")["identity"] == state["owner"], "Owner changed")
    members = owner(state, "channel", "members", state["channel"])["members"]
    for member in members:
        if member["identity"] == state["identity"]:
            check_identity(state, member)
            owner(state, "channel", "revoke", state["channel"], state["identity"])
            break


def ensure_card(state):
    """Publish one group card as the admitted agent, preserving any existing profile."""
    channel, identity = state["channel"], state["identity"]
    helper = state.get("helper")
    root = Path(state["owner_dir"]) if state["fixture"] else ROOT
    with locked(root / ".cards", wait=True):
        remaining(state)
        require(membership(state), "Agent admission unavailable")
        cards = owner(state, "card", "list", channel)["cards"]
        if not helper:
            cards.extend(agent(state, "card", "list", channel)["cards"])
        existing = next((card for card in cards if card["identity"] == identity), None)
        if existing is None:
            name = agent_name(identity, (card["display_name"] for card in cards))
            args = ("card", "set", channel, "--name", name, "--kind", "agent")
            if helper:
                owner(state, *args, "--as", identity)
            else:
                agent(state, *args)
        card = wait_for(lambda: owner(state, "card", "show", channel, identity), seconds=45)
        check_identity(state, card)
        require(card["kind_verified"], "Unverified agent card")
        if existing is None:
            require(card["display_name"] == name, "Agent name changed during publication")
        state["display_name"] = card["display_name"]


def start_node(state, contact=None):
    remaining(state)
    c = state["channel"]
    primary = owner(state, "daemon", "status")
    require(primary["identity"] == state["owner"], "Owner changed")
    require(contact or membership(state), "Agent admission unavailable")
    if state.get("helper"):
        ensure_card(state)
        return
    flags = ["--no-relay"] if state["fixture"] else []
    container(
        state,
        "node",
        "daemon",
        mount(state, "state"),
        "--memory=512m",
        "--cpus=1",
        detached=True,
        command=["airc", "--state-dir", "/state", "daemon", "run", *flags],
    )
    node = wait_for(lambda: agent(state, "daemon", "status"))
    check_identity(state, node)
    if contact:
        require(node["contact"] == contact, "Contact changed before admission")
        owner(state, "channel", "grant", c, contact, "--role", "writer", "--history", "new")
        agent(state, "channel", "join", c)
    agent(state, "peer", "add", primary["addr"])
    wait_for(lambda: membership(state, agent), seconds=45)
    agent(state, "subchannel", "subscribe", c, state["stream"])
    wait_for(lambda: stream_active(state))
    ensure_card(state)


def stream_active(state):
    local = owner if state.get("helper") else agent
    channels = local(state, "subchannel", "list", state["channel"])["subchannels"]
    return any(s["id"] == state["stream"] and not s["archived"] for s in channels)


def verify(state):
    remaining(state)
    require(membership(state), "Owner no longer reports a writer grant")
    if not state.get("helper"):
        check_identity(state, agent(state, "daemon", "status"))
        require(membership(state, agent), "Missing local membership")
    require(stream_active(state), "Assignment no longer active")
    used = worker(state, "du", "-sm", "/work", "/build", timeout=10)
    require(
        sum(int(line.split()[0]) for line in used.splitlines()) < state["disk_mib"],
        "Assignment disk budget exceeded",
    )
    remaining(state)


@contextmanager
def relay(state):
    if state.get("helper"):
        command = ["airc", "--state-dir", state["owner_dir"], "mcp", "--helper", state["identity"]]
    else:
        command = [*node_prefix(state), "mcp"]
    with pipe(state, command):
        yield


@contextmanager
def workspace(state):
    if not coding(state):
        yield
        return
    command = ["docker", "exec", "-i", state["name"] + "-worker", "airc-workspace"]
    with pipe(state, command, workspace=True):
        yield


@contextmanager
def pipe(state, command, workspace=False):
    path = "/tmp/airc-workspace.sock" if workspace else "/tmp/airc-mcp.sock"
    dev(state, "rm", "-f", path)
    listener = ["docker", "exec", "-i", state["name"] + "-dev", "airc-bridge", "listen"]
    if workspace:
        listener.append("workspace")
    with (
        subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server,
        subprocess.Popen(
            listener,
            stdin=server.stdout,
            stdout=server.stdin,
        ) as bridge,
    ):
        server.stdout.close()
        server.stdin.close()
        try:
            wait_for(lambda: dev(state, "test", "-S", path) == "", 5)
            yield
        finally:
            for process in (bridge, server):
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        process.kill()


def probe(state, task=None):
    verify(state)
    with relay(state):
        args = [state[k] for k in ("channel", "stream", "owner", "identity")]
        return dev(state, "airc-probe", *args, *([task] if task else []), timeout=15)
