use std::future::Future;

fn save(path: String) -> impl Future<Output = usize> {
    async move {
        println!("saving {path}");
        path.len()
    }
}

fn main() {
    let path = String::from("notes.txt");
    let backup = path.clone();
    let job = save(path);
    let check = async {
        println!("checking {backup}");
    };
    drop(check);
    println!("{backup}");
    drop(job);
}
