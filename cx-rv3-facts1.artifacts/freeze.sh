set -eu
dest="$1"
mkdir -p "$dest"
git rev-parse HEAD >"$dest/base.sha"
index_file="$(git rev-parse --git-path index)"
export GIT_INDEX_FILE="$B/index-for-patch"
cp "$index_file" "$GIT_INDEX_FILE"
git ls-files --others --exclude-standard -z -- rustviz-lib rustviz-plugin tools scripts > "$B/patch-files"
# This machine mounts the Git object directory read-only. Git's
# add -N tries to write an empty blob even when already addressable.
{
    empty=$(git hash-object --stdin </dev/null)
    git cat-file -e "$empty"
    while IFS= read -r -d '' path; do
        mode=100644
        if test -x "$path"; then mode=100755; fi
        git update-index --add --cacheinfo "$mode,$empty,$path"
    done < "$B/patch-files"
}
git diff --check HEAD
git diff --binary HEAD >"$dest/work.patch"
git diff --stat HEAD >"$dest/stat"
git diff --stat HEAD -- rustviz-plugin/src/facts >"$dest/facts.stat"
sha256sum "$dest/work.patch"
