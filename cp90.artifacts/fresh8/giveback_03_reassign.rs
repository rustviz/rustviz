fn add_item(mut list: Vec<String>, item: &str) -> Vec<String> {
    list.push(item.to_string());
    list
}

fn print_all(list: &Vec<String>) {
    for item in list {
        println!("- {}", item);
    }
}

fn main() {
    let mut shopping = Vec::new();
    shopping = add_item(shopping, "bread");
    shopping = add_item(shopping, "cheese");
    print_all(&shopping);

    let backup = shopping.clone();
    shopping = add_item(shopping, "apples");
    println!("{} before, {} now", backup.len(), shopping.len());
}
