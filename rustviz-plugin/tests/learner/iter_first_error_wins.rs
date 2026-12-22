fn total_minutes(entries: &[&str], per_hour: u32) -> Result<u32, String> {
    let hours = entries
        .iter()
        .map(|entry| entry.parse::<u32>().map_err(|_| format!("bad entry {entry}")))
        .collect::<Result<Vec<_>, _>>()?;
    let minutes = hours.iter().map(|h| h * per_hour).sum();
    Ok(minutes)
}

fn main() {
    let mut entries = vec!["2", "3"];
    println!("{:?}", total_minutes(&entries, 60));
    entries.push("lots");
    println!("{:?}", total_minutes(&entries, 60));
}
