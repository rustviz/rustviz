#!/bin/sh
# compare.sh DIR TAG: build, draw the four lists, check them, and count the contradictions by cause.
t=$(dirname "$0"); a=$t/..
"$t/truthround.sh" "$1" "$2" $a/book.txt $a/learner.txt $a/compared.txt $a/seen.txt $a/readers3.txt $a/batchC-learner40.txt $a/batchB.txt $a/batchE-old40.txt $a/fresh80.txt | tail -7
