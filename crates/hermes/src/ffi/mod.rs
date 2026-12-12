use crate::{Error, console};
use std::{ffi::c_void, marker::PhantomData, ptr::NonNull, rc::Rc};

/// The native runtime is confined to the thread that creates it.
pub(super) struct NativeRuntime {
    raw: NonNull<c_void>,
    _thread_bound: PhantomData<Rc<()>>,
}

impl NativeRuntime {
    pub(super) fn new() -> Result<Self, Error> {
        let mut error = Bytes::default();
        // SAFETY: The bridge initializes `error` and transfers runtime ownership.
        let raw = unsafe { ganymede_hermes_create(&mut error, console::log) };
        let message = error.into_string();
        let raw = NonNull::new(raw).ok_or(Error(message))?;
        Ok(Self {
            raw,
            _thread_bound: PhantomData,
        })
    }

    pub(super) fn evaluate(&mut self, source: &str) -> Result<String, Error> {
        let mut output = Bytes::default();
        // SAFETY: The runtime is exclusively borrowed on its owning thread.
        // Source and output remain valid for the call and are not retained.
        let success = unsafe {
            ganymede_hermes_evaluate(
                self.raw.as_ptr(),
                source.as_ptr(),
                source.len(),
                &mut output,
            )
        };
        let text = output.into_string();
        if success { Ok(text) } else { Err(Error(text)) }
    }
}

impl Drop for NativeRuntime {
    fn drop(&mut self) {
        // SAFETY: This uniquely owned runtime is destroyed once on its owning thread.
        unsafe { ganymede_hermes_destroy(self.raw.as_ptr()) };
    }
}

#[repr(C)]
#[derive(Default)]
struct Bytes {
    data: *mut u8,
    len: usize,
}

impl Bytes {
    fn into_string(self) -> String {
        let text = if self.len == 0 {
            String::new()
        } else {
            // SAFETY: The bridge returns `len` initialized bytes owned by this result.
            let bytes = unsafe { std::slice::from_raw_parts(self.data, self.len) };
            String::from_utf8_lossy(bytes).into_owned()
        };
        // SAFETY: This allocation came from the bridge; freeing null is valid.
        unsafe { ganymede_hermes_free(self.data) };
        text
    }
}

unsafe extern "C" {
    fn ganymede_hermes_create(
        error: *mut Bytes,
        log: unsafe extern "C" fn(*const console::Argument, usize) -> bool,
    ) -> *mut c_void;
    fn ganymede_hermes_destroy(runtime: *mut c_void);
    fn ganymede_hermes_evaluate(
        runtime: *mut c_void,
        source: *const u8,
        len: usize,
        output: *mut Bytes,
    ) -> bool;
    fn ganymede_hermes_free(data: *mut u8);
}
