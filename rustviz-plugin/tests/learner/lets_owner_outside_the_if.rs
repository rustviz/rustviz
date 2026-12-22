// Fixed error[E0597]: `typed` does not live long enough
fn main() {
    let args = ["run", "--name=Ida"];
    let typed;
    let mut name = "guest";
    if let Some(option) = args.last() {
        typed = option.replace("--name=", "");
        if !typed.is_empty() {
            name = typed.as_str();
        }
    }
    println!("hello {name}");
    println!("{} arguments", args.len());
}
