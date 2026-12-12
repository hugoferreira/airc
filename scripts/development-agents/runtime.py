"""Local Docker resources for ADR 0081. Every operation selects one assignment."""

import contextlib
import fcntl
import json
import os
import re
import subprocess
import time
from uuid import uuid4

REPO = "https://github.com/hugoferreira/airc.git"
LABEL = "org.airc.assignment"
LIMITS = [
    "--read-only",
    "--security-opt=no-new-privileges",
    "--cap-drop=ALL",
    "--pids-limit=384",
    # Parallel CLI tests each copy the debug executable into a temporary directory.
    "--tmpfs=/tmp:exec,size=1g,mode=1777",
    "--init",
]
PROVIDERS = {
    "codex": ["auth.openai.com", "chatgpt.com", "api.openai.com", "auth0.openai.com"],
    "claude": ["api.anthropic.com", "platform.claude.com", "claude.ai"],
}


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def run(*args, data=None, timeout=20):
    # Arguments and diagnostics can contain private contact/delegation data.
    try:
        p = subprocess.run(args, input=data, capture_output=True, timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"{args[0]} timed out") from None
    if p.returncode:
        try:
            code = json.loads(p.stdout)["error"]["code"]
        except (ValueError, KeyError, TypeError):
            code = f"exit {p.returncode}"
        raise RuntimeError(f"{args[0]} {args[1]} failed ({code})")
    return p.stdout.decode().strip()


def docker(*args, **kw):
    return run("docker", *args, **kw)


def local_engine():
    uri = docker(
        "context", "inspect", docker("context", "show"), "--format", "{{.Endpoints.docker.Host}}"
    )
    require(
        uri.startswith("unix://") and not os.getenv("DOCKER_HOST"),
        "Select a local Docker context without DOCKER_HOST",
    )


def wait_for(check, seconds=30):
    end = time.monotonic() + seconds
    while True:
        try:
            value = check()
            if value:
                return value
            reason = "condition not met"
        except RuntimeError as e:
            reason = str(e)
        if time.monotonic() >= end:
            raise RuntimeError("Readiness timeout: " + reason)
        time.sleep(0.35)


@contextlib.contextmanager
def locked(directory, *, wait=False):
    directory.mkdir(parents=True, mode=0o700, exist_ok=True)
    with (directory / "lock").open("a") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX | (0 if wait else fcntl.LOCK_NB))
        yield


