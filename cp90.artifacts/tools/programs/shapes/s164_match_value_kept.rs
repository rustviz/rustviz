fn build(keys: Vec<char>) -> String {
    let mut text = String::new();
    let mut saved = String::new();
    for key in keys {
        match key {
            '<' => {
                text.pop();
            }
            '#' => saved = text.clone(),
            other => text.push(other),
        }
    }
    println!("saved {saved}");
    text
}
