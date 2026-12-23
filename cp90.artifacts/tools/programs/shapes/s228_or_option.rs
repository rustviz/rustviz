fn plan(sun: Option<u32>, rain: Option<u32>) -> Option<u32> {
    let mut hours = sun;
    if sun.is_none() || rain.is_some() {
        hours = rain;
    }
    if hours.is_some() && sun.is_some() {
        println!("a mixed day");
    }
    println!("{hours:?}");
    hours
}
