use std::collections::HashMap;

fn count_word(counts: &mut HashMap<String, u32>, word: &str) {
    if let Some(count) = counts.get_mut(word) {
        *count += 1;
    } else {
        println!("new");
        counts.insert(word.to_string(), 1);
    }
}
