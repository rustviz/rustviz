struct Cfg { name: String, desc: String }
fn cfg() -> Cfg { Cfg { name: String::new(), desc: String::new() } }
fn main() {
    let a = cfg().name.len();
    let b = cfg().desc.len();
    let z = (cfg().name.len(), cfg().desc.len());
    println!("{} {} {:?}", a, b, z);
}
