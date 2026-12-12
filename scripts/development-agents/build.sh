#!/bin/sh
# Build only the approved Git tree plus the launcher files, never a local checkout.
set -eu
cd "$(dirname "$0")/../.."
base=$(git rev-parse --verify "${1:-HEAD}^{commit}")
dir=scripts/development-agents
context=$(mktemp)
trap 'rm -f "$context"' EXIT
git archive --add-file="$dir/Dockerfile" --add-file="$dir/bridge.py" --add-file="$dir/workspace.py" --add-file="$dir/github_known_hosts" \
    --add-file=crates/cli/skills/airc-cooperate/SKILL.md \
    --add-file="$dir/probe.py" --add-file="$dir/squid.conf" --add-file="$dir/source.py" \
    "$base" Cargo.toml Cargo.lock crates vendor/iroh > "$context"
for stage in daemon development proxy; do
    docker build --target "$stage" -t "airc-0081-$stage" \
        --label "org.opencontainers.image.revision=$base" - < "$context"
done
