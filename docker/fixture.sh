#!/usr/bin/env bash
# End-to-end safety harness. Runs the real binary against disposable fixtures in
# a container filesystem, asserting that "precious" data survives.
#
# Run with: ./docker/run.sh
set -uo pipefail

WORK=/work
rm -rf "$WORK"
mkdir -p "$WORK"

pass=0
fail=0

ok()  { pass=$((pass + 1)); printf '  ok   %s\n' "$1"; }
bad() { fail=$((fail + 1)); printf '  FAIL %s\n' "$1"; }
exists() { [ -e "$1" ] && ok "exists: $1" || bad "missing: $1"; }
absent() { [ ! -e "$1" ] && ok "absent: $1" || bad "STILL PRESENT: $1"; }
contains() {
  if printf '%s' "$2" | grep -q "$1"; then ok "output mentions '$1'"; else bad "output missing '$1'"; fi
}
jsonruns() { printf '\n== %s ==\n' "$1"; }

gitinit() {
  git -C "$1" init -q
  git -C "$1" config user.email harness@example.invalid
  git -C "$1" config user.name "harness"
}

# ---------------------------------------------------------------- fixtures --
# 1. npm workspace: node_modules/@org/ui is a symlink into real source.
mkdir -p "$WORK/precious/packages/ui"
echo 'export const shipit = true;' >"$WORK/precious/packages/ui/index.ts"

mkdir -p "$WORK/project/node_modules/@org"
echo '{"name":"demo","version":"1.0.0"}' >"$WORK/project/package.json"
echo 'module.exports = 1;' >"$WORK/project/node_modules/@org/ui-lib.js"
ln -s "$WORK/precious/packages/ui" "$WORK/project/node_modules/@org/ui"

gitinit "$WORK/project"
printf 'node_modules/\n' >"$WORK/project/.gitignore"
git -C "$WORK/project" add -A
git -C "$WORK/project" commit -qm init

# 2. A committed (tracked) artifact directory -- regenerable-looking, but the
#    contents are only in git history, so deleting them is a data loss.
mkdir -p "$WORK/tracked/node_modules"
echo '{"name":"tracked"}' >"$WORK/tracked/package.json"
echo 'committed artifact payload' >"$WORK/tracked/node_modules/lib.js"
gitinit "$WORK/tracked"
git -C "$WORK/tracked" add -A
git -C "$WORK/tracked" commit -qm init

# 3. A dirty repository with a normal gitignored artifact.
mkdir -p "$WORK/dirty/node_modules"
echo '{"name":"dirty"}' >"$WORK/dirty/package.json"
echo 'module.exports = 2;' >"$WORK/dirty/node_modules/dep.js"
gitinit "$WORK/dirty"
printf 'node_modules/\n' >"$WORK/dirty/.gitignore"
git -C "$WORK/dirty" add -A
git -C "$WORK/dirty" commit -qm init
echo 'uncommitted work' >"$WORK/dirty/scratch.txt"

# ------------------------------------------------------------------ checks --
jsonruns "dry run without --yes must not delete anything"
out=$(devdiskclean --paths "$WORK/project" --skip-global --all --delete)
rc=$?
printf '%s\n' "$out" | sed 's/^/    /'
[ "$rc" -eq 0 ] && ok "dry run exited 0" || bad "dry run exited $rc"
contains "node_modules" "$out"
exists "$WORK/project/node_modules"
exists "$WORK/project/node_modules/@org/ui-lib.js"

jsonruns "gitignored artifact is discovered and deleted"
out=$(devdiskclean --paths "$WORK/project" --skip-global --all --delete --yes)
rc=$?
printf '%s\n' "$out" | sed 's/^/    /'
[ "$rc" -eq 0 ] && ok "delete exited 0" || bad "delete exited $rc"
absent "$WORK/project/node_modules"

jsonruns "C1: symlink target (real source) must survive"
exists "$WORK/precious/packages/ui/index.ts"

jsonruns "C6: committed artifact is held back as High risk"
out=$(devdiskclean --paths "$WORK/tracked" --skip-global --all --delete --yes)
printf '%s\n' "$out" | sed 's/^/    /'
exists "$WORK/tracked/node_modules/lib.js"
contains "High risk" "$out"

jsonruns "--force-risk deletes it"
out=$(devdiskclean --paths "$WORK/tracked" --skip-global --all --delete --yes --force-risk)
printf '%s\n' "$out" | sed 's/^/    /'
absent "$WORK/tracked/node_modules"

