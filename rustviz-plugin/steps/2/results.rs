#![allow(unused)]

fn id(s: String) -> String {
    s
}

fn results(left: String, right: String) {
    let kept = id(String::from(
        "a long text"
    ));
    let other = String::from("other");
    id(String::from("brief"));
}

fn onward() -> String {
    id(String::from("caller"))
}
