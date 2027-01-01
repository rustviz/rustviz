#![allow(unused)]
fn choose(c: bool, a: &mut i32, b: &mut i32) {
    let p = if c { a } else { b };
    *p += 1;
}

fn indirect(c: bool, a: &mut String, mut b: String) {
    let x = a;
    let p = if c { &mut *x } else { &mut b };
    *p = String::new();
    b.push('b');
}

fn incoming(c: bool, a: &String, b: &String) {
    let r = if c { a } else { b };
    println!("{r}");
}
