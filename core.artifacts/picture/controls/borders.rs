// The top of the outer box has to leave room for the previous y.
fn previous(x: String, y: String, choose: bool) -> usize {
    let r = if choose { &x } else { &y };
    r.len()
}

fn closures(s: String) -> usize {
    let root = || {
        let read = || {
            let look = || {
                let n = || s.len();
                n()
            };
            look()
        };
        read()
    }; let a = || 1; let b = || 2;
    root() + a() + b()
}
