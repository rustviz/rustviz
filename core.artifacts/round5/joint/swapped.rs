enum E { A { left: String, right: String } }

fn sides(v: E, c: bool) {
    if c {
        let E::A { left: x, .. } = v;
        drop(x);
    } else {
        let E::A { right: y, .. } = v;
        drop(y);
    }
}

fn same(v: E, c: bool) {
    if c {
        let E::A { left: x, .. } = v;
        drop(x);
    } else {
        let E::A { left: y, .. } = v;
        drop(y);
    }
}

fn none_possible(v: E, c: bool) {
    if c {
        let E::A { left, right } = v;
        drop((left, right));
    } else {
        let E::A { right, .. } = v;
        drop(right);
    }
}

fn rejoin(v: E, c: bool, exit: bool) {
    if c {
        let E::A { left: x, .. } = v;
        drop(x);
    } else {
        let E::A { right: y, .. } = v;
        drop(y);
    }
    if exit { return }
}
