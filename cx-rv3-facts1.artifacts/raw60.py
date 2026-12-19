#!/usr/bin/env python3
"""Measure child user+system time in disjoint user-code crates. Never a substitute for render_budget."""
import hashlib, json, os, pathlib, resource, shutil, subprocess, sys, time
P = pathlib.Path
root = P(os.environ["RUNDIR"])
src = P(os.environ.get("PERF60_INPUT", "rustviz-plugin/tests/shapes/cr_p27_big.rs"))
target = root / "big" / sys.argv[1]
target.mkdir()
for spec in sys.argv[2:]:
    tag, mode = spec.split("/")
    assert mode in ("default", "v2")
    prefix = root / (tag+"-root") / "bin"
    d = target / (tag+"-"+mode)
    (d / "home").mkdir(parents=True)
    (d / "home" / "bin").symlink_to(prefix)
    (d / "src").mkdir()
    shutil.copy("rust-toolchain.toml", d)
    shutil.copy(src, d / "src/lib.rs")
    (d/"Cargo.toml").write_text('[package]\nname="user-code"\nversion="0.1.0"\nedition="2024"\n[dependencies]\n')
    env = {k:v for k,v in os.environ.items() if not k.startswith("RV")}
    env.update(TMPDIR=str(root/"tmp"), CARGO_HOME=str(d/"home"), CARGO_NET_OFFLINE="true",
               RUSTUP_TOOLCHAIN="nightly-2026-05-01", PATH=str(prefix)+":"+env["PATH"])
    env["PERF60_LOG"]=str(d/"phases")
    if mode=="v2":
        env["RV3_TOOLTIP_V2"]="1"
    def cpu():
        r = resource.getrusage(resource.RUSAGE_CHILDREN)
        return r.ru_utime + r.ru_stime
    with (d/"render.json").open("wb") as out,(d/"err").open("wb") as log:
        start, before = time.monotonic(),cpu()
        with subprocess.Popen(["cargo","rv-plugin"],cwd=d,env=env,stdout=out,stderr=log) as p:
            _,status,usage = os.wait4(p.pid,0)
            p.returncode = os.waitstatus_to_exitcode(status)
            if p.returncode:
                raise subprocess.CalledProcessError(p.returncode,p.args)
        cpu_s, wall = cpu()-before,time.monotonic()-start
    data=(d/"render.json").read_bytes()
    panel=json.loads(data)["timeline_panel"]
    assert "tooltip-trigger" in panel and ("data-tooltip-brief=" in panel) == (mode=="v2")
    assert abs(cpu_s-usage.ru_utime-usage.ru_stime) < .01
    print(tag,mode,round(cpu_s,3),round(wall,3),hashlib.sha256(data).hexdigest(),len(data),
          usage.ru_maxrss,flush=True)
