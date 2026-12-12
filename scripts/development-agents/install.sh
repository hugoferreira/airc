#!/bin/sh
# Install a self-contained launcher independently of the current checkout.
set -eu
umask 077
cd "$(dirname "$0")"
bin="$HOME/.local/bin"
mkdir -p "$bin"
dest="$bin/airc-dev"
if test -e "$dest" || test -L "$dest"; then
    python3 - "$dest" <<'PY'
from pathlib import Path
import sys
import zipfile
path = Path(sys.argv[1])
if path.is_symlink() or not zipfile.is_zipfile(path):
    sys.exit(f"Refusing to replace {path}")
with zipfile.ZipFile(path) as archive:
    if set(archive.namelist()) != {"__main__.py","launch.py","participant.py","runtime.py","deploy.py"}:
        sys.exit(f"Unrecognised launcher at {path}")
PY
fi
tmp=$(mktemp -d "$bin/.airc-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/src"
cp launch.py participant.py runtime.py deploy.py "$tmp/src/"
cat >"$tmp/src/__main__.py" <<'PY'
import runpy
runpy.run_module("launch", run_name="__main__")
PY
python3 -m zipapp "$tmp/src" -p '/usr/bin/env python3' -o "$tmp/airc-dev"
chmod 700 "$tmp/airc-dev"
"$tmp/airc-dev" --help >/dev/null
./build.sh "${1:-HEAD}"
mv "$tmp/airc-dev" "$dest"
echo "Installed $dest"
