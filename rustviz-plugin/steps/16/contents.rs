#![allow(unused)]

fn bump(x: &mut i32) -> i32 {
    1
}

fn before(mut x: i32) -> i32 {
    x + bump(&mut x)
}

fn after(mut x: i32) -> i32 {
    bump(&mut x) + x
}

fn independent(mut x: i32, y: i32) -> i32 {
    y + bump(&mut x)
}

fn inspect(v: &Vec<usize>, n: usize) {}

fn shared(v: &mut Vec<usize>) {
    inspect(v, {
        let n = v.len();
        n
    });
    v.push(0);
}

fn append(mut s: String) {
    s.push_str(&s.clone());
}
