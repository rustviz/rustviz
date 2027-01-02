#![allow(unused)]
fn read(s: &String) {}
fn number(n: i32) {}

fn assign(opt: Option<String>, mut k: i32) {
    k = match opt {
        Some(s) => {
            read(&s);
            5
        }
        None => 4,
    };
    number(k);
}

fn update(mut opt: Option<String>, mut k: i32) {
    k = match opt {
        Some(ref mut s) => {
            s.clear();
            2
        }
        None => 3,
    };
    number(k);
}

struct Count {
    a: i32,
    b: i32,
}

fn write_through(p: &mut Count, opt: Option<String>) {
    p.a = match opt {
        Some(ref s) => {
            read(s);
            1
        }
        None => 2,
    };
    number(p.a);
}

struct Pair {
    left: String,
    right: String,
}

fn replace(mut p: Pair, opt: Option<String>) {
    p.left = match opt {
        Some(ref s) => {
            read(s);
            String::new()
        }
        None => p.right,
    };
    read(&p.left);
}
