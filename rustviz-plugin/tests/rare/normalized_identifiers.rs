fn main() {
    let á = String::new();
    let r = &á;
    let _length = r.len();
    drop(á);
}