jsonruns "dirty repo: artifact is Medium risk but still deletable"
out=$(devdiskclean --paths "$WORK/dirty" --skip-global --all --delete --yes)
printf '%s\n' "$out" | sed 's/^/    /'
absent "$WORK/dirty/node_modules"
exists "$WORK/dirty/scratch.txt"

jsonruns "C2: hardlinked store is not double counted"
mkdir -p "$WORK/hardlink/store"
head -c 100000 /dev/zero >"$WORK/hardlink/store/blob.bin"
ln "$WORK/hardlink/store/blob.bin" "$WORK/hardlink/store/blob-link.bin"
echo '{"name":"hardlink"}' >"$WORK/hardlink/package.json"
mkdir -p "$WORK/hardlink/node_modules"
ln "$WORK/hardlink/store/blob.bin" "$WORK/hardlink/node_modules/blob.bin"
mkdir -p "$WORK/hardlink/node_modules/pkg"
cp "$WORK/hardlink/store/blob.bin" "$WORK/hardlink/node_modules/pkg/copy.bin"
gitinit "$WORK/hardlink"
printf 'node_modules/\n' >"$WORK/hardlink/.gitignore"
git -C "$WORK/hardlink" add -A
git -C "$WORK/hardlink" commit -qm init
out=$(devdiskclean --paths "$WORK/hardlink" --skip-global --all --delete)
printf '%s\n' "$out" | sed 's/^/    /'
# 200 KB of hardlinked data must not be reported as 300 KB.
if printf '%s' "$out" | grep -qi '300'; then bad "hardlinks double counted"; else ok "no double counting"; fi

# ------------------------------------------------------------- tier 2 ---
jsonruns "Tier 2: web build output is found, sources are not"
mkdir -p "$WORK/web/src" "$WORK/web/dist" "$WORK/web/.next/cache"
echo '{"name":"web"}' >"$WORK/web/package.json"
echo 'console.log(1)' >"$WORK/web/src/index.js"
echo 'bundle' >"$WORK/web/dist/bundle.js"
echo 'cache' >"$WORK/web/.next/cache/blob"
out=$(devdiskclean --paths "$WORK/web" --skip-global --all --delete --yes)
printf '%s\n' "$out" | sed 's/^/    /'
absent "$WORK/web/dist"
absent "$WORK/web/.next"
exists "$WORK/web/src/index.js"
exists "$WORK/web/package.json"

jsonruns "Tier 2: .NET bin/obj via extension anchor"
mkdir -p "$WORK/dotnet/src" "$WORK/dotnet/bin/Debug" "$WORK/dotnet/obj"
echo '<Project/>' >"$WORK/dotnet/app.csproj"
echo 'class P {}' >"$WORK/dotnet/src/Program.cs"
echo 'bin' >"$WORK/dotnet/bin/Debug/app.dll"
echo 'obj' >"$WORK/dotnet/obj/app.o"
out=$(devdiskclean --paths "$WORK/dotnet" --skip-global --all --delete --yes)
printf '%s\n' "$out" | sed 's/^/    /'
absent "$WORK/dotnet/bin"
absent "$WORK/dotnet/obj"
exists "$WORK/dotnet/src/Program.cs"

jsonruns "Tier 2: Unity Library (anchor one level down)"
mkdir -p "$WORK/unity/ProjectSettings" "$WORK/unity/Assets" "$WORK/unity/Library/PackageCache"
echo 'm_EditorVersion: 6000.0' >"$WORK/unity/ProjectSettings/ProjectVersion.txt"
echo 'scene' >"$WORK/unity/Assets/Scene.unity"
echo 'imported' >"$WORK/unity/Library/PackageCache/blob"
out=$(devdiskclean --paths "$WORK/unity" --skip-global --all --delete --yes)
printf '%s\n' "$out" | sed 's/^/    /'
absent "$WORK/unity/Library"
exists "$WORK/unity/Assets/Scene.unity"
exists "$WORK/unity/ProjectSettings/ProjectVersion.txt"

jsonruns "B2 regression: an unanchored build/ directory is never touched"
mkdir -p "$WORK/plain/build"
echo 'precious hand-written build script' >"$WORK/plain/build/keep.txt"
out=$(devdiskclean --paths "$WORK/plain" --skip-global --all --delete --yes)
printf '%s\n' "$out" | sed 's/^/    /'
exists "$WORK/plain/build/keep.txt"
contains "No reclaimable space found" "$out"

