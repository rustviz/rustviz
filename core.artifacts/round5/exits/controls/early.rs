fn take(a: bool, b: bool) -> i32 {
    let n = if a { return 10; } else { 1 };
    if b { return 20; }
    n
}
fn owner(a: bool, b: bool) -> i32 {
    let text = if a { return 10; } else { String::new() };
    if b { return 20; }
    text.len() as i32
}
fn empty(a: bool, b: bool) -> i32 {
    let n: i32;
    if a { return 10; }
    n = 1;
    if b { return 20; }
    n
}
fn shadow(n: i32, x: Option<i32>, c: bool) -> Option<i32> {
    let n = x? + n;
    if c { return None; }
    Some(n)
}
fn part(x: Option<i32>, y: Option<i32>, c: bool) -> Option<i32> {
    let pair = (x?, y?);
    if c { return None; }
    Some(pair.0)
}
fn repeated(mut a: bool, flag: bool) -> i32 {
    loop {
        let n = if a { break 10; } else { 1 };
        if flag { break n; }
        a = true;
    }
}
