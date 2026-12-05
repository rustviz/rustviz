// cx-rv3-lf2 (K67): calls of closures whose bodies never return. MIR gives
// each call a return edge and the borrow checker checks the code after it,
// but none of that code runs (probes in cx-rv3-lf2.artifacts/probes/rustc).
fn branch(flag: bool) {
    let s = String::from("s");
    let a = || -> String { panic!("a") };
    let b = || -> String { panic!("b") };
    let v = if flag {
        a()
    } else {
        b()
    };
    let t = String::new();
    drop(s);
    drop((v, t));
}

fn tried(owner: String) -> Option<()> {
    let stop = || -> Option<()> { std::process::exit(1) };
    stop()?;
    drop(owner);
    Some(())
}

fn element(x: String) {
    let v = vec![(|| -> String { loop {} })(), x];
    drop(v);
}
