#![allow(unused)]

fn long_label(open: bool, title: String) -> bool {
    open && format!("Title: {title}").len() > 12
}

fn on_shelf(open: bool, title: String) {
    if open && !format!("{title}").is_empty() {
        println!("{title}");
    }
}

fn selected_name(open: bool, title: String, needed: bool) {
    if (open || !format!("{title}").is_empty()) && needed {
        println!("{title}");
    }
}

fn name_and_number(open: bool, number: i32, title: String) -> bool {
    open && format!("{title} {number}").len() == title.len() + 2
}

fn selected_books(want_more: bool, title: String, complete: bool) {
    if (!want_more || !vec![title].is_empty()) && complete {
        println!("All set.");
    }
}

fn printed_label(open: bool, title: String) {
    println!("{}", open && !format!("{title}").is_empty());
}

fn printed_labels(open: bool, title: String) {
    println!("{} {}", format!("{title}"), open && format!("{title}").len() > 5);
}

fn saved_label(open: bool, title: String) {
    let label = format!("{title} is open: {}", open && !title.is_empty());
    println!("{label}");
}
