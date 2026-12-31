#![allow(unused)]

struct Data(String);

impl Data {
    fn as_str(&self) -> &str { "elsewhere" }
    fn view(&self) -> &Self { self }
    fn select<'a>(&self, text: &'a String) -> &'a String { text }
}

fn calls(d: Data, t: String) {
    let v = d.view();
    let z: &str = v.select(&t);
    let first = Data::view(&d);
    let other = d.as_str();
    println!("{other}");
    let transfer = d;
    println!("{z}");
}
