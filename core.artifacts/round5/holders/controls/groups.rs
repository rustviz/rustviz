struct H<'a>(&'a String);
impl Drop for H<'_> { fn drop(&mut self) {} }
struct J<'a>(&'a String);
impl Drop for J<'_> { fn drop(&mut self) {} }

fn named(mut s:String) {
    let a=H(&s);
    {
        let b=H(&s);
        let n=0;
    }
    let m=1;
}

fn together(mut s:String) {
    let (a,b)=(&H(&s),&H(&s));
    let _k=s.len();
}

fn different(mut s:String) {
    let a=&H(&s);
    {
        let b=&J(&s);
        let n=0;
    }
    let m=1;
}

fn through(mut s:String) {
    let a=&(H(&s),1);
    {
        let b=&(H(&s),1);
        {
            let c=&(H(&s),1);
            let n=0;
        }
        let k=&b.0;
    }
    let m=&a.0;
}

fn join(mut s:String,c:bool) {
    let a = if c {
        &(H(&s),1)
    } else {
        &(H(&s),2)
    };
    let n=0;
    let k=&a.0;
}

fn series(s:String) {
    {
        let a=&H(&s);
        let n=0;
    }
    {
        let b=&H(&s);
        let m=1;
    }
}

fn two_loops(v:Vec<String>) {
    for x in &v {
        for y in &v {
            let n = x.len()+y.len();
        }
    }
}
