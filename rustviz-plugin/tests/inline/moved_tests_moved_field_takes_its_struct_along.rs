struct P { name: Option<String>, id: String }
fn f(p: P, c: bool) {
    if let Some(a) = p.name && c {
        println!("{}", a);
    } else {
        println!("short");
    }
    println!("{}", p.id);
}
