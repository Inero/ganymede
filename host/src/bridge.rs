//! Typed JavaScript → Rust calls over a JSON boundary.
//!
//! Register handlers before passing the bridge to `Hermes::with_bridge`.
//! Handlers run synchronously on the JS thread. A renderer should send batches
//! to the GPUI thread through a channel, rather than touching GPUI entities here.
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::c_void,
    marker::PhantomData,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::NonNull,
    rc::Rc,
};

type Handler = Rc<dyn Fn(Value) -> Result<Value, String>>;

/// A registry of native operations. Clones share their handlers and captured state.
///
/// ```
/// use host::{bridge::Bridge, hermes::Hermes};
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct TextNode { id: u32, text: String }
///
/// let (sender, receiver) = std::sync::mpsc::sync_channel(2);
/// let mut bridge = Bridge::new();
/// bridge.register("renderer.commit", move |nodes: Vec<TextNode>| {
///     let accepted = nodes.len();
///     sender.try_send(nodes).map_err(|error| error.to_string())?;
///     Ok(accepted)
/// })?;
/// let mut runtime = Hermes::with_bridge(bridge)?;
/// assert_eq!(runtime.evaluate(
///     "native.call('renderer.commit', [{id: 1, text: 'Hello'}])", "app.js"
/// )?, "1");
/// // Consume queued batches on the GPUI thread in the application's renderer.
/// assert_eq!(receiver.recv().unwrap()[0].text, "Hello");
/// # Ok::<(), String>(())
/// ```
#[derive(Clone, Default)]
pub struct Bridge {
    handlers: BTreeMap<String, Handler>,
}

impl Bridge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a named operation with a typed payload and return value.
    /// Both types must be JSON-compatible; handler errors become JS exceptions.
    /// Use a `Vec<Command>` payload to submit an entire rendering batch at once.
    pub fn register<A, R>(
        &mut self,
        name: impl Into<String>,
        handler: impl Fn(A) -> Result<R, String> + 'static,
    ) -> Result<(), String>
    where
        A: DeserializeOwned,
        R: Serialize,
    {
        let name = name.into();
        if name.trim().is_empty() {
            return Err("native operation name cannot be empty".into());
        }
        if self.handlers.contains_key(&name) {
            return Err(format!("native operation already registered: {name}"));
        }
        let operation = name.clone();
        self.handlers.insert(
            name,
            Rc::new(move |payload| {
                let args = serde_json::from_value(payload)
                    .map_err(|error| format!("invalid payload for {operation}: {error}"))?;
                let result = handler(args)?;
                serde_json::to_value(result).map_err(|error| error.to_string())
            }),
        );
        Ok(())
    }

    fn call(&self, name: &str, payload: &str) -> Result<String, String> {
        let handler = self
            .handlers
            .get(name)
            .ok_or_else(|| format!("unknown native operation: {name}"))?;
        let payload = serde_json::from_str(payload).map_err(|error| error.to_string())?;
        serde_json::to_string(&handler(payload)?).map_err(|error| error.to_string())
    }
}

/// Owns the C++ runtime and its callback context. Neither can leave the JS thread.
/// C++ must be destroyed before the boxed bridge it calls into.
pub(crate) struct Runtime {
    pointer: NonNull<c_void>,
    bridge: Box<Bridge>,
    _thread: PhantomData<Rc<()>>,
}

impl Runtime {
    pub(crate) fn new(bridge: Bridge) -> Result<Self, String> {
        let mut bridge = Box::new(bridge);
        let mut error = Output::default();
        // SAFETY: the boxed context has a stable address for the runtime's lifetime.
        // Callback buffers are released by the Rust release callback, not C++ free.
        let pointer = unsafe {
            ganymede_hermes_new(
                &mut error,
                crate::native_math::add,
                (&mut *bridge as *mut Bridge).cast(),
                invoke,
                release,
            )
        };
        let pointer = NonNull::new(pointer).ok_or_else(|| error.into_string())?;
        Ok(Self {
            pointer,
            bridge,
            _thread: PhantomData,
        })
    }

    pub(crate) fn bridge(&self) -> Bridge {
        (*self.bridge).clone()
    }

    pub(crate) fn as_ptr(&mut self) -> *mut c_void {
        self.pointer.as_ptr()
    }

