//! A.
#![no_std]

/// Somme.
pub fn a() -> u32 {
    bee::b() + c()
}

#[cfg(feature = "avec-c")]
fn c() -> u32 {
    cc::c()
}

#[cfg(not(feature = "avec-c"))]
fn c() -> u32 {
    0
}
