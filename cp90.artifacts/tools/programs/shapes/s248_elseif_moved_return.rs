fn file(paper: String, kind: u32, done: &mut Vec<String>) -> String {
    if kind == 0 {
        return paper;
    } else if kind == 1 {
        done.push(paper);
    } else {
        println!("unknown kind for {paper}");
    }
    println!("{} done", done.len());
    String::from("filed")
}
