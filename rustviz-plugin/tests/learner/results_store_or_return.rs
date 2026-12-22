// Fixed error[E0505]: cannot move out of `name` because it is borrowed
fn register(names: &mut Vec<String>, name: String) -> Result<usize, String> {
    for known in names.iter() {
        if *known == name {
            return Err(format!("{known} is taken"));
        }
    }
    let size = name.len();
    names.push(name);
    Ok(size)
}

fn main() {
    let mut names = vec![String::from("mia")];
    for name in ["leo", "mia"] {
        match register(&mut names, name.to_string()) {
            Ok(size) => println!("added {size} letters"),
            Err(problem) => println!("{problem}"),
        }
    }
    println!("{names:?}");
}
