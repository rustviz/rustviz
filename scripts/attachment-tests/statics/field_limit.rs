struct Cfg { name: String, desc: String }
fn cfg() -> Cfg { Cfg { name: "name".to_owned(), desc: "info".to_owned() } }
fn main() {
    let size = cfg().name.as_str().len();
    let bytes = cfg().desc.as_bytes().to_vec();
    let r = &cfg().name;
    println!("{r} {size} {bytes:?}");
    let local = cfg();
    let n = local.desc.len();
    let same = cfg().name.starts_with(cfg().desc.as_str());
    println!("{n} {same}");
}
