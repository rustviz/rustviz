fn beside(s: String, t: String) {
    let a = || s.len(); drop(t);
    drop(a());
    drop(s);
}

fn inside(s: String, t: String) {
    let a = || { drop(t); s.len() };
    drop(a());
    drop(s);
}

fn nested(s: String, t: String) {
    let a = || { let inner = || s.len(); inner() }; let b = || t.len();
    drop((a(), b()));
}

fn bare() {
    let a = || 1; let b = || 2; let c = || 3;
    drop((a(), b(), c()));
}
