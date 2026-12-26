fn direct(c: bool, x: u32, y: u32) -> (u32, u32, u32, u32) {
    let a = x;
    let b = if c { x } else { x };
    let d = if c { x } else { y };
    let e = if c { x } else { 0 };
    (a, b, d, e)
}
fn stores(c: bool, x: u32, y: u32) -> u32 {
    let mut n = 0;
    if c { n = x; } else { n = y; }
    n
}
fn input<'a>(c: bool, x: &'a str, y: &'a str, z: &'a str) -> &'a str {
    let s = if c { x } else if z.is_empty() { x } else { y };
    s
}
fn projected(c: bool, pair: (u32, u32)) -> u32 {
    let x = if c { pair.0 } else { pair.1 };
    x
}
fn nonempty(c: bool, mut v: Vec<String>) -> usize {
    let selected = if c { v.get_mut(0) } else { None };
    selected.map_or(0, |s|s.len())
}
fn places(c:bool,a:&i32) -> i32 {
    let r = if c { a } else { &0 };
    *r
}
fn inside(c:bool,x:u32,y:u32)->u32 {
    let t = (if c { x } else {y}, 1);
    t.0
}
fn later(c:bool,x:u32,y:u32) -> u32 {
    let r;
    if c {
        r=x;
    } else {
        r=y;
    }
    r
}
