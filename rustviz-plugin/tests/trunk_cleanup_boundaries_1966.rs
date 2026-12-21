struct Trace;

impl Drop for Trace {
    fn drop(&mut self) {
        println!("payload");
    }
}

fn finish(value: Option<Trace>) {
    let Some(payload) = value else {
        return;
    };
    drop(payload);
    let count = 1;
    std::hint::black_box(count);
}

fn main() {
    finish(Some(Trace));
    finish(None);
}
