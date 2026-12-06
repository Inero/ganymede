use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    io::{self, BufRead, Write},
    ptr::NonNull,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

extern "C" {
    fn vm_new() -> *mut c_void;
    fn vm_free(vm: *mut c_void);
    fn vm_set_fetch(
        vm: *mut c_void,
        callback: extern "C" fn(*mut c_void, *const c_char),
        context: *mut c_void,
    );
    fn vm_enable_dev(
        vm: *mut c_void,
        emit: extern "C" fn(*const c_char, *const c_char),
    ) -> *mut c_void;
    fn inspector_send(inspector: *mut c_void, message: *const c_char);
    fn inspector_free(inspector: *mut c_void);
    fn vm_eval_source(vm: *mut c_void, bytes: *const c_char, len: usize, url: *const c_char)
        -> i32;
    fn vm_tick(vm: *mut c_void) -> i32;
    fn vm_click(vm: *mut c_void, id: u32) -> i32;
    fn vm_tree(vm: *mut c_void) -> *const c_char;
    fn vm_error(vm: *mut c_void) -> *const c_char;
}
#[derive(Clone, Deserialize, Serialize)]
pub struct Node {
    pub id: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
    pub children: Vec<Node>,
}
impl Node {
    pub fn loading() -> Self {
        Self {
            id: 0,
            kind: "text".into(),
            text: "Loading JavaScript…".into(),
            children: vec![],
        }
    }
}
pub enum Bundle {
    File(std::path::PathBuf),
    #[cfg(feature = "embedded-app")]
    Embedded(&'static [u8]),
}
pub enum Command {
    Eval(String, String),
    Click(u32),
    NetworkComplete(Value),
    Stop,
}
pub enum Event {
    Tree(Node),
    Error(String),
    Recovered,
}
struct Vm(NonNull<c_void>);
impl Drop for Vm {
    fn drop(&mut self) {
        unsafe { vm_free(self.0.as_ptr()) }
    }
}
pub(super) fn emit(event: Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{}", event);
}
extern "C" fn debugger_message(kind: *const c_char, message: *const c_char) {
    unsafe {
        emit(
            json!({"type": CStr::from_ptr(kind).to_string_lossy(), "message": CStr::from_ptr(message).to_string_lossy()}),
        );
    }
}
// This handle only calls the explicitly thread-safe CDP ingress. Hermes itself
// is accessed exclusively by the worker. C++ invalidates the handle on teardown.
struct Inspector(*mut c_void);
unsafe impl Send for Inspector {}
impl Inspector {
    fn send(&self, message: &str) {
        if let Ok(message) = CString::new(message) {
            unsafe {
                inspector_send(self.0, message.as_ptr());
            }
        }
    }
}
impl Drop for Inspector {
    fn drop(&mut self) {
        unsafe {
            inspector_free(self.0);
        }
    }
}
impl Vm {
    fn error(&self) -> String {
        unsafe {
            CStr::from_ptr(vm_error(self.0.as_ptr()))
                .to_string_lossy()
                .into_owned()
        }
    }
    fn eval(&self, bytes: &[u8], url: &str) -> Result<(), String> {
        let url = CString::new(url).map_err(|e| e.to_string())?;
        if unsafe {
            vm_eval_source(
                self.0.as_ptr(),
                bytes.as_ptr().cast(),
                bytes.len(),
                url.as_ptr(),
            )
        } != 0
        {
            Err(self.error())
        } else {
            Ok(())
        }
    }
    fn tree(&self) -> Option<String> {
        unsafe {
            let p = vm_tree(self.0.as_ptr());
            if p.is_null() {
                None
            } else {
                Some(CStr::from_ptr(p).to_string_lossy().into_owned())
            }
        }
    }
}

pub fn start(
    bundle: Bundle,
    dev: bool,
) -> (Sender<Command>, Receiver<Event>, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let (events, updates) = mpsc::channel();
    let input = tx.clone();
    let network_sender = tx.clone();
    let worker = thread::spawn(move || {
        let mut network = Box::new(crate::network::FetchContext {
            sender: network_sender,
            dev,
        });
        let Some(ptr) = NonNull::new(unsafe { vm_new() }) else {
            let _ = events.send(Event::Error("Hermes initialization failed".into()));
            return;
        };
        let vm = Vm(ptr);
        unsafe {
            vm_set_fetch(
                vm.0.as_ptr(),
                crate::network::fetch,
                (&mut *network as *mut crate::network::FetchContext).cast(),
            );
        }
        if dev {
            let inspector = Inspector(unsafe { vm_enable_dev(vm.0.as_ptr(), debugger_message) });
            thread::spawn(move || {
                for line in io::stdin().lock().lines() {
                    let Ok(line) = line else {
                        break;
                    };
                    let Ok(message) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    match message["type"].as_str() {
                        Some("cdp") => inspector.send(message["message"].as_str().unwrap_or("")),
                        Some("eval") => {
                            let _ = input.send(Command::Eval(
                                message["source"].as_str().unwrap_or("").into(),
                                message["url"].as_str().unwrap_or("dev-update").into(),
                            ));
                        }
                        Some("click") => {
                            if let Some(id) = message["id"].as_u64() {
                                let _ = input.send(Command::Click(id as u32));
                            }
                        }
                        Some("shutdown") => break,
                        _ => (),
                    }
                }
                let _ = input.send(Command::Stop);
            });
        }
        let mut last_tree = String::new();
        let report_error = |error: String| {
            eprintln!("{error}");
            if dev {
                emit(json!({"type":"error", "message": error}));
            }
            let _ = events.send(Event::Error(error));
        };
        let loaded = match bundle {
            Bundle::File(path) => std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| vm.eval(&bytes, &path.to_string_lossy())),
            #[cfg(feature = "embedded-app")]
            Bundle::Embedded(bytes) => vm.eval(bytes, "app.hbc"),
        };
        match loaded {
            Ok(()) => {
                if dev {
                    emit(json!({"type":"ready"}));
                }
            }
            Err(e) => report_error(e),
        }
        loop {
            let command = rx.recv_timeout(Duration::from_millis(8));
            let explicit_action =
                matches!(&command, Ok(Command::Eval(..)) | Ok(Command::Click(..)));
            let result = match command {
                Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(Command::Eval(source, url)) => vm.eval(source.as_bytes(), &url),
                Ok(Command::NetworkComplete(response)) => {
                    if dev {
                        emit(
                            json!({"type":"network", "phase":"response", "response":response, "timestamp":crate::network::now()}),
                        );
                    }
                    vm.eval(
                        format!("globalThis.__completeFetch({response})").as_bytes(),
                        "native-fetch-response",
                    )
                }
                Ok(Command::Click(id)) => {
                    if unsafe { vm_click(vm.0.as_ptr(), id) } == 0 {
                        Ok(())
                    } else {
                        Err(vm.error())
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => Ok(()),
            };
            if let Err(e) = result {
                report_error(e);
            } else if explicit_action {
                let _ = events.send(Event::Recovered);
            }
            if unsafe { vm_tick(vm.0.as_ptr()) } != 0 {
                report_error(vm.error());
            }
            if let Some(tree) = vm.tree() {
                if tree != last_tree {
                    match serde_json::from_str::<Node>(&tree) {
                        Ok(node) => {
                            if dev {
                                emit(json!({"type":"tree", "tree": node}));
                            }
                            let _ = events.send(Event::Tree(node));
                        }
                        Err(e) => report_error(e.to_string()),
                    }
                    last_tree = tree;
                }
            }
        }
    });
    (tx, updates, worker)
}
