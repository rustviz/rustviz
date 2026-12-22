use std::borrow::Cow;

fn main() {
    let names = vec!["Ann", "bob"];
    for name in &names {
        let mut shown = Cow::Borrowed(*name);
        if name.starts_with('b') {
            shown.to_mut().push('!');
        }
        println!("{shown}");
    }
    println!("{}", names.len());
}
