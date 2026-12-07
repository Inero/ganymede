//! Native implementation of the TypeScript API in this folder.

pub(crate) extern "C" fn add(a: f64, b: f64) -> f64 {
    a + b
}
