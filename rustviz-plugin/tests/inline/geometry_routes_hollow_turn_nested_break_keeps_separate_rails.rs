// combo: let_else + val_jump + labeled_loop: let ... else { break 'outer val; } moves an outer value out on failure while keeping it unmoved on success
fn take_first_pair(mut a: Option<String>, b: Option<String>) -> String {
    'outer: loop {
        let fallback = String::from("none");
        let Some(x) = a.take() else {
            break 'outer fallback;
        };
        let Some(y) = b else {
            break 'outer x;
        };
        break 'outer format!("{x}-{y}");
    }
}

fn main() {
    let _ = take_first_pair(Some(String::from("a")), None);
}
