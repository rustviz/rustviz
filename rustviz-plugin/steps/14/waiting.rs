#![allow(unused)]

struct Pair(String, String);

fn see(p: &Vec<()>, values: Pair) {}

fn waiting(mut p: Vec<()>, a: String, b: String) {
    let r = &p;
    see(r, Pair(a, {
        let n = 9;
        b
    }));
    p = Vec::new();
}

fn count(value: &Option<String>) -> i32 { 1 }

fn ready(mut p: Option<String>) {
    let pair = (count(&p), {
        p
    });
}

fn indirect(mut p: Option<String>) {
    let r;
    let pair = (r = &p, {
        r;
    });
}

fn later(name: String) {
    let p = {
        let old = String::from("old");
        Some(name)
    };
}
