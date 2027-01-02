#![allow(unused)]
fn price(text: &str) -> i32 {
    text.parse().unwrap_or(0)
}

fn amount(mut text: String) -> i32 {
    let result = text.parse::<i32>();
    text.clear();
    result.unwrap()
}

fn number_and_error(text: &str) -> Result<usize, std::num::ParseIntError> {
    text.parse()
}

fn from_a_label(text: String) -> usize {
    number_and_error(&text).unwrap_or(4)
}

fn cents(text: String) -> i32 {
    text.trim().parse().unwrap()
}

fn discount(open: bool, text: String) -> bool {
    open && text.parse::<i32>().unwrap_or(0) < 10
}

fn the_price(text: &str) {
    println!("{}", text.parse::<i32>().unwrap_or(0) + 1);
}

fn another_ticket(first: &str, second: &str, ready: bool) -> u16 {
    let message = if ready { first.parse() } else { second.parse() };
    message.unwrap_or(0)
}

fn enough(text: &str) -> bool {
    text.parse::<i32>().is_ok()
}

fn age(answer: Result<i32, ()>) -> i32 {
    let next = answer;
    next.unwrap_or(1) + answer.unwrap_or(2)
}

fn label_length(answer: Result<String, i32>) -> usize {
    let s = answer.unwrap();
    s.len()
}
fn in_a_list(text: &str) {
    let list = vec![text.parse::<i32>(), text.parse::<i32>()];
    println!("{list:?}");
}

fn from_different_inputs(text: &str) -> f64 {
    let value = text.parse::<f64>();
    println!("{value:?}");
    value.unwrap_or(0.0)
}
fn print_result(text: &str) {
    println!("{:?}", text.parse::<i32>());
}
fn first_letter(text: &str) -> char {
    text.parse().unwrap_or('?')
}
fn first_line(text: &str) -> bool {
    text.parse().unwrap_or(false)
}

fn price_in_cents(n: i32) -> Result<i32, String> {
    Ok(n)
}
fn missing_price(text: String) -> Result<i32, String> {
    Err(text)
}

fn choose_a_price(head: &str, tail: &str, on_sale: bool) {
    let first = if on_sale {
        head.parse::<i32>()
    } else {
        tail.parse::<i32>()
    };
    let ok = first.is_ok();
    println!("{ok}");
    let amount = first.unwrap_or(0);
    println!("{amount}");
}

fn a_copy() {
    let answer: Result<i32, ()> = Ok(7);
    let saved = answer;
    println!("{saved:?} {answer:?}");
}

fn sold(out_of_stock: bool, text: String) -> Result<i32, String> {
    if out_of_stock { Err(text) } else { Ok(2) }
}

fn when_available(ready: bool, input: String) {
    let result = input.parse::<i32>();
    let available = ready && result.unwrap_or(1) > 0;
    println!("{available}");
}

fn sold_twice(ready: bool, message: String) {
    let price = sold(ready, message);
    let special = ready && price.unwrap() < 3;
    println!("{special}");
}
