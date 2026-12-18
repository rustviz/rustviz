static mut LOG: Vec<String> = Vec::new();
static mut OTHER: Vec<String> = Vec::new();
fn save(v: Vec<String>) {
    unsafe {
        LOG = v;
        OTHER = vec![String::from("more")];
    }
}
fn main() { save(Vec::new()); }
