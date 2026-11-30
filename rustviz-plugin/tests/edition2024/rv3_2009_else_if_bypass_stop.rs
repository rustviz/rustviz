struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn main() {
    let mut s = String::from("abc");
    let b = Box::new(s);
    let mut n = 0;
    while n < 3 {
        n += 1;
        println!("{} {}", b, n);
    }
    let mut r = &*b;
    let r2 = r;
    let mut r3 = r;
    if n > 0 {
        let mut h = Holder { r: r, n: 1 };
        drop(h);
        let s2;
        if b.len() > 2 { s2 = String::from("hey"); } else { s2 = r2.clone(); }
    } else {
        if r3.is_empty() {
            r = r3;
            println!("{}", r);
            println!("{}", n);
        } else if r2.is_empty() {
            let x2 = b.as_str();
            drop(b);
            println!("{}", n);
        } else {
            r3 = r2;
            let mut n2 = 2;
        }
        println!("{}", n);
        println!("{}", n);
    }
    let mut s3 = String::from("hi");
}
