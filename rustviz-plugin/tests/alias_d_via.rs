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
    let mut p = &mut x; let z = &mut p; **z = &t; let v = x;
    h.r = longest(&*v, &s);
    assert!(std::ptr::eq(h.r, &t));
}
