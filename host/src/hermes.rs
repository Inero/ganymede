//! Minimal, thread-confined Hermes V1 runtime. No JSI values escape into Rust.
use crate::bridge::{Bridge, Runtime};

pub struct Hermes {
    pub(crate) runtime: Runtime,
}

impl Hermes {
    pub fn new() -> Result<Self, String> {
        Self::with_bridge(Bridge::new())
    }

    /// Create a runtime with registered native operations available as
    /// `native.call(name, payload)`. Handlers run synchronously on this thread.
    pub fn with_bridge(bridge: Bridge) -> Result<Self, String> {
        Ok(Self {
            runtime: Runtime::new(bridge)?,
        })
    }

    /// Evaluate a plain script and stringify its completion value.
    /// `source_url` labels stack traces. This does not load ES modules or pump jobs.
    pub fn evaluate(&mut self, source: &str, source_url: &str) -> Result<String, String> {
        self.runtime.evaluate(source, source_url)
    }

    /// Fetch an HTTP(S) script, then evaluate it on this runtime's thread.
    pub fn evaluate_url(&mut self, url: &str) -> Result<String, String> {
        self.evaluate(&fetch_script(url)?, url)
    }

    /// Replace the runtime after the new script evaluates successfully.
    pub fn reload(&mut self, source: &str, source_url: &str) -> Result<String, String> {
        let mut next = Self::with_bridge(self.runtime.bridge())?;
        let value = next.evaluate(source, source_url)?;
        *self = next;
        Ok(value)
    }
}

const DEV_MODULE_TYPE: &str = "application/vnd.ganymede.module+json";

#[derive(serde::Deserialize)]
struct DevModule {
    code: String,
    imports: Vec<String>,
}

