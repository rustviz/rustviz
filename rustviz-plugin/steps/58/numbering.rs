#![allow(unused)]

fn done(p: (Option<usize>, Option<usize>)) {}

fn assemble(c: bool, s: &String, n: usize) {
    if c {
        done((None, Some(n)));
    }
    done((
        Some(s.len() + n),
        Some({ let old = n; 1 }),
    ));
    let u = (
        n,
        { let k = 1; },
    );
}

fn refuse(c: bool, msg: String) {
    if c {
        Some(msg);
    } else {
        (1, 2);
    }
}

fn supplied(c: bool, old: Vec<i32>) -> Vec<i32> {
    if c { vec![] } else { old }
}

fn grouped(c: bool, n: usize) -> Option<(usize,)> {
    if c {
        (
            Some((n,))
        )
    } else {
        (None)
    }
}

fn empty(c: bool) -> Vec<usize> {
    if c {
        (
            vec![]
        )
    } else {
        vec![]
    }
}
