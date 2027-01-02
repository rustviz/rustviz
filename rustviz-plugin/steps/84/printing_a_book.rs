#![allow(unused)]

fn book() -> String {
    String::from("Rust")
}

fn a_choice(ready: bool, red: String, blue: String) {
    println!("{}", if ready { red } else { blue });
}

fn a_title(ready: bool, red: String, blue: String) {
    println!("{}", if ready {
        red
    } else {
        blue
    });
}

fn a_block(red: String) {
    println!("{}", { red });
}

fn copy_the_title(red: String) {
    println!("{}", { red.clone() });
    println!("{}", red);
}

fn two_names(red: String, blue: String) {
    println!("{}", {
        let first = red;
        let second = blue;
        first
    });
}

fn an_extra_book(ready: bool, red: String, blue: String) {
    println!("{}", if ready {
        let extra = book();
        red
    } else {
        blue
    });
}

fn two_fresh_titles(ready: bool) {
    println!("{}", if ready { book() } else { book() });
}

fn longer(ready: bool, red: String, blue: String) {
    let page = format!("{}", if ready && red.len() > 3 {
        red
    } else {
        blue
    });
    println!("{page}");
}

fn match_title(ready: bool, red: String, blue: String) {
    println!("{}", match ready {
        true => red,
        false => blue,
    });
}

fn another_book(ready: bool, red: String, blue: String) {
    println!("{}", if ready { red.clone() } else { blue });
    println!("{}", red);
}

fn two_books(first: bool, second: bool, a: String, b: String) {
    println!("{} {}",
        if first { a } else { book() },
        if second { b } else { book() }
    );
}

fn twice(ready: bool, red: String, blue: String) {
    println!("{0} {0}", if ready { red } else { blue });
}

fn check(ready: bool) {
    assert_eq!(if ready { book() } else { book() }, book());
}

fn two_lists(ready: bool, x: i32, y: i32) {
    println!("{:?}", if ready { vec![x] } else { vec![y] });
}

fn in_an_option(red: String) {
    println!("{:?}", { Some(red) });
}

fn in_a_list(ready: bool, red: String, blue: String) {
    println!("{:?}", if ready {
        vec![&red]
    } else {
        vec![&blue]
    });
}

fn move_a_name(ready: bool, red: String, blue: String) {
    println!("{} {}",
        if ready { red } else { blue },
        {
            let pages = 12;
            pages
        }
    );
}

fn main() {
    a_title(true, String::from("Red"), String::from("Blue"));
}
