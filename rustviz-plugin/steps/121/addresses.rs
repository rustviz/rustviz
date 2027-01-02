fn through(mut a: i32, mut d: i32) {
    let mut m = &mut a;
    let t = &*m;
    *m = 1;
    m = &mut d;
    println!("{m}");
}

fn swap(mut a: String, mut d: String) {
    let mut m = &mut a;
    let t = m.trim();
    let k = m;
    k.push('!');
    m = &mut d;
    println!("{m}");
}

fn longer<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() >= b.len() { a } else { b }
}

fn either(mut a: String, mut b: String, mut d: String) {
    let mut m = &mut a;
    let t = longer(&b, &*m);
    m = &mut d;
    b.push('!');
    println!("{m}");
}

fn choice(mut a: String, mut d: String, c: bool) {
    let mut m = &mut a;
    let t = m.trim();
    m.push('!');
    if c {
        m = &mut d;
        println!("{m}");
    } else {
        println!("{m}");
    }
    println!("{m}");
}

fn inline(mut a: i32, mut d: i32) {
    let mut m = &mut a;
    let t = &*m;
    *m = 1; m = &mut d; println!("{m}");
}
