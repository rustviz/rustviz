use std::sync::Mutex;

fn main() {
    let total = Mutex::new(0);
    {
        let mut guard = total.lock().unwrap();
        *guard += 5;
    }
    let mut guard = total.lock().unwrap();
    if *guard > 3 {
        *guard = 3;
    }
    drop(guard);
    println!("{}", total.into_inner().unwrap());
}
