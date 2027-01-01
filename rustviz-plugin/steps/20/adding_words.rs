#![allow(unused)]

fn full_name(first: String) -> String {
    first + " Smith"
}

fn greet(mut name: String) {
    name += " Smith";
}

fn label(first: String) {
    let full = first + " " + "Smith";
    println!("{full}");
}

fn empty_book() {
    let titles = vec!["The ".to_string() + "Sea", "Sky".to_owned()];
}

fn copy_title(title: String) {
    println!("{}", title.clone() + " (copy)");
    println!("{title}");
}

fn original(mut price: i32, fee: i32) {
    price += fee;
    let prices = vec![price + 1, price];
}
