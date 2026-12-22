use std::sync::Mutex;

fn add(store: &Mutex<Vec<u32>>, n: u32) -> Result<usize, String> {
    let mut list = match store.try_lock() {
        Ok(guard) => guard,
        Err(_) => return Err(String::from("busy")),
    };
    list.push(n);
    Ok(list.len())
}

fn main() {
    let store = Mutex::new(Vec::new());
    let size = add(&store, 7);
    let list = store.lock().unwrap();
    println!("{:?} {:?}", size, list);
}
