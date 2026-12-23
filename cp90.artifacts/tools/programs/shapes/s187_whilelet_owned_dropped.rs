fn burn(mut papers: Vec<String>) -> usize {
    while let Some(paper) = papers.pop() {
        if paper.starts_with("keep") {
            println!("found {paper}");
            break;
        }
        drop(paper);
        println!("one burnt");
    }
    papers.len()
}
