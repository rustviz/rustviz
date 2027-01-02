#![allow(unused)]
fn pause() {}

fn copied(u: ()) {
    let y = { u
    };
    let r = &u;
}

fn called(x: i32) {
    let y = { pause()
    };
    let r = &x;
}

fn inside(c: bool, u: (), s: String) {
    if c {
        let z = { u
        };
        let w = s;
        let a = 0;
    }
}

fn after(mut x: String) {
    if true { let y = x; }
    ;
    x = String::new();
}

fn later(c: bool, mut x: String) {
    match c {
        true => { let y = x; }
        _ => {}
    }
    ;
    x = String::new();
}