# ------------------------------------------------------------- tier 1 ---
mkdir -p "$WORK/empty"

jsonruns "Tier 1: global package caches are discovered"
mkdir -p "$HOME/.npm/_cacache/content-v2"
dd if=/dev/zero of="$HOME/.npm/_cacache/content-v2/blob" bs=1024 count=2048 status=none
out=$(devdiskclean --paths "$WORK/empty" --all --delete-globals)
printf '%s\n' "$out" | sed 's/^/    /'
contains "_cacache" "$out"
exists "$HOME/.npm/_cacache"

jsonruns "B16: sparse Docker disk image reports allocated, not logical, size"
mkdir -p "$HOME/Library/Containers/com.docker.docker/Data/vms/0/data"
dd if=/dev/zero of="$HOME/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw" \
  bs=1M count=8 status=none
truncate -s 64G "$HOME/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw"
out=$(devdiskclean --paths "$WORK/empty" --all --delete-globals --force-risk --json)
raw_size=$(printf '%s' "$out" | jq -r '.items[] | select(.target.path? // "" | endswith("Docker.raw")) | .size_bytes')
raw_basis=$(printf '%s' "$out" | jq -r '.items[] | select(.target.path? // "" | endswith("Docker.raw")) | .size_basis')
printf '    Docker.raw size_bytes=%s basis=%s (logical size is 68719476736)\n' "$raw_size" "$raw_basis"
if [ "$raw_size" = "8388608" ] && [ "$raw_basis" = "allocated" ]; then
  ok "allocated size reported exactly (8 MiB, not 64 GiB)"
else
  bad "unexpected Docker.raw size: $raw_size ($raw_basis)"
fi

jsonruns "global deletion removes caches but never the High risk disk image"
out=$(devdiskclean --paths "$WORK/empty" --all --delete-globals --yes)
printf '%s\n' "$out" | sed 's/^/    /'
absent "$HOME/.npm/_cacache"
exists "$HOME/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw"
contains "High risk" "$out"

jsonruns "--json emits a stable, parseable schema"
mkdir -p "$WORK/jsonproj/dist" "$WORK/jsonproj/src"
echo '{"name":"jsonproj"}' >"$WORK/jsonproj/package.json"
echo 'bundle' >"$WORK/jsonproj/dist/bundle.js"
echo 'src' >"$WORK/jsonproj/src/index.js"
out=$(devdiskclean --paths "$WORK/jsonproj" --skip-global --all --json)
printf '%s\n' "$out" | head -5 | sed 's/^/    /'
if printf '%s' "$out" | jq -e '
      .schema_version == 1
      and .tool == "devdiskclean"
      and .action == "scan"
      and .summary.items == 1
      and .items[0].cleaner == "web"
      and .items[0].risk == "low"
      and .items[0].category == "build_artifact"
      and .items[0].size_basis == "logical"
      and (.items[0].target.path | endswith("/dist"))
      and has("selection") and has("held_back") and has("deletion")
    ' >/dev/null; then
  ok "schema is valid"
else
  bad "schema check failed"
fi

jsonruns "--json dry run reports the selection without deleting"
out=$(devdiskclean --paths "$WORK/jsonproj" --skip-global --all --delete --json)
if printf '%s' "$out" | jq -e '
      .action == "dry_run"
      and .selection.items == 1
      and .selection.reclaimable_bytes == 7
      and .deletion == null
    ' >/dev/null; then
  ok "dry run reports selection"
else
  bad "dry run JSON unexpected: $(printf '%s' "$out" | jq -c '{action,selection}')"
fi
exists "$WORK/jsonproj/dist"

jsonruns "--json delete reports the outcome"
out=$(devdiskclean --paths "$WORK/jsonproj" --skip-global --all --delete --yes --json)
if printf '%s' "$out" | jq -e '
      .action == "delete"
      and .deletion.deleted_items == 1
      and .deletion.failed_items == 0
      and .deletion.reclaimed_bytes == 7
    ' >/dev/null; then
  ok "deletion reported"
else
  bad "delete JSON unexpected: $(printf '%s' "$out" | jq -c '.deletion')"
fi
absent "$WORK/jsonproj/dist"
exists "$WORK/jsonproj/package.json"

# ---------------------------------------------------------------- summary --
printf '\n%d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
