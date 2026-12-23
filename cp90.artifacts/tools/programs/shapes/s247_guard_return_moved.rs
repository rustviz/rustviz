fn route(package: String, zone: u32, local: &mut Vec<String>) -> Option<String> {
    match zone {
        0 => return None,
        z if z < 5 => local.push(package),
        z => {
            println!("zone {z} is far away");
            return Some(package);
        }
    }
    println!("{} local", local.len());
    None
}
