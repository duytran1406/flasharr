//! Disposable QuickJS context. No filesystem, environment, process, or imports.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

use async_trait::async_trait;
use flasharr_core::domain::CoreError;
use rquickjs::{Context, Function, Promise, Runtime};
use serde_json::Value;

use super::{fetch_bridge, limits::*};

#[async_trait]
pub trait SandboxExecutor: Send + Sync {
    async fn execute(&self, js: &str, args: Value) -> Result<Value, CoreError>;
}

#[derive(Default)]
pub struct QuickJsSandbox;

#[async_trait]
impl SandboxExecutor for QuickJsSandbox {
    async fn execute(&self, js: &str, args: Value) -> Result<Value, CoreError> {
        if js.len() > MAX_SCRIPT_BYTES {
            return Err(CoreError::invalid("nuvio script too large"));
        }
        if !args.is_array() {
            return Err(CoreError::invalid("nuvio arguments must be an array"));
        }
        let args = serde_json::to_string(&args)
            .map_err(|_| CoreError::invalid("nuvio arguments invalid"))?;
        if args.len() > MAX_ARGUMENT_BYTES {
            return Err(CoreError::invalid("nuvio arguments too large"));
        }
        let js = js.to_owned();
        let handle = tokio::runtime::Handle::current();
        // Interrupt handler terminates loops; never rely on cancelling spawn_blocking.
        tokio::task::spawn_blocking(move || run(&js, &args, handle))
            .await
            .map_err(|_| CoreError::unavailable("nuvio sandbox worker failed"))?
    }
}

fn run(js: &str, args: &str, handle: tokio::runtime::Handle) -> Result<Value, CoreError> {
    let runtime = Runtime::new().map_err(js_error)?;
    runtime.set_memory_limit(MAX_HEAP_BYTES);
    runtime.set_max_stack_size(MAX_STACK_BYTES);
    let deadline = Instant::now() + EXECUTION_TIMEOUT;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
    let context = Context::full(&runtime).map_err(js_error)?;
    context.with(|ctx| {
        let calls = Arc::new(AtomicUsize::new(0));
        let bridge = Function::new(ctx.clone(), move |url: String| -> String {
            if Instant::now() >= deadline || calls.fetch_add(1, Ordering::Relaxed) >= MAX_FETCHES {
                return "null".to_owned();
            }
            match handle.block_on(async {
                tokio::time::timeout_at(
                    tokio::time::Instant::from_std(deadline),
                    fetch_bridge::fetch(&url),
                )
                .await
            }) {
                Ok(Ok(response)) => match serde_json::to_string(&response) {
                    Ok(body) => body,
                    Err(_) => "null".to_owned(),
                },
                _ => "null".to_owned(),
            }
        })
        .map_err(js_error)?;
        ctx.globals()
            .set("__nuvio_fetch", bridge)
            .map_err(js_error)?;
        ctx.eval::<(), _>(FETCH_SHIM).map_err(js_error)?;
        ctx.eval::<(), _>(js).map_err(js_error)?;
        let program =
            format!("Promise.resolve((typeof getStreams === 'function' ? getStreams : module.exports.getStreams)(...{args})).then(v => JSON.stringify(v))");
        let promise: Promise = ctx.eval(program).map_err(js_error)?;
        let result: String = loop {
            if Instant::now() >= deadline {
                return Err(CoreError::unavailable("nuvio script deadline exceeded"));
            }
            if let Some(result) = promise.result::<String>() {
                break result.map_err(js_error)?;
            }
            if !ctx.execute_pending_job() {
                return Err(CoreError::unavailable("nuvio promise cannot complete"));
            }
        };
        if result.len() > MAX_RESULT_BYTES {
            return Err(CoreError::invalid("nuvio result too large"));
        }
        serde_json::from_str(&result).map_err(|_| CoreError::invalid("nuvio result invalid"))
    })
}

fn js_error(_: rquickjs::Error) -> CoreError {
    // Script exceptions can include credentials, URLs, and response bodies.
    CoreError::unavailable("nuvio script failed or exceeded resource limits")
}

const FETCH_SHIM: &str = r#"
globalThis.module = {exports: {}};
globalThis.exports = module.exports;
(() => {
    const bridge = globalThis.__nuvio_fetch;
    delete globalThis.__nuvio_fetch;
    globalThis.fetch = async (url, init = {}) => {
        if (typeof url !== 'string' || (init.method && init.method !== 'GET') ||
            init.headers || init.body || init.credentials) throw Error('unsupported fetch options');
        const r = JSON.parse(bridge(url));
        if (!r) throw Error('fetch failed or limit reached');
        return Object.freeze({status: r.status, ok: r.status >= 200 && r.status < 300,
            text: async () => r.body, json: async () => JSON.parse(r.body)});
    };
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn isolated_json_execution() -> Result<(), CoreError> {
        let result = QuickJsSandbox.execute(
            "async function getStreams(a) { return {n: a.n + 1, fs: typeof require, env: typeof process}; }",
            serde_json::json!([{ "n": 4 }]),
        ).await?;
        assert_eq!(
            result,
            serde_json::json!({"n":5,"fs":"undefined","env":"undefined"})
        );
        Ok(())
    }

    #[tokio::test]
    async fn commonjs_exports_supported() -> Result<(), CoreError> {
        let result = QuickJsSandbox
            .execute(
                "module.exports = {getStreams: async (id) => [{url: id}]};",
                serde_json::json!(["synthetic"]),
            )
            .await?;
        assert_eq!(result, serde_json::json!([{ "url": "synthetic" }]));
        Ok(())
    }

    #[tokio::test]
    async fn private_fetch_fails_without_network() -> Result<(), CoreError> {
        let result = QuickJsSandbox.execute(
            "async function getStreams() { try { await fetch('https://127.0.0.1'); return false; } catch (_) { return true; } }",
            serde_json::json!([]),
        ).await?;
        assert_eq!(result, Value::Bool(true));
        Ok(())
    }

    #[tokio::test]
    async fn rejects_microtask_loop_and_unresolved_promise() {
        for js in [
            "async function getStreams() { while (true) { await Promise.resolve(); } }",
            "function getStreams() { return new Promise(() => {}); }",
            "function getStreams() { return 'x'.repeat(1024 * 1024 + 1); }",
            "function getStreams() { const a=[]; while(true) a.push(new Array(10000).fill('x')); }",
        ] {
            let started = Instant::now();
            assert!(
                QuickJsSandbox
                    .execute(js, serde_json::json!([]))
                    .await
                    .is_err()
            );
            assert!(started.elapsed() < EXECUTION_TIMEOUT + std::time::Duration::from_secs(2));
        }
    }

    #[tokio::test]
    async fn rejects_oversize_script_and_infinite_loop() {
        assert!(
            QuickJsSandbox
                .execute(&" ".repeat(MAX_SCRIPT_BYTES + 1), serde_json::json!([]))
                .await
                .is_err()
        );
        assert!(
            QuickJsSandbox
                .execute(
                    "function getStreams() { while (true) {} }",
                    serde_json::json!([])
                )
                .await
                .is_err()
        );
    }
}
