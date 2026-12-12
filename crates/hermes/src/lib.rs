mod console;
mod ffi;
mod worker;
use std::{sync::mpsc, thread::JoinHandle};

/// A handle to Hermes, which is owned by a dedicated worker thread.
pub struct HermesRuntime {
    commands: mpsc::Sender<worker::Command>,
    worker: Option<JoinHandle<()>>,
}

pub use HermesRuntime as Runtime;

// Represents a js error
#[derive(Debug)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl HermesRuntime {
    /// Start a worker and asynchronously wait for Hermes initialization.
    pub async fn new() -> Result<Self, Error> {
        let (commands, worker) = worker::spawn().await?;
        Ok(Self {
            commands,
            worker: Some(worker),
        })
    }

    /// Evaluate on the worker, yielding while waiting for the result.
    pub async fn evaluate(&mut self, source: &str) -> Result<String, Error> {
        let (response, result) = futures_channel::oneshot::channel();
        self.commands
            .send(worker::Command::Evaluate {
                source: source.to_owned(),
                response,
            })
            .map_err(|_| Error("Hermes worker has stopped".into()))?;
        result
            .await
            .map_err(|_| Error("Hermes worker stopped before returning a result".into()))?
    }
}

impl Drop for HermesRuntime {
    fn drop(&mut self) {
        let _ = self.commands.send(worker::Command::Shutdown);
        // Detach rather than joining: pending JavaScript must not stall the UI.
        // The worker destroys its native runtime after processing queued work.
        self.worker.take();
    }
}
