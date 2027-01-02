#![allow(unused)]

fn the_number() {
    println!("{}", { 5 });
}

fn the_title() {
    println!("{:?}", { "red" });
}

fn a_sum() {
    println!("{}", { 1 + 2 });
}

fn repeated(mut n: i32) {
    println!("{} {}",
        { n += 1; 2 },
        { n += 1; 2 }
    );
    println!("{n}");
}

fn after_reading(text: String) {
    println!("{}", {
        let title = text;
        1
    });
}

fn after_writing(mut text: String) {
    println!("{}", {
        text.clear();
        1 + 2
    });
}

fn after_a_drop(text: String) {
    println!("{}", {
        let title = text;
        1 + 2
    });
}

fn a_pair(text: String) {
    println!("{:?}", {
        let title = text;
        (1, 2)
    });
}

fn two_prints(text: String) {
    println!("{}", {
        println!("{text}");
        "red"
    });
}

fn two_calculations(mut x: i32) {
    println!("{}", {
        x += 1;
        3 * (4 + 1)
    });
}

fn the_first_page() {
    println!("{:?}", { Some(1) });
}

fn a_comparison() {
    assert_eq!({ let title = String::new(); 1 }, 1);
}

fn a_choice(ready: bool) {
    println!("{}", if ready { 1 } else { 2 });
}

fn main() {
    repeated(4);
}
