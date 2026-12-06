use crate::runtime::{emit, Command};
use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void, CStr},
    io::Read,
    sync::mpsc::Sender,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct FetchContext {
    pub sender: Sender<Command>,
    pub dev: bool,
}
#[derive(Deserialize)]
struct Request {
    id: u64,
    url: String,
    method: String,
    headers: BTreeMap<String, String>,
}
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

pub extern "C" fn fetch(context: *mut c_void, message: *const c_char) {
    // Called synchronously by a host function on the JS worker. The boxed
    // context outlives that VM; HTTP threads own a cloned sender, never a VM.
    let context = unsafe { &*context.cast::<FetchContext>() };
    let raw = unsafe { CStr::from_ptr(message).to_string_lossy() };
    let Ok(request) = serde_json::from_str::<Request>(&raw) else {
        return;
    };
    if context.dev {
        emit(
            json!({"type":"network", "phase":"request", "request":serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null), "timestamp":now()}),
        );
    }
    let sender = context.sender.clone();
    thread::spawn(move || {
        let result = perform(&request)
            .unwrap_or_else(|error| json!({"id":request.id, "url":request.url, "error":error}));
        let _ = sender.send(Command::NetworkComplete(result));
    });
}
fn perform(request: &Request) -> Result<Value, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let method = match request.method.as_str() {
        "GET" => reqwest::Method::GET,
        "HEAD" => reqwest::Method::HEAD,
        _ => return Err("Only GET and HEAD are supported".into()),
    };
    let mut builder = client.request(method, &request.url);
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }
    let response = builder.send().map_err(|e| e.to_string())?;
    let status = response.status();
    let url = response.url().to_string();
    let headers: BTreeMap<_, _> = response
        .headers()
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_str().unwrap_or("").to_string()))
        .collect();
    let mut bytes = vec![];
    response
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("Response exceeds the 2 MiB demo limit".into());
    }
    Ok(
        json!({"id":request.id, "url":url, "status":status.as_u16(), "statusText":status.canonical_reason().unwrap_or(""), "headers":headers, "body":String::from_utf8_lossy(&bytes), "encodedDataLength":bytes.len()}),
    )
}
