use std::collections::HashMap;

fn main() {
    let mut hits: HashMap<&str, u32> = HashMap::new();
    let page = "home";
    let count = hits.entry(page).or_default();
    if *count == 0 {
        println!("first visit");
    }
    *count += 1;
    println!("{}", hits["home"]);
}
