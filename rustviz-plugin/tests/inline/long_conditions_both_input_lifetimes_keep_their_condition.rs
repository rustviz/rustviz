fn longest<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() { a } else { b }
}
pub fn f(s: String, s2: String, s3: String) {
    if s2.len() > 1 {
        drop(s);
    } else if s.len() > 1 {
        let r2 = longest(&s2,&s3);
        println!("{r2}");
    }
}
