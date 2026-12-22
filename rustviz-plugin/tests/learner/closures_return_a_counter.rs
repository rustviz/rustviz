// Fixed error[E0373]: closure may outlive the current function
fn numbered(prefix: String, start: u32) -> impl FnMut(&str) -> String {
    let mut next = start;
    move |text| {
        let line = format!("{prefix}{next} {text}");
        next += 1;
        line
    }
}

fn main() {
    let mut step = numbered(String::from("#"), 1);
    for text in ["mix", "", "bake"] {
        if text.is_empty() {
            continue;
        }
        println!("{}", step(text));
    }
    println!("{}", step("eat"));
}
