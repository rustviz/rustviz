fn announce(names: Vec<String>, list: String) {
    for name in names {
        let line = format!("{name} from {list}");
        println!("{line}");
        drop(line);
    }
    drop(list);
    println!("list closed");
}
