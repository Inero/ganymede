use std::io::{self, Write};

#[repr(C)]
pub(crate) struct Argument {
    data: *const u8,
    len: usize,
}

// The C++ adapter lends UTF-8 argument buffers for the duration of this call.
pub(crate) unsafe extern "C" fn log(arguments: *const Argument, count: usize) -> bool {
    // Keep Rust panics from unwinding through Hermes's C++ frames.
    std::panic::catch_unwind(|| {
        let arguments = if count == 0 {
            &[]
        } else {
            // SAFETY: The adapter provides `count` initialized arguments, alive
            // until this callback returns. No pointer is retained by Rust.
            unsafe { std::slice::from_raw_parts(arguments, count) }
        };
        let mut output = io::stdout().lock();
        for (index, argument) in arguments.iter().enumerate() {
            if index != 0 {
                output.write_all(b" ")?;
            }
            if argument.len != 0 {
                // SAFETY: Each argument borrows `len` initialized UTF-8 bytes
                // from a C++ string that remains alive throughout this call.
                let bytes = unsafe { std::slice::from_raw_parts(argument.data, argument.len) };
                output.write_all(bytes)?;
            }
        }
        output.write_all(b"\n")?;
        output.flush()
    })
    .is_ok_and(|result: io::Result<()>| result.is_ok())
}
