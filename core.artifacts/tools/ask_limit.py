"""Run the independent judge with a wall clock limit on each call to rustc.

Usage: python3 -IB ask_limit.py scripts/text_truth.py [arguments...]
The script and all its modules run from the separate judge checkout. A failed
child is an unasked question. Neither it nor any verdict from a partial set
of diagnostics can enter the cache. An over-budget program is NOT CHECKED
or NOT MEASURED. Persist each program's unmodified result before handing
it back to the judge for the summary.
"""
from pathlib import Path
import gzip
import importlib
import json
import os
import signal
import time
import subprocess
import sys


run = subprocess.run


def limited(argv, *args, **options):
    asking = Path(argv[0]).name == 'rustc' and '--error-format=json' in argv
    if asking:
        options['timeout'] = 60
    try:
        child = run(argv, *args, **options)
    except subprocess.TimeoutExpired:
        raise RuntimeError('not asked (rustc exceeded 60 s)') from None
    if asking and child.returncode not in (0, 1):
        raise RuntimeError(f'not asked (rustc exited {child.returncode})')
    return child


class TooLarge(BaseException):
    """Carry a program timeout through the checker's exception handlers."""


def exceeded(sig, frame):
    raise TooLarge()


original = None


def measure(job):
    # The judge sends (path,pages) to the blind test and two additional
    # options to the normal check. Child processes import the original
    # entry under spawn and forkserver, and inherit it under fork.
    from text_truth import named
    blind = len(job) == 2
    mode = 'blind' if blind else 'truth'
    check = original or importlib.import_module('text_truth_blind' if blind else 'text_truth').run
    path, pages = job[:2]
    name = named(path).replace('/', '__')
    store = Path(pages).parent / (mode + '-programs')
    store.mkdir(exist_ok=True)
    before = time.process_time()
    previous = signal.signal(signal.SIGPROF, exceeded)
    limit = int(os.environ.get('RV_JUDGE_CPU','120'))
    signal.setitimer(signal.ITIMER_PROF,limit)
    try:
        result = check(job)
    except TooLarge:
        why = f'not judged: too large ({limit} CPU seconds)'
        result = (path, [], {}, why) if blind else (path, [], dict(failed=1,why=why))
    finally:
        signal.setitimer(signal.ITIMER_PROF,0)
        signal.signal(signal.SIGPROF,previous)
    if blind:
        _, rows, stats, failure = result
    else:
        _, grades, stats = result
        rows = [(*r[:4], r[4].v, r[4].why, r[4].way, r[4].cause) for r in grades]
        stats = {k:v for k,v in stats.items() if isinstance(v,(int,str))}
        failure = stats.get('why') if stats.get('failed') else None
    data = dict(program=name, rows=rows, stats=stats, failure=failure,
                cpu=time.process_time()-before)
    tmp = store / (name + '.' + str(os.getpid()) + '.partial')
    tmp.write_bytes(gzip.compress(json.dumps(data, ensure_ascii=False).encode(),1))
    tmp.replace(store / (name + '.json.gz'))
    return result


subprocess.run = limited
if __name__ == '__main__':
    del sys.argv[0]
    script = Path(sys.argv[0]).resolve()
    sys.path.insert(0, str(script.parent))
    judge = importlib.import_module(script.stem)
    original = judge.run
    judge.run = measure
    sys.exit(judge.main())
