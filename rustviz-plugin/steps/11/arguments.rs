#![allow(unused)]

fn see(r: &String, u: ()) {}

fn send(mut x: String) {
    let mut r = &x;
    see(r, {
        let k = 1;
    });
    let taken = x;
}

fn through(mut x: String) {
    see({
        let q: &String = &x;
        q
    }, {
        let k = 2;
    });
    x = String::from("next");
}

fn direct(mut x: String) {
    see(&x, {
        let k = 3;
    });
    let taken = x;
}
