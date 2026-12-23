fn repeat_item<T: Clone>(item: &T, times: usize) -> Vec<T> {
    let mut result = Vec::new();
    for _ in 0..times {
        result.push(item.clone());
    }
    result
}

fn first_and_rest<T>(mut items: Vec<T>) -> Option<(T, Vec<T>)> {
    if items.is_empty() {
        return None;
    }
    let first = items.remove(0);
    Some((first, items))
}

fn main() {
    let word = String::from("echo");
    let echoes = repeat_item(&word, 3);
    println!("{} became {:?}", word, echoes);

    if let Some((first, rest)) = first_and_rest(echoes) {
        println!("first: {}, {} left", first, rest.len());
    }
}
