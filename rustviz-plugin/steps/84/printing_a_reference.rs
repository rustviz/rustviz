#![allow(unused)]

fn title(name: &String) -> &String {
    name
}

fn a_reference(mut red: String) {
    println!("{}", { &red });
    red.clear();
}

fn an_input(mut red: String) {
    println!("{} {}", { title(&red) }, {
        let size = red.len();
        size
    });
    red.clear();
}

fn a_local(mut red: String) {
    println!("{}", {
        let name = &red;
        name
    });
    red.clear();
}

fn a_slice(mut red: String) {
    println!("{}", {
        let name = title(&red);
        name.trim()
    });
    red.clear();
}

fn the_name(ready: bool, mut red: String, mut blue: String) {
    println!("{} {}",
        if ready { &red } else { &blue },
        {
            let pages = 3;
            pages
        }
    );
    red.clear();
    blue.clear();
}

fn each_name(ready: bool, red: String, blue: String) {
    println!("{}", if ready {
        let name = &red;
        name
    } else {
        &blue
    });
}

fn each_title(ready: bool, red: String, blue: String) {
    println!("{}", if ready { red.trim() } else { blue.trim() });
}

fn a_default(ready: bool, mut red: String) {
    println!("{} {}",
        if ready {
            red.trim()
        } else {
            red.clear();
            "empty"
        },
        {
            let count = 2;
            count
        }
    );
    red.clear();
}

fn a_later_choice(ready: bool, red: String, blue: String) {
    println!("{} {}",
        red.trim(),
        if ready { &blue } else { &red }
    );
}

fn numbers(ready: bool, first: &i32, last: i32) {
    println!("{}", if ready { first } else { &last });
}

fn two_strings(ready: bool) {
    println!("{}", if ready { "here" } else { "there" });
}

fn from_a_block(ready: bool, red: String, blue: String) {
    println!("{}", {
        let title = &red;
        if ready { title } else { &blue }
    });
}

fn check(ready: bool, red: String, blue: String) {
    let empty = String::new();
    assert_ne!(if ready { &red } else { &blue }, &empty);
}

fn an_earlier_name(mut title: String) {
    println!("{title} {}", {
        title.clear();
        2
    });
}

fn a_later_name(mut title: String) {
    println!("{} {}", title, {
        let pages = title.len();
        pages
    });
    title.clear();
}

fn main() {
    a_default(false, String::from("Red"));
}
