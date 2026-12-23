struct Pair { a:String, b:String }
fn maybe(s:String)->Option<String>{Some(s)}
fn run(s:&String, p:Pair){
    if s.is_empty() {
        println!("{} {}", p.a, s);
        let Some(x) = maybe(p.a) else {
            let c = || s.len();
            return;
        };
    } else if s.is_empty() {
        println!("{}",p.a);
    } else {
        drop(p)
    }
}
