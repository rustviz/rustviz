fn main() {
    let first: Option<String> = None;
    let second: Result<String, i32> = Ok(String::from("plan b"));
    let chosen = if let Some(plan) = first {
        plan
    } else if let Ok(plan) = second {
        println!("using {plan}");
        plan
    } else {
        String::from("improvise")
    };
    println!("{chosen}");
}
