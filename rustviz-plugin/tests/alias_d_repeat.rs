struct Two<'a> { a: &'a str, b: &'a str }

fn two<'a>(c: &'a str, d: &'a str) -> Two<'a> {
    Two { a: c, b: d }
}

fn main() {
    let s = String::from("s");
    let x = &s;
    for _ in 0..2 {
        let d8 = two(&*x, &*x);
        println!("{}", d8.a);
    }
}
