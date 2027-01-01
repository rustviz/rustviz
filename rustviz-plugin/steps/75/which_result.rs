#![allow(unused)]

fn view(s: &String) -> &String {
    s
}

fn print_one(mut a: String, mut b: String, first: bool) {
    let title = if first {
        view(&a)
    } else {
        view(&b)
    };
    println!("{title}");
    a.push('a');
    b.push('b');
}
