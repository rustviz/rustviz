#![allow(unused)]

fn caption<'a>(name: &'a String, date: &'a String) -> &'a String {
    name
}

fn change(mut name: String, mut date: String, today: String, guest: String) {
    let mut label = caption(&name, &date);
    date = today;
    name = guest;
    let copy = name;
}