    pub(crate) fn evaluate(&mut self, source: &str, url: &str) -> Result<String, String> {
        let mut output = Output::default();
        // SAFETY: the runtime is live, exclusively borrowed on its creating thread;
        // UTF-8 input buffers remain valid until the synchronous call returns.
        let ok = unsafe {
            ganymede_hermes_eval(
                self.as_ptr(),
                source.as_ptr(),
                source.len(),
                url.as_ptr(),
                url.len(),
                &mut output,
            )
        };
        let text = output.into_string();
        if ok { Ok(text) } else { Err(text) }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: unique ownership; the callback context is still alive here.
        unsafe { ganymede_hermes_delete(self.pointer.as_ptr()) };
    }
}

// C++-allocated result of runtime creation or evaluation.
#[repr(C)]
#[derive(Default)]
struct Output {
    data: *mut u8,
    len: usize,
}

impl Output {
    fn into_string(self) -> String {
        if self.data.is_null() {
            return String::new();
        }
        // SAFETY: C++ supplies len initialized bytes. Drop releases the buffer
        // after it has been copied into Rust-owned storage.
        unsafe {
            String::from_utf8_lossy(std::slice::from_raw_parts(self.data, self.len)).into_owned()
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if !self.data.is_null() {
            // SAFETY: only C++ allocates these buffers, each freed exactly once.
            unsafe { ganymede_hermes_free(self.data) };
        }
    }
}

// Rust-allocated response to a native callback. Kept distinct from Output so the
// two allocators cannot accidentally free one another's allocations.
#[repr(C)]
struct Response {
    data: *mut u8,
    len: usize,
}

extern "C" fn invoke(
    context: *mut c_void,
    name: *const u8,
    name_len: usize,
    payload: *const u8,
    payload_len: usize,
    output: *mut Response,
) -> bool {
    // Never unwind a Rust handler panic through C++/JSI frames.
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: C++ calls synchronously with valid UTF-8 buffers and the boxed
        // context owned by Runtime. All access remains on the JS thread.
        let (bridge, name, payload) = unsafe {
            (
                &*context.cast::<Bridge>(),
                std::str::from_utf8(std::slice::from_raw_parts(name, name_len)),
                std::str::from_utf8(std::slice::from_raw_parts(payload, payload_len)),
            )
        };
        bridge.call(
            name.map_err(|e| e.to_string())?,
            payload.map_err(|e| e.to_string())?,
        )
    }))
    .unwrap_or_else(|_| Err("native handler panicked".into()));
    let ok = result.is_ok();
    let text = result.unwrap_or_else(|error| error);
    let bytes = text.into_bytes().into_boxed_slice();
    let len = bytes.len();
    let data = Box::into_raw(bytes).cast::<u8>();
    // SAFETY: C++ supplies an initialized, exclusively borrowed response slot.
    unsafe { *output = Response { data, len } };
    ok
}

extern "C" fn release(data: *mut u8, len: usize) {
    // SAFETY: C++ invokes this exactly once for a boxed slice returned by invoke.
    unsafe { drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, len))) };
}

