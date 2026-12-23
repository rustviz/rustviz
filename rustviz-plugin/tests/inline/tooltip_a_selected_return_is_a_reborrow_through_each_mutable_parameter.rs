fn pick<'a>(c:bool,m:&'a mut String,n:&'a mut String)->&'a mut String{
    if c { m } else { n }
}
fn copied<'a>(c:bool,m:&'a String,n:&'a String)->&'a String{
    if c { m } else { n }
}
