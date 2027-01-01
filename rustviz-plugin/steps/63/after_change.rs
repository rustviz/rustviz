#![allow(unused)]

fn label<'a>(left: &'a String, right: &'a String) -> &'a String {
    left
}

fn edit(mut left: String, mut right: String, change_left: bool) {
    let text = label(&left, &right);
    println!("{text}");
    if change_left {
        left.push_str("!");
    } else {
        right = String::from("new");
    }
    let final_left = left;
    let final_right = right;
}