def save(directory, state):
    path = directory / "record.tmp"
    with path.open("w") as f:
        json.dump(state, f, indent=2)
        f.flush()
        os.fsync(f.fileno())
    path.replace(directory / "record.json")
    fd = os.open(directory, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def load(directory):
    state = json.loads((directory / "record.json").read_text())
    require(state["version"] == 1, "Unsupported launcher record version")
    require(re.fullmatch("airc-dev-[0-9a-f]{16}", state["name"]), "Invalid assignment")
    return state


def images():
    return {
        key: docker("image", "inspect", "airc-0081-" + key, "--format", "{{.Id}}")
        for key in ("daemon", "development", "proxy")
    }


def owned(state, kind, name):
    info = json.loads(docker(kind, "inspect", name))[0]
    labels = info["Config"]["Labels"] if kind == "container" else info["Labels"]
    require((labels or {}).get(LABEL) == state["uid"], "Unexpected Docker resource")
    return info


def allocate(state):
    for suffix in state["volumes"]:
        name = state["name"] + "-" + suffix
        docker("volume", "create", "--label", LABEL + "=" + state["uid"], name)
        owned(state, "volume", name)


def mount(state, suffix):
    name = state["name"] + "-" + suffix
    owned(state, "volume", name)
    return "--mount=type=volume,src=" + name + ",dst=/" + suffix


def container(state, suffix, image, *args, command=(), detached=False, **kw):
    name = state["name"] + "-" + suffix
    mode = ["-d"] if detached else ["--rm", "-i"]
    return docker(
        "run",
        *mode,
        "--name",
        name,
        "--label",
        LABEL + "=" + state["uid"],
        *LIMITS,
        *args,
        state["images"][image],
        *command,
        **kw,
    )


def stop_container(state, suffix):
    name = state["name"] + "-" + suffix
    if docker("ps", "-aq", "--filter", f"name=^/{name}$"):
        owned(state, "container", name)
        docker("stop", "-t", "4", name)
        docker("rm", name)


def stop(state):
    errors = []
    for suffix in ("worker", "dev", "proxy", "node", "source", "patch", "init", "git"):
        try:
            stop_container(state, suffix)
        except RuntimeError as e:
            errors.append(str(e))
    name = state["name"]
    if name in docker("network", "ls", "--format", "{{.Name}}").splitlines():
        owned(state, "network", name)
        docker("network", "rm", name)
    require(not errors, "Incomplete stop: " + ", ".join(errors))


def cleanup_fixture(state):
    require(state["fixture"], "Only disposable fixtures may be removed")
    stop(state)
    for suffix in state["volumes"]:
        name = state["name"] + "-" + suffix
        if name in docker("volume", "ls", "-q").splitlines():
            owned(state, "volume", name)
            docker("volume", "rm", name)


def start_proxy(state):
    name = state["name"]
    docker("network", "create", "--internal", "--label", LABEL + "=" + state["uid"], name)
    docker(
        "create",
        "--name",
        name + "-proxy",
        "--network",
        name,
        "--network-alias",
        "approved",
        "--label",
        LABEL + "=" + state["uid"],
        *LIMITS,
        "--memory=256m",
        "--cpus=0.5",
        "--entrypoint=/bin/sh",
        state["images"]["proxy"],
        "-ec",
        'printf "%s\\n" "$@" > /tmp/destinations; exec squid -N -f /etc/squid/airc.conf',
        "proxy",
        *state["destinations"],
    )
    docker("network", "connect", "bridge", name + "-proxy")
    docker("start", name + "-proxy")
    return [
        "--network",
        name,
        "--env=HTTPS_PROXY=http://approved:3128",
        "--env=HTTP_PROXY=http://approved:3128",
        "--env=https_proxy=http://approved:3128",
        "--env=http_proxy=http://approved:3128",
        "--env=NO_PROXY=localhost,127.0.0.1,::1",
        "--env=no_proxy=localhost,127.0.0.1,::1",
    ]


def dev(state, *args, **kw):
    return docker("exec", "-i", state["name"] + "-dev", *args, **kw)


def coding(state):
    return state.get("sandbox") == "workspace-write"


def worker(state, *args, **kw):
    if not coding(state):
        return dev(state, *args, **kw)
    return docker("exec", "-i", state["name"] + "-worker", *args, **kw)


def start_dev(state, online=False):
    network = start_proxy(state) if online else ["--network=none"]
    storage = [mount(state, "work"), mount(state, "build")]
    limits = [
        "--tmpfs=/home/agent:uid=10001,gid=10001,size=256m",
        "--cpus=3",
        "--memory=4g",
        "--env=CARGO_HOME=/build/cargo",
        "--env=CARGO_PROFILE_DEV_DEBUG=0",
        "--env=CARGO_BUILD_JOBS=2",
    ]
    if coding(state):
        container(
            state,
            "worker",
            "development",
            "--network=none",
            *storage,
            *limits,
            "--env=GIT_AUTHOR_NAME=AiRC development agent",
            "--env=GIT_COMMITTER_NAME=AiRC development agent",
            "--env=GIT_AUTHOR_EMAIL=airc-dev@example.invalid",
            "--env=GIT_COMMITTER_EMAIL=airc-dev@example.invalid",
            detached=True,
            command=["sleep", str(remaining(state))],
        )
        require(worker(state, "git", "rev-parse", "HEAD") == state["base"], "Unexpected base")
        worker(
            state,
            "sh",
            "-ec",
            "test -x /usr/local/bin/airc-workspace && test -w /work && test -w /build",
        )
        storage = [arg + ",readonly" for arg in storage]
    container(
        state,
        "dev",
        "development",
        *network,
        *storage,
        *limits,
        detached=True,
        command=["sleep", str(remaining(state))],
    )
    dev(
        state,
        "sh",
        "-ec",
        r"""
        mkdir -p ~/.agents/skills ~/.claude/skills ~/.codex
        ln -s /opt/airc-cooperate ~/.agents/skills/airc-cooperate
        ln -s /opt/airc-cooperate ~/.claude/skills/airc-cooperate
        printf '%s\n' '[mcp_servers.airc]' 'command = "/usr/local/bin/airc-bridge"' > ~/.codex/config.toml
        printf '%s\n' '{"mcpServers":{"airc":{"command":"/usr/local/bin/airc-bridge"}}}' > ~/mcp.json
    """,
    )
    if coding(state):
        dev(
            state,
            "sh",
            "-ec",
            "cat >> ~/.codex/config.toml",
            data=b"""
[mcp_servers.workspace]
command = "/usr/local/bin/airc-bridge"
args = ["workspace"]
tool_timeout_sec = 1550
[mcp_servers.workspace.tools.run_in_workspace]
approval_mode = "approve"
""",
        )
    elif not state["fixture"] and state["host"] == "codex":
        dev(
            state,
            "sh",
            "-ec",
            "cat >> ~/.codex/config.toml",
            data=(
                '[mcp_servers.source]\ncommand = "/usr/local/bin/airc-source"\n'
                f'args = ["{state.get("tree", state["base"])}"]\n'
            ).encode(),
        )


def checkout(state, *, repo=REPO, transport=()):
    # Only this short-lived loader fetches source. No project code runs here.
    container(
        state,
        "source",
        "development",
        *transport,
        mount(state, "work"),
        mount(state, "build"),
        "--cpus=2",
        "--memory=2g",
        timeout=180,
        command=[
            "sh",
            "-ec",
            """
        git init -q
        git fetch -q --no-tags --depth=1 "$1" "$2"
        test "$(git rev-parse FETCH_HEAD)" = "$2"
        git checkout -q -b "$3" FETCH_HEAD
        cp -R /usr/local/cargo /build/cargo
    """,
            "checkout",
            repo,
            state["base"],
            state["branch"],
        ],
    )


def stage_patch(state, patch):
    """Stage a reviewed public diff before enabling the model network."""
    require(0 < len(patch) <= 2 * 1024 * 1024, "Expected a public diff of at most 2 MiB")
    tree = container(
        state,
        "patch",
        "development",
        "--network=none",
        mount(state, "work"),
        "--cpus=1",
        "--memory=512m",
        data=patch,
        command=["sh", "-ec", "git apply --index --whitespace=error -; git write-tree"],
    )
    require(re.fullmatch("[0-9a-f]{40}", tree), "Expected a staged Git tree")
    state["tree"] = tree


def checkpoint(state):
    require(
        worker(state, "git", "branch", "--show-current") == state["branch"],
        "Branch changed. Review the saved checkout",
    )
    # Include untracked files and staged changes without recording their contents.
    return worker(
        state,
        "python3",
        "-c",
        """
import hashlib, subprocess
h = hashlib.sha256()
def git(*args):
    return subprocess.check_output(['git', *args])
for args in [('rev-parse','HEAD'), ('diff','--binary','HEAD'), ('diff','--cached','--binary')]:
    h.update(git(*args))
for file in sorted(git('ls-files','--others','--exclude-standard','-z').split(b'\\0')):
    if file:
        h.update(file+b'\\0'+git('hash-object','--no-filters','--', file))
print(h.hexdigest())
""",
    )


def remaining(state):
    left = int(state["deadline"] - time.time())
    require(left > 0, "Assignment expired")
    return left


def assignment(base, host, fixture=False):
    require(re.fullmatch("[a-f0-9]{40}", base), "Use a full public commit ID")
    uid = uuid4().hex
    return {
        "version": 1,
        "name": "airc-dev-" + uid[:16],
        "uid": uid,
        "fixture": fixture,
        "base": base,
        "branch": "codex/airc-" + uid[:12],
        "images": images(),
        "host": host,
        "destinations": PROVIDERS[host],
        "volumes": ["state", "work", "build"],
        "phase": "creating",
        "deadline": time.time() + 86400,
        "disk_mib": 12288,
    }
