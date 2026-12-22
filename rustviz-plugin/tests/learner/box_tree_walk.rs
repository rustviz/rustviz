struct Folder {
    name: String,
    children: Vec<Folder>,
}
fn main() {
    let docs = Folder { name: String::from("docs"), children: Vec::new() };
    let root = Folder { name: String::from("home"), children: vec![docs] };
    let mut to_visit = vec![root];
    while let Some(folder) = to_visit.pop() {
        println!("{}", folder.name);
        for child in folder.children {
            to_visit.push(child);
        }
    }
    println!("done");
}
