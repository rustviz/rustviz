fn find(v: &Vec<String>) -> &String {
    v.first().unwrap_or_else(|| panic!("empty {}", v.len()))
}
fn main() {
    let v = vec![String::from("a")];
    let f = find(&v);
    println!("{}", f);
    let w = v;
    println!("{}", w.len());
}
