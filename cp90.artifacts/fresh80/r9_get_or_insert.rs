fn ensure<'a>(tags: &'a mut Vec<String>, tag: &str) -> &'a String {
    let found = tags.iter().position(|known| known == tag);
    match found {
        Some(index) => &tags[index],
        None => {
            tags.push(tag.to_string());
            &tags[tags.len() - 1]
        }
    }
}

fn main() {
    let mut tags = vec![String::from("rust")];

    let known = ensure(&mut tags, "rust");
    println!("Tag: {}", known);

    let added = ensure(&mut tags, "beginner");
    println!("Tag: {}", added);

    println!("All tags: {:?}", tags);
}