/// Load a plain script or fetch Vite development modules individually.
pub fn fetch_script(url: &str) -> Result<String, String> {
    let entry = url::Url::parse(url).map_err(|error| error.to_string())?;
    if !matches!(entry.scheme(), "http" | "https") {
        return Err("script URLs must use http:// or https://".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let fetch = |url: &url::Url| {
        let mut response = agent
            .get(url.as_str())
            .header("Accept", DEV_MODULE_TYPE)
            .call()
            .map_err(|error| format!("failed to load script {url}: {error}"))?;
        let is_module = response
            .headers()
            .get("Content-Type")
            .is_some_and(|value| value == DEV_MODULE_TYPE);
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| format!("failed to read script {url}: {error}"))?;
        Ok::<_, String>((is_module, body))
    };

    load_script(entry, fetch)
}

fn load_script(
    entry: url::Url,
    mut fetch: impl FnMut(&url::Url) -> Result<(bool, String), String>,
) -> Result<String, String> {
    let (is_module, body) = fetch(&entry)?;
    if !is_module {
        return Ok(body);
    }

    let mut modules = std::collections::BTreeMap::new();
    let mut pending = vec![(entry.clone(), body)];
    while let Some((url, body)) = pending.pop() {
        if modules.contains_key(url.as_str()) {
            continue;
        }
        let module: DevModule = serde_json::from_str(&body)
            .map_err(|error| format!("invalid Vite module {url}: {error}"))?;
        let mut imports = std::collections::BTreeMap::new();
        for specifier in module.imports {
            let dependency = url.join(&specifier).map_err(|error| error.to_string())?;
            if dependency.origin() != entry.origin() {
                return Err(format!(
                    "cross-origin Vite import is unsupported: {dependency}"
                ));
            }
            imports.insert(specifier, dependency.to_string());
        }
        modules.insert(url.to_string(), (module.code, imports.clone()));
        for dependency in imports.values() {
            if !modules.contains_key(dependency)
                && !pending.iter().any(|(url, _)| url.as_str() == dependency)
            {
                let dependency = url::Url::parse(dependency).map_err(|error| error.to_string())?;
                let (is_module, body) = fetch(&dependency)?;
                if !is_module {
                    return Err(format!("expected a Vite module at {dependency}"));
                }
                pending.push((dependency, body));
            }
        }
    }

    let modules = serde_json::to_string(&modules).map_err(|error| error.to_string())?;
    let entry = serde_json::to_string(entry.as_str()).map_err(|error| error.to_string())?;
    Ok(format!(
        r#"
        ((modules, entry) => {{
            const cache = Object.create(null);
            function load(id) {{
                if (Object.hasOwn(cache, id)) return cache[id].exports;
                const [code, imports] = modules[id];
                const module = cache[id] = {{ exports: {{}} }};
                const require = (specifier) => {{
                    if (!Object.hasOwn(imports, specifier)) throw new Error("Unresolved import " + specifier + " in " + id);
                    return load(imports[specifier]);
                }};
                try {{
                    Function("module", "exports", "require", code)(module, module.exports, require);
                }} catch (error) {{
                    delete cache[id];
                    throw new Error(id + ": " + error.stack);
                }}
                return module.exports;
            }}
            load(entry);
        }})({modules}, {entry});
    "#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloads_vite_entry_with_a_native_import() {
        let url = "http://localhost:5173/index.ts";
        let mut requested = Vec::new();
        let source = load_script(url::Url::parse(url).unwrap(), |url| {
            requested.push(url.path().to_string());
            let module = match url.path() {
                "/index.ts" => serde_json::json!({
                    "code": "const math = require('/src/nativeMath/index.ts'); globalThis.answer = math.add(9, 10);",
                    "imports": ["/src/nativeMath/index.ts"]
                }),
                "/src/nativeMath/index.ts" => serde_json::json!({
                    "code": "exports.add = (a, b) => native.math.add(a, b);",
                    "imports": []
                }),
                path => panic!("unexpected module {path}"),
            };
            Ok((true, module.to_string()))
        }).unwrap();
        assert_eq!(requested, ["/index.ts", "/src/nativeMath/index.ts"]);

        let mut runtime = Hermes::new().unwrap();
        runtime.reload(&source, url).unwrap();
        assert_eq!(runtime.evaluate("answer", url).unwrap(), "19");
    }

    #[test]
    fn calls_typed_rust_binding_after_reload() {
        let mut rt = Hermes::new().unwrap();
        let call = "native.math.add(40.5, 1.5)";
        assert_eq!(rt.evaluate(call, "math.js").unwrap(), "42");
        for invalid in ["native.math.add('40', 2)", "native.math.add(42)"] {
            let error = rt.evaluate(invalid, "math.js").unwrap_err();
            assert!(error.contains("expects two numbers"), "{error}");
        }
        assert_eq!(rt.reload(call, "math.js").unwrap(), "42");
    }

    #[test]
    fn reload_resets_globals_and_keeps_previous_runtime_on_failure() {
        let mut rt = Hermes::new().unwrap();
        let source = "globalThis.loads = (globalThis.loads || 0) + 1; loads";
        assert_eq!(rt.reload(source, "reload.js").unwrap(), "1");
        assert_eq!(rt.reload(source, "reload.js").unwrap(), "1");
        assert!(
            rt.reload(
                "globalThis.loads = 99; throw new Error('failed reload')",
                "reload.js"
            )
            .is_err()
        );
        assert_eq!(rt.evaluate("loads", "check.js").unwrap(), "1");
    }

    fn serve_once(status: &str, body: &str) -> (String, std::thread::JoinHandle<()>) {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/bundle.js", listener.local_addr().unwrap());
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            stream.write_all(response.as_bytes()).unwrap();
        });
        (url, thread)
    }

    #[test]
    fn loads_urls_and_preserves_source_url_in_errors() {
        let mut rt = Hermes::new().unwrap();
        let (url, server) = serve_once("200 OK", "globalThis.fromUrl = 42; fromUrl;");
        assert_eq!(rt.evaluate_url(&url).unwrap(), "42");
        server.join().unwrap();

        let (url, server) = serve_once("200 OK", "throw new Error('URL failure');");
        let error = rt.evaluate_url(&url).unwrap_err();
        assert!(
            error.contains("URL failure") && error.contains(&url),
            "{error}"
        );
        server.join().unwrap();
    }

    #[test]
    fn rejects_http_failures_before_evaluating_the_body() {
        let mut rt = Hermes::new().unwrap();
        let (url, server) = serve_once("404 Not Found", "globalThis.shouldNotRun = true;");
        let error = rt.evaluate_url(&url).unwrap_err();
        assert!(error.contains("404") && error.contains(&url), "{error}");
        server.join().unwrap();
        assert_eq!(
            rt.evaluate("typeof shouldNotRun", "check.js").unwrap(),
            "undefined"
        );
        assert!(rt.evaluate_url("file:///bundle.js").is_err());
    }

    #[test]
    fn evaluates_and_keeps_runtime_state() {
        let mut rt = Hermes::new().unwrap();
        assert_eq!(
            rt.evaluate("globalThis.answer = 40", "setup.js").unwrap(),
            "40"
        );
        assert_eq!(rt.evaluate("answer + 2", "answer.js").unwrap(), "42");
        assert_eq!(
            rt.evaluate("typeof HermesInternal", "engine.js").unwrap(),
            "object"
        );
        assert_eq!(
            rt.evaluate("'hello\\0world 👋'", "unicode.js").unwrap(),
            "hello\0world 👋"
        );
    }

    #[test]
    fn reports_errors_and_can_continue() {
        let mut rt = Hermes::new().unwrap();
        let error = rt
            .evaluate("throw new Error('test failure')", "failure.js")
            .unwrap_err();
        assert!(error.contains("test failure"), "{error}");
        assert!(error.contains("failure.js"), "{error}");
        assert!(rt.evaluate("const =", "syntax.js").is_err());
        assert_eq!(rt.evaluate("6 * 7", "recovery.js").unwrap(), "42");
    }
}
