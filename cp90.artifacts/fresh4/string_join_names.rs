fn join_names(names: &[String]) -> String {
    let mut result = String::new();
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            result.push_str(", ");
        }
        result.push_str(name);
    }
    result
}

fn main() {
    let names = vec![
        String::from("Ada"),
        String::from("Grace"),
        String::from("Linus"),
    ];
    let joined = join_names(&names);
    println!("{} people: {}", names.len(), joined);
}
