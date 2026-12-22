fn compose<A, B>(first: A, second: B) -> impl Fn(String) -> String
where
    A: Fn(String) -> String,
    B: Fn(String) -> String,
{
    move |text| second(first(text))
}

fn main() {
    let suffix = String::from("!");
    let add_suffix = |text: String| text + &suffix;
    let upper = |text: String| text.to_uppercase();
    let loud = compose(add_suffix, upper);
    println!("{}", loud(String::from("hey")));
    println!("{suffix}");
}
