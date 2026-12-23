fn append_all(target: &mut Vec<String>, extra: &[String]) {
    for item in extra {
        target.push(item.clone());
    }
}

fn count_letters(items: &[String]) -> usize {
    let mut letters = 0;
    for item in items {
        letters += item.len();
    }
    letters
}

fn main() {
    let mut fruits = vec![String::from("plum")];
    let citrus = vec![String::from("lime"), String::from("lemon")];

    append_all(&mut fruits, &citrus);
    let letters = count_letters(&fruits);

    println!("{} fruits, {} letters", fruits.len(), letters);
    println!("{} of them are citrus", citrus.len());
}
