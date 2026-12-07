// shape: fields: struct update that moves one field, then one that takes only Copy fields.
// Found by ver13b (probes/fresh/f04_struct_update_copy_only.rs).
#[derive(Debug)]
struct Config {
    name: String,
    tags: Vec<String>,
    level: u8,
    verbose: bool,
}
fn main() {
    let base = Config { name: String::from("base"), tags: vec![String::from("t")], level: 1, verbose: false };
    let dev = Config { name: String::from("dev"), verbose: true, ..base };
    println!("{}", base.name);
    let quiet = Config { tags: Vec::new(), name: base.name.clone(), ..dev };
    println!("{:?} {}", quiet, dev.name);
}
