struct Counter {
    words: Vec<String>,
    counts: Vec<u32>,
}
impl Counter {
    fn add(&mut self, word: &str) -> &mut u32 {
        let found = self.words.iter().position(|w| w == word);
        let i = match found {
            Some(i) => i,
            None => {
                self.words.push(word.to_string());
                self.counts.push(0);
                self.counts.len() - 1
            }
        };
        &mut self.counts[i]
    }
}
fn main() {
    let mut counter = Counter { words: vec![], counts: vec![] };
    for word in "to be or not to be".split(' ') {
        *counter.add(word) += 1;
    }
    let be = counter.add("be");
    *be += 10;
    println!("{:?} {:?}", counter.words, counter.counts);
}
