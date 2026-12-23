#!/usr/bin/env python3
"""Render programs with RustViz's driver and sort the outcomes by kind.

Each program is first compiled by plain rustc (`--emit=metadata`, never
linked or run). What rustc rejects is `rejected` and not RustViz's
business. The rest goes through the driver, one process per file. Some errors
rustc reports only in a build, while it generates code; what the driver stops
at and a build rejects is `rejected` too.

Outcomes: ok; no-words (drawn, but a warning says the explanations are
missing and there are none); part-words (such a warning, some are there);
left-out (a page without a function RustViz panicked on); too-large (a page
without a function above its size bound); refusal; panic; crash (killed by a
signal, e.g. a stack overflow); ice
(rustc's own panic, under the plugin's flags); error (the driver reports
an error rustc doesn't); no-output; broken-svg; slow (over --cpu CPU
seconds); memory (over --mem GB). The columns: CPU and wall seconds and MB of
the last process, the captions drawn, and plain rustc's CPU seconds.

The table (OUT/table.tsv) is appended to as programs finish, so a run can
be cut short and resumed: programs already in it are skipped. `--again KIND`
tries those of one kind again (use --jobs 1 for `slow`: a busy machine makes
programs slow); the last row of a name counts.
"""
import ctypes, argparse, json, os, random, re, signal, subprocess, sys, tempfile, threading, time
import xml.parsers.expat
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FIELDS = ('name', 'group', 'outcome', 'cpu', 'wall', 'mb', 'captions', 'rustc_cpu', 'message')
PREFIX = 'rustviz: unsupported: '


def memory_mb(pid):
    """What a process has allocated, swapped and compressed pages included
    (the resident size `ps` prints leaves those out, just when it matters)."""
    if sys.platform == 'darwin':
        buf = (ctypes.c_uint64 * 64)()   # rusage_info_v0: a UUID, then counters
        if ctypes.CDLL('/usr/lib/libproc.dylib').proc_pid_rusage(pid, 0, ctypes.byref(buf)):
            return 0
        return buf[2 + 7] / 2**20        # ri_phys_footprint
    try:
        status = Path(f'/proc/{pid}/status').read_text()
    except OSError:
        return 0
    return sum(int(l.split()[1]) for l in status.splitlines() if l.startswith(('VmRSS:', 'VmSwap:'))) / 1024


class Procs:
    """Children being timed. A thread of its own looks at each twice a second
    and kills any that is too big or too old; it starts no process and waits
    for nothing, so nothing the callers do can stop it."""
    def __init__(self, limit_mb, cpu):
        self.limit, self.cpu = limit_mb, cpu
        self.live, self.over, self.lock = {}, set(), threading.Lock()
        threading.Thread(target=self.watch, daemon=True).start()

    def watch(self):
        while True:
            time.sleep(0.5)
            with self.lock:
                for pid, end in list(self.live.items()):
                    big = memory_mb(pid) > self.limit
                    if big or time.monotonic() > end:
                        if big:
                            self.over.add(pid)
                        os.kill(pid, signal.SIGKILL)

    def run(self, cmd, cwd, env, wall):
        with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
            start = time.monotonic()
            # (The shell sets the CPU limit, then becomes the program. macOS
            # drops DYLD_* when it starts /bin/sh, so the shell sets it again.)
            cmd = ['/bin/sh', '-c', f'ulimit -t {int(self.cpu) + 1}; export DYLD_LIBRARY_PATH="$1"; shift; exec "$@"',
                   'sh', env['DYLD_LIBRARY_PATH'], *cmd]
            p = subprocess.Popen(cmd, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=err)
            with self.lock:
                self.live[p.pid] = start + wall
            # Wait without reaping, then forget the pid under the lock: nobody
            # can signal a pid that has been given to another process.
            os.waitid(os.P_PID, p.pid, os.WEXITED | os.WNOWAIT)
            with self.lock:
                self.live.pop(p.pid)
                big = p.pid in self.over
                self.over.discard(p.pid)
                _, status, ru = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(status)
            out.seek(0); err.seek(0)
            rss = ru.ru_maxrss / (1024 * 1024 if sys.platform == 'darwin' else 1024)
            return dict(code=p.returncode, out=out.read(), err=err.read().decode(errors='replace'),
                        cpu=ru.ru_utime + ru.ru_stime, wall=time.monotonic() - start, mb=rss,
                        late=not big and time.monotonic() - start > wall, big=big)


