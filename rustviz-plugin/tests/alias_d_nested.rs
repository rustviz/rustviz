struct H<'a> { r: &'a String }

fn longest<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() { a } else { b }
}

fn main() {
    let s2 = String::from("longer");
    let t = String::from("tallest");
    let s = String::from("abc");
    let mut h = H { r: &s2 };
    let mut x = &s2;
    let mut m = &mut x;
    let z = &mut m;
    **z = &t;
    h.r = longest(&*x, &s);
    println!("{}", h.r);
}
