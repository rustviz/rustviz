fn plain(weather: &str, note: String) {
    match weather {
        "storm" => println!("stay"),
        "rain" => drop(note),
        "snow" => println!("ski"),
        _ => println!("walk"),
    }
}
