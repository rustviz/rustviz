fn main() {
    let mut nickname: Option<String> = None;
    let name = String::from("Annabel");
    let shown = if name.len() > 5 {
        nickname.get_or_insert_with(|| String::from("Ann"))
    } else {
        &name
    };
    println!("{shown}");
    println!("{nickname:?}");
}
