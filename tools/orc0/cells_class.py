#!/usr/bin/env python3
"""cells_class.py TSV DOTS > OUT: orc0's sub-cause for each line of cell_consistency_single.tsv. DOTS is the
`orc0-nonc-dots.txt` listing (the place's dot texts on the line's row, from lanes.py over the dumprun renders); the
rules are orc0's reading of those texts and of the crops named in the report."""
import re, sys
dots = {}
for l in open(sys.argv[2]):
    m = re.match(r'(\S) (\S+) (\S+) (\S+) (\S+) L(\d+) (\S*) :: (.*)', l.rstrip('\n'))
    if m: dots[(m.group(3), m.group(4), m.group(5), m.group(2), m.group(6), m.group(7))] = m.group(8)
def sub(f):
    fx, fn, var, kind, cause, row, path = f[:7]
    t = dots.get((fx, fn, var, kind, row, path), '')
    if cause == 'C':
        if kind == 'cell-without-stroke': return 'C1 temp partly moved, nothing left to drop: lane ends at the move', 'convention (check: extend fields_all_moved to temporaries)'
        return 'C2 temporary dropped on an exit path: not forked (iterator / scrutinee / extended temps)', 'student-visible, minor geometry'
    if cause == 'G': return 'G guard assignment not carried onto the guard-failed arm', 'student-visible, minor (file)'
    if cause == 'L': return 'L moved stretch before a nested while head', 'not student-visible (moved value has no line)'
    if cause == 'M' or (fx == 'loop_back_edge_move_992' and cause == 'B'): return 'M maybe-held value after a loop: no line to its scope-end drop', 'student-visible bug'
    if kind == 'exit-end-on-going-lane': return 'A1 exit drops nothing (Copy part, moved-out payload): not forked by design', 'convention'
    if kind == 'exit-drop-on-going-lane': return 'A2 exit inside a loop drops a value on a lane that goes on (no stub)', 'student-visible, minor geometry'
    if kind == 'stroke-without-cell' and cause == 'B': return 'B1 loop latch / loop-head maybe stroke on a row with no cell value', 'check artefact'
    if kind == 'stroke-without-cell': return 'A3 break moves the value into the loop value on the break row', 'check artefact'
    if 'any initialized parts still held' in t or 'which never runs' in t or t in ('', 'NO DOT'): return 'A5 return-only fn: the closing brace cleanup / exit ends stated on a shared dot', 'student-visible, minor'
    if 'No resource is dropped' in t or 'Nothing is dropped' in t or 'no payload remains' in t or ('goes out of scope' in t and 'Its resource is dropped' not in t and 'dropped here' not in t and 'any initialized' not in t):
        if 'w holds a resource' in t: return 'B2 value dropped at a loop end on an exit path with no lane', 'check'
        return 'A4 scope end of a moved-out value: a dot with no line (nothing held)', 'convention'
    if 'any initialized parts still held' in t or 'which never runs' in t or t == '' : return 'A5 return-only fn: the closing brace cleanup / exit ends stated on a shared dot', 'student-visible, minor'
    if 'initialized with it when the loop ends' in t or 'acquires ownership of a resource' in t: return 'A6 value made and moved on one row (break value, exit)', 'convention'
    if 'w holds a resource' in t: return 'B2 value dropped at a loop end on an exit path with no lane', 'check'
    return 'other', '?'
for l in open(sys.argv[1]):
    if l.startswith('#'): continue
    f = l.rstrip('\n').split('\t')
    s, v = sub(f)
    print('\t'.join([s, v] + f))
