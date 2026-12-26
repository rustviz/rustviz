struct Two<'a> { left: &'a str, right: &'a str }

fn together(c: bool) {
    let x = String::new();
    let y = String::new();
    let d = if c {
        Two { left: &x, right: &y }
    } else {
        Two { left: &y, right: &x }
    };
    println!("{} {}", d.left, d.right);
}

fn switched(c: bool) {
    let mut x = String::new();
    let mut y = String::new();
    let t = if c { (&mut x, &mut y) } else { (&mut y, &mut x) };
    t.0.push('!');
    t.1.push('?');
}

fn choice(c: bool) {
    let mut x = String::new();
    let mut y = String::new();
    let t = if c { &mut x } else { &mut y };
    t.push('!');
}

fn same(c: bool) {
    let mut x = String::new();
    let t = if c { &mut x } else { &mut x };
    t.push('!');
}
fn main() {}

fn guard(y: Option<i32>, s: String, t: String) {
    let mut r = &t;
    match y {
        Some(_) if { r = &s; r.len() > 3 } => { let _ = r.len(); }
        Some(_) => { let _ = r.len(); }
        None => { let _ = r.len(); }
    }
}
