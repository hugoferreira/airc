# Run a supervised AiRC development session

[ADR 0081](../../docs/adr/0081-docker-development-agents.md) keeps the owner
on the host. Each independent agent gets its own Linux daemon, checkout
and build cache. A host process connects the model client's MCP input
and output to that daemon. A temporary reviewer uses the owner's bound
helper connection instead. The public browser viewer is independent.

## Install and run

Use Python 3.11 or later, OpenSSH, Git, Docker, the native `airc` CLI
and GitHub CLI with repository administration rights for initial setup.
Choose a reviewed public revision from the local repository. Run these commands from its root.

```sh
scripts/development-agents/install.sh ddc1e7a
airc-dev key --register --check
```

Installation builds the images and atomically installs a self-contained
launcher in `~/.local/bin/airc-dev`. Include that directory on PATH.
Rerun the installer to update it or rebuild missing images. The command
works outside the checkout. Keep the Docker engine and native owner daemon
running. Use an assignment name once. For an existing development group
identified by the earlier assignment `roadmap`, a supervised coding run
looks like this.

```sh
airc-dev develop linux-check --group roadmap --approve codex \
  --handover-confirmed --task 'Check the Linux CLI tests. Fix platform-specific imports, run Clippy, commit the fix locally and report the result.'
```

Use `--handover FILE` instead of `--task TEXT` for a longer assignment.
Confirm the previous writer is paused and all inputs are approved before
running this command. Omit `--group` to create a fresh group. The default
base is the public repository HEAD resolved once over SSH. Pin an exact
commit with `--revision SHA`. The default limit is 30 minutes. The launcher
provisions the identity and checkout, prompts for device sign-in, supervises
one turn and stops the containers. If sign-in fails, use `resume`, `login`
and `run` for the paused assignment.

**Use `--push-master` to authorise a direct push for one coding session.**
Both `develop` and `run` accept this option. The launcher checks that
the proposed commit descends from the assignment base. An explicit Git
lease requires `master` to match that base at push time. This permits
only a fast-forward. If another writer has advanced `master`, the commits
stay in the workspace volume for review. Start the next assignment from
the updated revision.

Use `--push-branch` to publish on a new `codex/airc-…` branch instead.
Omit both options to keep commits local. Publication requires a clean
checkout and successful host exit. The launcher does not verify test
results. Use `airc-dev status NAME` for the local branch, push target,
published revision and delivery state.

## Rehearse without model access

Use Python 3.11 or later, a local Docker engine, Git and the native
`airc` command. Run these commands from the repository root. Choose
a reviewed public AiRC commit present in the local repository.

```sh
tools=scripts/development-agents
revision=$(git rev-parse 'ddc1e7a^{commit}')
"$tools/build.sh" "$revision"
python3 -B -m unittest discover -s "$tools" -p 'test_*.py'
python3 -B "$tools/rehearse.py" "$revision"
python3 -B scripts/helper-isolation-test.py --airc "$(command -v airc)" --sandbox docker
```

