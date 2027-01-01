#![allow(unused)]

fn books() {
    let titles = vec!["Sea".to_string(), "Sky".to_string()];
    println!("{titles:?}");
}

fn page() {
    let name = "Book".to_string();
    let n = "Book".len();
    let lower = "Book".to_lowercase();
    let empty = "".is_empty();
}

fn name() -> String {
    "Pine".to_owned()
}

fn no_name() {
    "Lake".to_string();
}

fn print() {
    println!("{}", "Home".to_string());
}

fn add(mut v: Vec<String>) {
    v.push("Book".to_string());
}

fn length() -> usize {
    "Sea".to_string().len()
}

fn message() {
    let label = r#"tall "tree""#.to_string();
    let n = ("ABC").len();
    let name = ("Book").to_uppercase();
}

fn scores(){
    let scores = vec!["ab".len(),"c".len()];
    let empty = vec!["Book".to_string();0];
}

fn repeated() {
    let words = vec!["hello".to_string();3];
}
