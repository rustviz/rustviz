// Pin reference targets independently of borrow-checker lifetime unions.
fn parameter(p: &i32) {
    println!("{}", p);
}

fn unknown<'a>(input: &'a i32) -> &'a i32 {
    let _ = input;
    &123
}

fn main() {
    let a = 1;
    let b = 2;
    let mut r = &a;
    println!("{}", r);
    r = if std::hint::black_box(true) { r } else { &b };
    println!("{}", r);
    let c = std::hint::black_box(true);
    let choice = if c { &a } else { &b };
    println!("{}", choice);
    let indirect = unknown(&a);
    println!("{}", indirect);
    let mut value = 3;
    let parent = &mut value;
    let child = &mut *parent;
    *child += 1;
    println!("{}", child);
    let mut redirected = &a;
    println!("{}", redirected);
    redirected = unknown(redirected);
    println!("{}", redirected);
    parameter(&a);
}
