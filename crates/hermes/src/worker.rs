use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

use crate::{Error, ffi::NativeRuntime};
use futures_channel::oneshot;

pub(super) enum Command {
    Evaluate {
        source: String,
        response: oneshot::Sender<Result<String, Error>>,
    },
    Shutdown,
}

pub(super) async fn spawn() -> Result<(Sender<Command>, JoinHandle<()>), Error> {
    let (commands, receiver) = mpsc::channel();
    let (ready, initialized) = oneshot::channel();
    let worker = thread::Builder::new()
        .name("ganymede-hermes".into())
        .spawn(move || run(receiver, ready))
        .map_err(|error| Error(format!("Failed to start Hermes worker: {error}")))?;

    match initialized.await {
        Ok(Ok(())) => Ok((commands, worker)),
        result => Err(match result {
            Ok(Err(error)) => error,
            _ => Error("Hermes worker stopped during initialization".into()),
        }),
    }
}

fn run(commands: Receiver<Command>, ready: oneshot::Sender<Result<(), Error>>) {
    // Construct inside the worker so the native pointer never crosses threads.
    let mut runtime = match NativeRuntime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    for command in commands {
        match command {
            Command::Evaluate { source, response } => {
                let _ = response.send(runtime.evaluate(&source));
            }
            Command::Shutdown => break,
        }
    }
    // The native runtime is also destroyed on this worker thread.
}
