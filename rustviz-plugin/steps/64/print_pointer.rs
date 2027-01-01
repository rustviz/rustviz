#![allow(unused)]

fn view(n: &mut String) -> &mut String {
    n
}

fn change(mut a: String) {
    let e = view(&mut a);
    let f = &mut *e;
    f.push_str("x");
    println!("{e}");
}
