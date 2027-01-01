#![allow(unused)]

fn view(n: &mut String) -> &mut String {
    n
}

fn change(mut a: String, print: bool) {
    let e = view(&mut a);
    let f = &mut *e;
    f.push_str("x");
    if print {
        println!("{e}");
    } else {
        a.push_str("y");
    }
}
