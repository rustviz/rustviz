struct Counter(i32);

impl Counter {
    fn len(&mut self) -> usize {
        self.0 += 1;
        1
    }

    fn record(&self, entries: &mut Vec<i32>, at: usize) {
        entries.insert(at, self.0);
    }
}

trait Inspect {
    fn clear(&self) -> bool;
}

impl Inspect for Counter {
    fn clear(&self) -> bool {
        self.0 == 0
    }
}

fn choose(mut item: Counter) {
    let view = &item;
    let before = item.clear();
    let again = view.clear();
    let n = item.len();
}

fn pointers(s: &mut String, other: &String) {
    s.clone_from(other);
    (*s).clear();
    (&mut *s).reserve(1);
}

fn length(word: &str) -> usize {
    word.len()
}

fn reset(mut item: Option<String>) -> Option<String> {
    item.take()
}

fn two_inputs(item: &mut Counter, entries: &mut Vec<i32>) {
    let view = &*item;
    view.record(entries, 0);
    let old = &*entries;
    (&mut *item).record(entries, {
        let next = old.len();
        next
    });
}