unsafe extern "C" {
    fn ganymede_hermes_new(
        error: *mut Output,
        math_add: extern "C" fn(f64, f64) -> f64,
        context: *mut c_void,
        invoke: extern "C" fn(
            *mut c_void,
            *const u8,
            usize,
            *const u8,
            usize,
            *mut Response,
        ) -> bool,
        release: extern "C" fn(*mut u8, usize),
    ) -> *mut c_void;
    fn ganymede_hermes_delete(runtime: *mut c_void);
    fn ganymede_hermes_eval(
        runtime: *mut c_void,
        source: *const u8,
        source_len: usize,
        url: *const u8,
        url_len: usize,
        output: *mut Output,
    ) -> bool;
    fn ganymede_hermes_free(data: *mut u8);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hermes::Hermes;
    use serde::Deserialize;
    use std::{cell::Cell, sync::mpsc};

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
    enum Command {
        CreateText { id: u32, text: String },
        Remove { id: u32 },
    }

    #[test]
    fn submits_typed_render_batches_to_a_channel_across_reload() {
        let (sender, receiver) = mpsc::channel();
        let mut bridge = Bridge::new();
        bridge
            .register("renderer.commit", move |commands: Vec<Command>| {
                let accepted = commands.len();
                sender.send(commands).map_err(|error| error.to_string())?;
                Ok(serde_json::json!({"accepted": accepted}))
            })
            .unwrap();
        let mut runtime = Hermes::with_bridge(bridge).unwrap();
        let source = r#"native.call('renderer.commit', [
            {op: 'createText', id: 1, text: 'hello\u0000world 👋'},
            {op: 'remove', id: 2}
        ]).accepted"#;
        assert_eq!(runtime.evaluate(source, "renderer.js").unwrap(), "2");
        assert_eq!(
            receiver.recv().unwrap(),
            vec![
                Command::CreateText {
                    id: 1,
                    text: "hello\0world 👋".into()
                },
                Command::Remove { id: 2 },
            ]
        );
        assert_eq!(runtime.reload(source, "renderer.js").unwrap(), "2");
        assert_eq!(receiver.recv().unwrap().len(), 2);
        // Failed reload preserves the previous runtime and its registrations.
        assert!(
            runtime
                .reload("throw new Error('reload failed')", "bad.js")
                .is_err()
        );
        assert_eq!(
            runtime
                .evaluate("native.call('renderer.commit', []).accepted", "renderer.js")
                .unwrap(),
            "0"
        );
        assert!(receiver.recv().unwrap().is_empty());
        assert!(
            runtime
                .evaluate(
                    "native.call('renderer.commit', [{op: 'remove', id: 'invalid'}])",
                    "invalid.js"
                )
                .unwrap_err()
                .contains("invalid payload for renderer.commit")
        );
        assert!(matches!(
            receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
    }

    #[test]
    fn round_trips_json_and_reports_errors_without_breaking_the_runtime() {
        let mut bridge = Bridge::new();
        bridge.register("echo", |value: Value| Ok(value)).unwrap();
        bridge
            .register("fail", |(): ()| -> Result<(), String> {
                Err("commit rejected\0👋".into())
            })
            .unwrap();
        bridge
            .register("panic", |(): ()| -> Result<(), String> {
                panic!("handler bug")
            })
            .unwrap();
        let mut runtime = Hermes::with_bridge(bridge).unwrap();
        let json = r#"{ "nested": [true, null, 2.5, "hello\u0000👋"], "empty": {} }"#;
        let output = runtime
            .evaluate(
                &format!("JSON.stringify(native.call('echo', {json}))"),
                "echo.js",
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&output).unwrap(),
            serde_json::from_str::<Value>(json).unwrap()
        );
        assert_eq!(
            runtime
                .evaluate("native.call('echo') === null", "empty.js")
                .unwrap(),
            "true"
        );
        for (source, message) in [
            (
                "native.call('missing', {})",
                "unknown native operation: missing",
            ),
            ("native.call('fail')", "commit rejected\0👋"),
            ("native.call('panic')", "native handler panicked"),
            ("native.call(42, {})", "expects an operation name"),
            ("native.call('echo', undefined)", "JSON serializable"),
        ] {
            let error = runtime.evaluate(source, "errors.js").unwrap_err();
            assert!(error.contains(message), "{error}");
        }
        assert!(
            runtime
                .evaluate(
                    "const cycle = {}; cycle.self = cycle; native.call('echo', cycle)",
                    "cycle.js"
                )
                .is_err()
        );
        assert_eq!(
            runtime
                .evaluate("native.call('echo', 42)", "recovery.js")
                .unwrap(),
            "42"
        );
    }

    #[test]
    fn contexts_are_independent_and_handlers_outlive_their_runtimes() {
        let state = Rc::new(Cell::new(0));
        let weak = Rc::downgrade(&state);
        let mut bridge = Bridge::new();
        bridge
            .register("next", move |(): ()| {
                state.set(state.get() + 1);
                Ok(state.get())
            })
            .unwrap();
        assert!(bridge.register("next", |(): ()| Ok(999)).is_err());
        assert!(bridge.register(" ", |(): ()| Ok(())).is_err());
        let mut first = Hermes::with_bridge(bridge.clone()).unwrap();
        let mut second = Hermes::with_bridge(bridge).unwrap();
        assert_eq!(
            first.evaluate("native.call('next')", "first.js").unwrap(),
            "1"
        );
        first.reload("1", "reload.js").unwrap();
        drop(first);
        assert_eq!(
            second.evaluate("native.call('next')", "second.js").unwrap(),
            "2"
        );
        drop(second);
        assert!(weak.upgrade().is_none(), "callback context leaked");
    }
}
