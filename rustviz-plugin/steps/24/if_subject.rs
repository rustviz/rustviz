#![allow(unused)]
fn sample(x: i32) -> i32 { x }

fn calculate(n: i32, a: String, b: String) -> String {
    if let 10 = sample(n + 1) {
        a
    } else {
        b
    }
}

fn early(n: i32, left: String, right: String, s: String) {
    if let 30 = {
        let x = left;
        let y = right;
        n
    } {
        let t = s;
    }
}
