"""The browser for pictures, and a page's size and parts (for look.py, wide.py)."""
import glob, json, os, re, shutil
from pathlib import Path
# (RV_SHELL, or a headless Chromium of playwright's, or one that is installed.)
_found = sorted(glob.glob(str(Path.home()/"Library/Caches/ms-playwright/chromium_headless_shell-*/chrome-*/*headless*shell")) + glob.glob(str(Path.home()/".cache/ms-playwright/chromium_headless_shell-*/chrome-*/*headless*shell")))
shell = os.environ.get("RV_SHELL") or (_found[-1] if _found else next((p for p in map(shutil.which, ("chromium", "chromium-browser", "google-chrome")) if p), "no-browser"))
def size(t): m = re.search(r"<svg[^>]*?width=['\"]([\d.]+)[^>]*?height=['\"]([\d.]+)", t, re.S); return float(m[1]), float(m[2])
def page(d): return json.loads((d/"page.json").read_text().strip().splitlines()[-1])