def first_error(err):
    return next((l for l in err.splitlines() if l.startswith('error')), err.strip().splitlines()[-1] if err.strip() else '')


def captions(r):
    return r['out'].count(b'data-tooltip-text=')


def judge(r, a):
    if r['big'] or r['mb'] > a.mem * 1024:
        return 'memory', f"{r['mb']:.0f} MB"
    if r['late'] or r['cpu'] > a.cpu or r['code'] == -signal.SIGXCPU:
        return 'slow', 'killed' if r['late'] else ''
    err = r['err']
    if 'dyld[' in err:
        sys.exit(f'the driver does not start: {err[:300]}')
    if r['code'] < 0:
        over = 'stack overflow' if 'overflowed its stack' in err or 'stack overflow' in err else ''
        frames = re.findall(r'(\w[\w:]*rustviz\w*::[\w:]+)', err)
        return 'crash', f"signal {-r['code']} {over} {frames[0] if frames else ''}".strip()
    said = next((l.split(PREFIX, 1)[1] for l in err.splitlines() if PREFIX in l), None)
    if said:
        return ('panic' if 'internal error at' in said else 'refusal'), said
    if 'the compiler unexpectedly panicked' in err or 'internal compiler error' in err:
        m = re.search(r"panicked at ([^\n]*)\n([^\n]*)", err)
        return 'ice', ' '.join(m.groups()) if m else first_error(err)
    if r['code']:
        return 'error', first_error(err)
    if not r['out'].strip():
        return 'no-output', (err.strip().splitlines() or [''])[-1]
    try:
        doc = json.loads(r['out'])
    except ValueError as e:
        return 'no-output', f'not JSON: {e}'
    for panel in ('code_panel', 'timeline_panel'):
        if not doc.get(panel):
            return 'no-output', f'empty {panel}'
        try:
            xml.parsers.expat.ParserCreate().Parse(doc[panel], True)
        except xml.parsers.expat.ExpatError as e:
            return 'broken-svg', f'{panel}: {e}'
    if doc.get('warnings'):
        return ('part-words' if captions(r) else 'no-words'), ' | '.join(doc['warnings'])
    # (What the page tells the reader beside the figure, e.g. that async
    # code isn't drawn: such a page isn't silent.)
    notes = doc.get('notes') or []
    kind = ('left-out' if any("RustViz couldn't draw" in n for n in notes) else
            'refusal' if any("RustViz doesn't draw this function yet" in n or "RustViz doesn't draw these functions yet" in n for n in notes) else
            'too-large' if any('too large for RustViz' in n for n in notes) else 'ok')
    # (A function left out after a panic is a failure; its reason is on stderr.)
    why = [l for l in err.splitlines() if l.startswith('rustviz: left out')]
    return kind, ' | '.join(['note: ' + n for n in notes] + why)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--index', type=Path, required=True, help="collect.py's index.tsv")
    ap.add_argument('--out', type=Path, required=True)
    ap.add_argument('--bin', type=Path, required=True, help='folder with rv-plugin-driver')
    ap.add_argument('--toolchain', type=Path, required=True, help="the pinned nightly's folder")
    ap.add_argument('--group', action='append')
    ap.add_argument('--match', default='')
    ap.add_argument('--list', type=Path, help='only these names, one a line')
    ap.add_argument('--limit', type=int, help='at most this many programs in this run')
    ap.add_argument('--seconds', type=float, help='start no new program after this long')
    ap.add_argument('--again', metavar='KIND', help='try the programs with this outcome again')
    ap.add_argument('--shuffle', type=int, metavar='SEED')
    ap.add_argument('--no-filter', action='store_true', help='rustc is known to accept these')
    ap.add_argument('--keep', type=Path, help='write each output here')
    ap.add_argument('--jobs', type=int, default=int(os.environ.get('STEVEDORE_THREADS', 4)))
    ap.add_argument('--cpu', type=float, default=20)
    ap.add_argument('--mem', type=float, default=2)
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    tc = a.toolchain.resolve()
    driver = a.bin.resolve() / 'rv-plugin-driver'
    base = {k: v for k, v in os.environ.items() if not k.startswith(('RV3_', 'RV_', 'RUSTVIZ', 'RUST_BACKTRACE', 'PLUGIN_ARGS'))}
    base['DYLD_LIBRARY_PATH'] = base['LD_LIBRARY_PATH'] = f'{tc}/lib'
    env = dict(base, CARGO_PRIMARY_PACKAGE='1', PLUGIN_ARGS='{"write_to_cwd":false,"file":null}')
    table = a.out / 'table.tsv'
    last = dict(l.split('\t')[:3:2] for l in table.read_text().splitlines()) if table.exists() else {}
    done = {n for n, kind in last.items() if kind != a.again}
    if a.again:
        done |= {l.split('\t', 1)[0] for l in a.index.read_text().splitlines()} - last.keys()
    rows = [l.split('\t') for l in a.index.read_text().splitlines()]
    want = set(a.list.read_text().split()) if a.list else None
    rows = [r for r in rows if r[0] not in done and (not a.group or r[1] in a.group)
            and (want is None or r[0] in want) and re.search(a.match, r[0])]
    if a.shuffle is not None:
        random.Random(a.shuffle).shuffle(rows)
    if a.group:
        rows.sort(key=lambda r: a.group.index(r[1]))
    rows = rows[:a.limit]
    # (rustc fails on a missing file as on a wrong program: `rejected`.)
    missing = [r[0] for r in rows if not (a.index.parent / r[3]).exists()]
    if missing:
        sys.exit(f'{len(missing)} programs of the index have no file, e.g. {missing[0]}')
    procs, lock, start, counts = Procs(a.mem * 1024 * 1.25, a.cpu), threading.Lock(), time.monotonic(), {}

    def one(row):
        if a.seconds and time.monotonic() - start > a.seconds:
            return
        name, group, edition, path = row
        path = str((a.index.parent / path).resolve())
        with tempfile.TemporaryDirectory() as tmp:
            args = [f'--edition={edition}', '--crate-name=example', '--crate-type=lib', '--emit=metadata',
                    f'--sysroot={tc}', f'--out-dir={tmp}', path]
            r, plain, words = None, 0, 0
            if not a.no_filter:
                r = procs.run([f'{tc}/bin/rustc', *args], tmp, base, 60)
            if r and r['code']:
                kind, said = ('rustc-crash' if r['code'] < 0 or r['code'] == 101 else 'rejected'), first_error(r['err'])
            else:
                plain = r['cpu'] if r else 0
                r = procs.run([str(driver), *args], tmp, env, 60)
                kind, said = judge(r, a)
                if kind == 'error':
                    # `cargo check` accepts it; does a build, which generates
                    # code? If not, the user gets that error anyway.
                    build = [x.replace('--emit=metadata', '--emit=obj') for x in args]
                    real = procs.run([f'{tc}/bin/rustc', *build], tmp, base, 60)
                    if real['code']:
                        kind, said = 'rejected', 'by a build, not by a check: ' + first_error(real['err'])
                words = captions(r)
                if a.keep:
                    p = a.keep / (name + '.json')
                    p.parent.mkdir(parents=True, exist_ok=True)
                    p.write_bytes(r['out'])
                if kind != 'ok':
                    p = a.out / 'stderr' / (name + '.txt')
                    p.parent.mkdir(parents=True, exist_ok=True)
                    p.write_text(r['err'][-20000:])
        line = '\t'.join((name, group, kind, f"{r['cpu']:.2f}", f"{r['wall']:.2f}", f"{r['mb']:.0f}", str(words), f'{plain:.2f}',
                          ' '.join(said.split())[:400]))
        with lock:
            counts[kind] = counts.get(kind, 0) + 1
            with table.open('a') as f:
                f.write(line + '\n')

    with ThreadPoolExecutor(a.jobs) as pool:
        for f in [pool.submit(one, r) for r in rows]:
            f.result()
    left = len(rows) - sum(counts.values())
    print(f'{sum(counts.values())} programs in {time.monotonic() - start:.0f} s, {left} left:',
          ' '.join(f'{k}={v}' for k, v in sorted(counts.items())))
    drawn = {'ok', 'rejected', 'rustc-crash'}
    return int(any(k not in drawn for k in counts))


if __name__ == '__main__':
    sys.exit(main())
