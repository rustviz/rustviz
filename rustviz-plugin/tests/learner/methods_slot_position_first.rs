// Fixed error[E0499]: cannot borrow `self.words` as mutable more than once at a time
struct Counter {
    words: Vec<(String, u32)>,
}

impl Counter {
    fn slot(&mut self, word: &str) -> &mut u32 {
        if let Some(i) = self.words.iter().position(|(known, _)| known == word) {
            return &mut self.words[i].1;
        }
        self.words.push((word.to_string(), 0));
        let last = self.words.len() - 1;
        &mut self.words[last].1
    }
}

fn main() {
    let mut counter = Counter { words: Vec::new() };
    for word in "tea milk tea".split(' ') {
        *counter.slot(word) += 1;
    }
    println!("{:?}", counter.words);
}
