fn go(slot:Option<(String,String)>,gate:Option<u8>,ok:bool)->Option<()> {
    match slot {
        Some((x,y)) if ok => drop((x,y)),
        _ => (),
    }
    gate?;
    Some(())
}
