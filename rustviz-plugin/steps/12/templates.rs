#![allow(unused)]

fn mix(x: i32, y: i32) {
    println!("{x} {} {x:?} {x}", y);
    println!("{0} {0:x}", x);
    println!("{name} {name}", name = y);
}

fn sizes(n: f64, width: usize, digits: usize) {
    println!("{n:width$.digits$}");
    println!("{:.*}", digits, n);
}

fn unicode(café: String) {
    println!(r#"☕ {café:?}"#);
}

fn count_ref(n: i32, width: &usize) {
    println!("{n:width$}");
}
