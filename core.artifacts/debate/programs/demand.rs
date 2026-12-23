fn require_send(_: impl Send) {}
pub fn f(p: *const u8) -> *const u8 {
    let r = &p;
    require_send(|| {
        #[cfg(read)]
        let _q = p;
    });
    *r
}

// Accepted. bw0 issued at bb0[1], *r read on L8. --cfg read gives E0277
// at L4. The new capture &*const u8 fails the closure's Send bound.
