pub fn f(mut v: Vec<usize>) {
    #[cfg(not(explicit))]
    v.push(v.len());
    #[cfg(explicit)]
    (&mut v).push(v.len());
}

// Accepted. --cfg explicit gives E0502 at v.len() on L5. The earlier
// explicit mutable borrow of v is still needed by the call.
