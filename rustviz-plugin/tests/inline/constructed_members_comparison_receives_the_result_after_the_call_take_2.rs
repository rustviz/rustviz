#[derive(Clone)]
struct Word(String);
enum Change { Added(Word) }
fn f(a: Word, b: Word) {
    let events = vec![Change::Added(a), Change::Added(b.clone())];
    drop(events);
    drop(b);
}
