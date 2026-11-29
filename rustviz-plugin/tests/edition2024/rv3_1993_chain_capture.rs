fn main() {
    let o: Option<String> = None;
    if o.is_some() && let Some(x) = o && x.len() > 1 {
        let c2 = move || x.len();
        if true {
            return;
        }
    }
}
