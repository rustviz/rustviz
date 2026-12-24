"""Run the independent judge with a wall clock limit on each call to rustc.

Usage: python3 -IB ask_limit.py scripts/text_truth.py [arguments...]
The script and all its modules run from the separate judge checkout. A failed
child is an unasked question. Neither it nor any verdict from a partial set
of diagnostics can enter the cache.
"""
from pathlib import Path
import importlib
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


subprocess.run = limited
script = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(script.parent))
if __name__ == '__main__':
    del sys.argv[0]
    sys.exit(importlib.import_module(script.stem).main())
