fn choose(mut names: Vec<String>) -> String {
    let winner = loop {
        let name = names.remove(0);
        if names.is_empty() {
            break name;
        }
        println!("{name} is out");
    };
    format!("{winner} wins")
}
