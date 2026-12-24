#!/usr/bin/env bash
# Run in the worktree. Drawn geometry and the independent inspection
# programs do not choose the source position of a claim.
set -eu
old=${1:-f5ecb4e7}
pat='source_callsite|\.sites\[|\.insertions|Written::at|\.row_of|\.from_expansion\(|\.span\.lo'
paths=(rustviz-plugin/src/{checker,drawing})
for rev in "$old" current;do
  echo "$rev"
  if [[ "$rev" == current ]];then
    git grep -l -E "$pat" -- "${paths[@]}"
  else
    git grep -l -E "$pat" "$rev" -- "${paths[@]}"
  fi |sed 's!^.*src/!!' |grep -Ev 'tests|inventory|inspect\.rs|structure\.rs|graph_lines' |sort |awk '
  {print; if ($0 ~ /^checker\/source[./]/) inside++; else outside++}
  END {printf "%d in source, %d outside, %d total\n",inside,outside,inside+outside}'
done
