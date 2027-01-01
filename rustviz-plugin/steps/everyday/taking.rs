fn refill(mut item: Option<String>) -> String {
    let saved = item.unwrap_or({
        item = Some(String::from("again"));
        String::from("backup")
    });
    let other = item.unwrap();
    println!("{}", other);
    saved
}

fn copy_first(mut item: Option<i32>) -> i32 {
    let saved = item.unwrap_or({
        item = Some(5);
        3
    });
    let next = item.unwrap();
    saved + next
}

fn fresh(s: String) -> String {
    Some(s).unwrap()
}

fn star(item: &Option<i32>) -> i32 {
    (*item).unwrap_or(4)
}

fn message(item: Option<String>, why: &str) -> String {
    item.expect(why)
}

fn fallback(item: Option<String>, spare: String) -> String {
    item.unwrap_or(spare)
}
