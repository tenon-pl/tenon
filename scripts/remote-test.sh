#!/bin/sh
# Runs the workspace tests on the remote with the working tree as it is (tracked and untracked files).
# sh scripts/remote-test.sh [CARGO TEST ARGS...]   default: --workspace -- --test-threads=24
# REMOTE_TEST_HOST=USER@HOST names the machine; REMOTE_TEST_PY=1 also runs the Python tests.
set -e
HOST=${REMOTE_TEST_HOST:?set REMOTE_TEST_HOST to USER@HOST}
DIR=tenon-test
ROOT=$(git rev-parse --show-toplevel)
cd "$ROOT"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
cp .git/index "$TMP/index"
GIT_INDEX_FILE="$TMP/index" git add -A -- . ':!**/__pycache__'
TREE=$(GIT_INDEX_FILE="$TMP/index" git write-tree)
git archive --format=tar.gz -o "$TMP/src.tgz" "$TREE"
if ssh "$HOST" 'pgrep -f "[b]ench-shards|[f]ull\.sh|[k]b-run" >/dev/null'; then
  echo "a bench is running on $HOST; not starting the tests" >&2
  exit 1
fi
[ $# -eq 0 ] && set -- --workspace -- --test-threads=24
scp -q "$TMP/src.tgz" "$HOST:$DIR.tgz"
ssh "$HOST" "export PATH=\$HOME/.cargo/bin:\$PATH CARGO_INCREMENTAL=0; mkdir -p $DIR && cd $DIR && find . -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} + && tar xzmf ../$DIR.tgz && rm ../$DIR.tgz && cargo test $*"
if [ -n "$REMOTE_TEST_PY" ]; then
  ssh "$HOST" "export PATH=\$HOME/.cargo/bin:\$PATH; cd $DIR && python3 -I scripts/py-tests.py -q"
fi
