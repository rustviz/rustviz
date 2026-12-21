fn main() {
    let collect = |limit: usize| -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 0;
        loop {
            let item = format!("item{i}");
            if i == limit {
                break;
            }
            out.push(item);
            i += 1;
        }
        out
    };
    let v = collect(2);
    println!("{:?}", v);
}