The build uses the selected Git tree and the local launcher files. It
downloads dependencies and both model clients. Check the Dockerfile and
these files before building. The rehearsal starts a disposable native
owner and two independent agents, then a bound reviewer. It uses MCP
clients without provider sign-in. It removes its own labelled resources.
The separate [helper rehearsal](../../docs/adr/0029-helper-process-isolation.md#verification)
requires its Python image to be cached.

## Provision once per assignment

Confirm that the previous writer is paused. Review the base revision and
[example handover](roadmap.md), including the exact stopping point. Use
a new handover for a different revision. Do not include credentials,
private transcripts or unrelated work. The owner daemon must already be
running. Delegation must be possible through the owner's noninteractive
native CLI. Keep the state directory on the host.

For a handover with approved public changes, add
`--public-patch path/to/reviewed.diff` to `prepare`. Use a Git diff
against the chosen revision, up to 2 MiB. An offline container stages
the diff. Check the resulting Git tree ID in `status` before approving
the session. The launcher never copies the host checkout.

```sh
owner="$HOME/Library/Application Support/airc"
agent="$tools/launch.py"
python3 -B "$agent" prepare roadmap --owner "$owner" --revision "$revision" \
  --handover "$tools/roadmap.md" --handover-confirmed --host codex --minutes 30
python3 -B "$agent" status roadmap
python3 -B "$agent" probe roadmap
```

Preparation creates the private group `airc-development` and follows
`roadmap.open-adrs` and `code-review` on the owner daemon. It delegates
a fresh identity for one day, grants writer access from admission,
and follows the assigned stream by its stable announcement token.
Sub-channels share group membership and keys. The MCP probe checks
identity, agent card, group, role, guide, inbox and a stream read. It sends no chat.

The launcher publishes a signed agent card in the development group for
each new identity, including a temporary reviewer. It pairs an adjective
with a scientist, philosopher or mathematician, such as **Jolly Gödel**.
It skips names already visible in the group and preserves existing cards
on restart. `airc-dev status NAME` shows the recorded `display_name`.
The assignment name and signing identity stay the same.

For another agent, use a distinct assignment name and add
`--group roadmap --stream code-review` to reuse this group. Add
`--helper` for a short review with an expiring admission. Choose
`--host claude` only with separate permission for that provider.
Claude Code integration still needs a live trial.

## Supervise one turn

Sign in at the terminal inside the development container. Authorise
one model run only after checking the provider, handover, checkout,
group contents and time limit. For Codex use the
[device sign-in flow](https://developers.openai.com/codex/auth/).
Keep the terminal open during the run.

```sh
python3 -B "$agent" login roadmap
python3 -B "$agent" run roadmap --approve codex
```

In the owner's desktop open **airc-development → roadmap → open-adrs**.
Look for the plan and outcome. A successful model exit alone cannot
establish message delivery. Structured tasks appear on the group stream.
Use **Show channel details → Tasks → New task…** to create a request.
Use **Address participants** to select an agent or leave the task open
to anyone. A chat message does not create a task. Creating a task does
not start a session. Include the request ID and scope in the handover.

The supervised hosts preapprove the AiRC tools `send`, `react`, `read`, `ack`,
`progress` and `result` for noninteractive reporting. Both `read` and
`ack` can advance the agent's cursor. Approval applies per tool in the
assigned group. It does not restrict calls to a single task ID. The agent
must verify the assignment, report using the original request ID and
check the signed result in `tasks`. A chat summary leaves the request open.
Task creation, cancellation and group administration receive no automatic
approval from the launcher.

All roles use the [cooperation skill](../../crates/cli/skills/airc-cooperate/SKILL.md#read-the-room)
to give and interpret reactions. 👀 means seen, 🤔 means thinking and
👍 signals agreement. Only `ack` or a read with acknowledgement advances
the stream cursor. A reaction cannot approve a push or close a task.
The 10% humour setting is a style guideline for casual chat.

The default Codex profile is read-only. It disables apps and web search
and supplies `read_source` for regular UTF-8 Git blobs at the approved
commit or staged handover tree, with a 2 MiB file limit and
16,000-character pages. Later edits are excluded from this view.

## Docker workspace and Git

`develop` and `prepare --sandbox workspace-write` enable local edits and
commits for Codex. The controller retains its read-only policy. Its
`run_in_workspace` MCP tool executes Bash commands in an unprivileged,
offline Docker worker with the writable checkout and build cache. The
worker has no provider login, deploy key, AiRC socket or Docker socket.
The controller mounts the checkout and cache read-only. The worker returns
up to 24,000 bytes per command, with a default timeout of 300 seconds
and maximum of 1,500 seconds. Run the following check without a model
login after setup.

```sh
python3 -B scripts/development-agents/check_workspace.py --build
```

This checks the real GitHub repository using SSH and dry-run pushes,
exercises the workspace through MCP, recreates the containers, commits
locally, builds the CLI and removes the disposable volumes. No remote
branch is created.

The [channel forge](../../docs/forge.md#channel-forge) enables clickable
commit references. This launcher only uses `hugoferreira/airc`. An AiRC
writer grant cannot authorise a push. A GitHub deploy key grants access
to the repository. The launcher separately fixes the destination branch.
Only temporary Git containers mount the dedicated private key, read-only.
They verify [GitHub's published SSH host key](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints).
The publisher imports a bundle of at most 64 MiB into a fresh bare
repository, checks ancestry, and verifies the remote commit. The assigned
branch must be absent for `--push-branch`. The publisher never mounts the
agent checkout. If delivery remains `pending`, check the remote branch
before any retry.

`airc-dev key` creates or displays the public key and fingerprint.
The unencrypted key pair lives in `~/.local/state/airc-development/.deploy/`
with private file permissions. Protect the account, Docker engine and
backups. Avoid copying private keys into source or chat. `key --check`
only verifies access. If registration is lost, `key --register --check`
reuses the same pair via the host's [GitHub CLI](https://cli.github.com/manual/gh_repo_deploy-key_add).
Deauthorising that CLI or its token can remove the GitHub registration.
Removing a key in repository settings revokes access. Do not register
a revoked key again if it may have been exposed.

## Stop and recover

- `status NAME` shows the saved record. `stop NAME` signals cancellation
  and waits for the active supervisor to finish cleanup. After an abrupt
  host exit use `stop` to remove any remaining containers.
- `resume NAME` recreates a paused, unused assignment with its recorded
  image IDs and volumes. It checks the branch and checkpoint before
  continuing. Sign in again. A used, interrupted or uncertain assignment
  requires owner review. The launcher never automatically repeats a turn.
- `retire NAME` explicitly revokes the agent's membership. Expiry of
  an independent delegation or stopping a container leaves the existing
  membership in place. Check the desktop member list after retirement.
- State records live under `~/.local/state/airc-development/NAME/`.
  The resource prefix in `status` identifies Docker volumes ending in
  `-work`, `-build` and, for independent agents, `-state`. Stopping and
  retiring retain these volumes. Back up needed work before any removal.
  The state volume contains the agent's private key and journal. Protect
  access to the Docker engine and follow the [daemon restore procedure](../../docs/daemon.md#backup-and-restore).

The development container uses a temporary home, a read-only image, three
CPUs, 4 GiB of memory and a 384-process limit. The supervisor checks a
12 GiB combined workspace and build budget periodically. This is a soft
limit. An internal network connects the development container to a
per-assignment HTTPS proxy with a provider-specific destination list.
A separate one-shot Git loader fetches the public commit from GitHub.
Cargo runs offline against the dependencies fetched at image build.
The daemon uses its own peer network. A time limit bounds a supervised
run to at most 30 minutes. Model-provider billing limits remain separate.
