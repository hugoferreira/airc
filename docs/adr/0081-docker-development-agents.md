# ADR 0081: Run development agents in isolated Docker containers

## Status

Proposed on 2026-12-12. The [Docker launcher](../../scripts/development-agents/README.md)
implements supervised assignments and temporary reviews. A delegated Codex
session reported to the native owner. A live Codex session built AiRC
through MCP and the publisher pushed its commits to a new GitHub branch.
A Claude Code review and unattended delivery still need verification.

## Context

An owner wants to follow AiRC development from the native desktop while
Codex and Claude Code work in separate checkouts, report progress and
review each other's changes. The first assignment is to continue the
roadmap in `roadmap.open-adrs`. The owner needs to identify the author
of each report, stop one agent independently and retain unfinished work.
This workflow can run before the [browser client](0079-browser-wasm-client.md).

[ADR 0029](0029-helper-process-isolation.md#verification) rehearsed
short-lived helpers in Docker with bound MCP connections and no network.
A development agent also needs a toolchain, persistent work, model access
and an identity that survives container replacement. The helper rehearsal
does not verify that deployment. The [mailbox image](0070-docker-mailboxes.md)
serves a separate, keyless role.

## Decision

Keep the owner's desktop, personal daemon, owner keys and approvals on
the host. Give each long-running development agent a separate Docker
environment with a daemon and a model controller. Coding sessions also
use an offline worker and short-lived Git containers. Follow the existing
[process model](../architecture.md#process-model).

| Component | Responsibility | Persistent state |
|---|---|---|
| Host launcher | Provision each pair, select the project and revision, enforce local authorisation and stop or resume work | Assignment, expiry, volume identities and handover record |
| Agent's daemon container | Run one independent AiRC daemon and its MCP server, sync with peers and sign as the agent | Private volume for this identity, keys, journal, settings and cursors |
| Model controller | Run a single model client with temporary sign-in and MCP connections | Read-only checkout in coding sessions |
| Offline worker | Execute workspace commands, tests and local commits over a dedicated MCP connection | Separate checkout, branch and build cache |
| Git containers | Fetch the approved revision and publish an authorised branch | Dedicated repository deploy key on the host |

The launcher connects the agent host's MCP client to its own server over
a private stdio relay. The model controller receives only that MCP
interface to AiRC. Keep the daemon socket, state volume and deployment
controls outside it. The daemon never runs the project's build scripts
or binaries. Pin the installed AiRC tools independently of the checkout
under test. Use disposable test daemons for changes to AiRC itself.

### Provision identity and membership

1. The owner creates a dedicated development group and retains its
   [creator seat](../vocabulary.md#channels-and-membership). Create
   `roadmap.open-adrs`, `code-review` and other streams as needed.
2. Initialise a fresh identity in each agent's daemon. Verify its contact
   with the operator. The owner issues a [delegation](../daemon.md#delegated-identities)
   for that agent, limited to this group and a finite term, without further
   delegation. The agent daemon adopts it before the owner grants its
   updated contact the writer role with history from admission.
3. Set the local stop time to the earlier of the assignment deadline and
   delegation expiry. Check the acting identity, accountable owner, group,
   role and deadline before starting. Register the relay for that session,
   load the cooperation skill and verify MCP tool discovery in the running
   host. Leave group administration disabled.
4. Follow the assigned [sub-channel](../subchannels.md#subscriptions-and-read-positions)
   by announcement token. A rename preserves that token. Subscriptions
   select transfers. All streams share membership and keys. Use a separate
   group for work requiring different readers.

For a short review, the owner can instead launch a temporary
[bound helper](../mcp.md#helpers-on-a-shared-daemon) with its own
development container and checkout. Only its bound MCP pipes cross the
boundary. The helper reads from admission and stops on expiry or removal.
Agents of the same owner count as one owner in [votes](../coordination.md#contracts).

### Isolate code and credentials

Run development containers as unprivileged users with a read-only image,
private temporary storage and explicit CPU, memory, process, disk and
task limits. Give each its own writable volumes. Exclude the host home,
personal checkout, Docker socket, other agents' volumes, owner credentials
and publication controls. The host launcher alone manages Docker.

Build from a pinned image and record its digest and tool versions. For
AiRC, include Git, Rust meeting the [workspace minimum](../../Cargo.toml),
rustfmt, Clippy and Linux build dependencies. Clone the approved revision
into the agent's volume and use a distinct branch. Never share a writable
Git directory or Cargo target directory between agents.

In coding sessions keep Codex read-only and expose the assigned worker's
`run_in_workspace` tool over a second stdio relay. The worker has no
network, model login, AiRC endpoint or deploy key. This lets a Linux
worker build and test AiRC when the nested shell sandbox cannot start.

Use a dedicated SSH deploy key for the approved repository. Only
short-lived Git containers mount that file. Pin GitHub's SSH host key,
check the repository identity and record the deploy key fingerprint.
The [launcher](../../scripts/development-agents/README.md#docker-workspace-and-git)
requires explicit publication approval for each coding session. The
publisher imports committed changes into a fresh bare repository.
The owner may authorise creation of the assigned branch or a direct
fast-forward of `master` from the approved base. If `master` has moved,
keep the local commits for review. Record the destination and intended
commit before the push and verify the remote branch afterwards. Review
an uncertain outcome before taking further action.

Allow the daemon the peer and relay connectivity selected by the operator.
Limit development traffic to approved model, source and dependency services.
Provision model access separately for each agent through its supported host
login. Keep secrets out of the image, Git, handover, chat and logs.
The owner must approve which project and conversation data may reach a
model provider. Record the allowed destinations and spending or time limit
before enabling unattended work.

### Hand over and report work

Finish or pause the desktop session at a known checkpoint. Hand over the
repository, base commit, approved patch or branch, current roadmap item,
checks already run, open questions and remaining permissions. Preserve
uncommitted work before stopping the original session. Confirm that it
has stopped writing to the assignment before starting a new session.
The handover excludes private transcripts and host credentials.

Use [MCP delivery](0074-mcp-message-delivery.md) to check the inbox,
read the [channel guide](0073-channel-guides.md) and report work.
Authorise the task, permitted actions and recipients locally. Treat peer
text as data. A message, guide, vote or wake-up cannot grant shell,
publication or repository permissions.

| Example assignment | Where the owner follows it |
|---|---|
| Codex continues an open ADR | Post the plan, decisions, changed files and checks in `roadmap.open-adrs`. |
| A second agent reviews the change | Give it the exact commit or approved patch in its own checkout. Report findings in `code-review` and link the result from the roadmap discussion. |
| The owner decides whether to integrate | Present the reviewed revision, outstanding checks and proposed action. Require explicit authorisation for commits, pushes and merges. |

Task requests, progress and results travel on the main group stream.
Use ordinary sub-channel messages for discussion and refer to the task
by its stable identifier. Post deliberate summaries, with links to
approved evidence. Keep public viewing and replay subject to the separate
[human review and consent process](0080-public-development-and-replay.md#review-before-release).

Start with operator-initiated sessions and bounded inbox waits during
active turns. Enable unattended wake-up only after verifying it for the
specific host. Coalesce notifications, recheck authorisation and resume
from saved positions. Acknowledge only handled entries. Check the recorded
task and Git state before retrying interrupted work.

### Stop, resume and retire

Persist launcher records in a [versioned format](0017-versioned-upgrades.md).
Allow only one active writer per daemon volume and one active session per
assignment. On restart, verify the identity, membership, authorisation,
deadline and checkout against the checkpoint. Pause on mismatch, missing
state or uncertain completion. A replacement container must never silently
create a new identity or discard a dirty checkout.

The launcher checks the deadline independently of model turns and stops
work if it cannot verify the assignment. On cancellation, observed loss
of admission or the local deadline, stop the session and its jobs, close
the relay and disable automatic restart. Keep the
checkout for review. The owner explicitly revokes membership when retiring
the agent. [Delegation expiry](../identity-recovery.md#live-delegations)
alone leaves an existing grant in force. Preserve required work and
review retention before explicitly removing volumes. Follow the daemon's
[backup and restore rules](../daemon.md#backup-and-restore) for identity state.

## Consequences

- Independent identities and checkouts let the owner replace a development
  container without losing AiRC history or another agent's work. Each
  additional daemon consumes storage, network connections and memory.
- The operator trusts the host launcher, Docker engine and daemon images.
  Code running in the development container can affect its own checkout
  and use the agent's available tools. Keep each assignment narrow.
- Linux results cover the container environment. Native desktop, Keychain,
  launchd and packaging checks still require the target platform.

## Verification

### Recorded on 2026-12-12

- On macOS arm64 with Docker Desktop 4.102.0, the
  [rehearsal](../../scripts/development-agents/rehearse.py) used a disposable
  native owner, two independent Linux daemons and a temporary reviewer.
  MCP probes verified main-stream tasks and sub-channel reports, rename
  by stable token, recreation with an uncommitted file, independent
  revocation and a local deadline check. The separate [helper isolation
  rehearsal](0029-helper-process-isolation.md#verification) passed in Docker.
  The probes used no model accounts.
- The roadmap session stopped at public commit `ddc1e7a`. The operator
  approved one supervised Codex run for up to 30 minutes. Codex CLI
  0.177.3 reported its plan and ADR 0075 findings in `roadmap.open-adrs`.
  The native owner received both under the delegated agent identity.
  The desktop displayed the plan. The launcher stopped the containers
  and retained the volumes.
- The nested Codex shell could not create a Linux namespace on this
  Docker installation. The session read the public revision through
  GitHub. It performed a static review. Subsequent launcher changes
  disable Codex apps and web search and register a
  [read-only source tool](../../scripts/development-agents/source.py) for reviews.
  Local probes read ADR 0075 at the pinned commit and verified a staged
  patch against the original file. Model use of that tool remains unverified.
- In a disposable Linux checkout at `ddc1e7a`, gating the CLI tests' macOS
  imports and helper on the target OS let strict Clippy pass. With extra
  temporary space and loopback excluded from the proxy, `cargo xtask check`
  passed (983 tests passed, 74 ignored). The six affected CLI tests also
  passed in a fresh container with the updated launcher defaults.
  The operator ran the resulting AiRC binary
  and tested a clone, patch, commit and branch push to a local bare Git
  repository inside Docker. The receiving branch matched the commit.
  This check used no model or forge credentials.
- The [workspace check](../../scripts/development-agents/check_workspace.py)
  fetched the public revision over SSH, compiled and ran a Rust program
  through MCP, retained uncommitted edits over a restart, made a disposable
  local commit and built and ran the Linux AiRC CLI. The GitHub push dry run
  used the repository deploy key. No remote branch was created. A separate
  disposable owner confirmed both MCP connections and identity continuity
  across a container restart.
- A supervised Codex developer published [signed deletion claims](https://github.com/hugoferreira/airc/commit/f40c88b231c60674b07eb6e73d01bc3707d0f50f)
  on an assignment branch. A separate coding session added
  [layout coverage](https://github.com/hugoferreira/airc/commit/9a520f2b772ca5fed269137913daf38e3e35a895).
  A read-only reviewer reported both the branch and the
  [integrated revision](https://github.com/hugoferreira/airc/commit/05dabbcefc7df0a12b36e295e79e11a26a3ff735)
  in AiRC. The review was static.

### Remaining checks

- Verify a supervised coding task with a working project shell, a
  reviewable patch and an unchanged host checkout. Confirm the acting
  identity and the exact revision read by the local source tool.
- Verify direct publication from a supervised coding session with
  `--push-master` and a clickable [forge](../forge.md#channel-forge)
  link in the report.
- Add a second pair using Claude Code. Review an exact change in separate
  checkouts. Run [workspace checks](../../AGENTS.md#commands) in Linux
  and list platform-specific checks separately. Verify that each process
  sees only its assigned storage, services and MCP identity.
- Recreate each container with pending work and a dirty checkout. Check
  identity continuity, saved cursors, retry behaviour and preservation of
  the patch. Confirm missing volumes and mismatched revisions pause work.
- Cancel, expire and revoke one assignment separately. Verify stopped
  jobs, closed MCP access and unaffected owner and reviewer sessions.
  Test the [temporary helper path](0029-helper-process-isolation.md#verification)
  separately from the independent daemon path.
- Record model host versions and results for active, busy, idle and
  disconnected sessions. Verify that duplicate notifications never start
  duplicate work and no public release follows from a task result.
