//! Synthetic scripts only; no third-party code, network, files, or credentials.
use flasharr_core::domain::{CoreError, ids::SourceId};
use flasharr_providers::nuvio::{
    NuvioSource,
    sandbox::{QuickJsSandbox, SandboxExecutor},
};
use serde_json::json;
use std::time::Duration;

#[test]
fn manifest_constructor_rejects_local_or_credentialed_origins() -> Result<(), CoreError> {
    for url in [
        "http://manifest.example/plugin.json",
        "file:///etc/passwd",
        "https://user:pass@manifest.example/plugin.json",
        "https://127.0.0.1/plugin.json",
        "https://10.1.2.3/plugin.json",
        "https://169.254.169.254/plugin.json",
        "https://[::1]/plugin.json",
        "https://[::ffff:127.0.0.1]/plugin.json",
    ] {
        assert!(
            NuvioSource::new(
                SourceId::new("nuvio-contract")?,
                json!({"manifest_url": url})
            )
            .is_err()
        );
    }
    assert!(
        NuvioSource::new(
            SourceId::new("nuvio-contract")?,
            json!({"manifest_url": "https://manifest.example/plugin.json"})
        )
        .is_ok()
    );
    Ok(())
}

#[tokio::test]
async fn sandbox_returns_json_without_ambient_host_capabilities() -> Result<(), CoreError> {
    let sandbox = QuickJsSandbox::default();
    let value = sandbox
        .execute(
            r#"
        function getStreams(value) {
            return [value, typeof process, typeof require, typeof Deno,
                    typeof Bun, typeof document, typeof XMLHttpRequest];
        }
    "#,
            json!([42]),
        )
        .await?;
    assert_eq!(
        value,
        json!([
            42,
            "undefined",
            "undefined",
            "undefined",
            "undefined",
            "undefined",
            "undefined"
        ])
    );
    Ok(())
}

#[tokio::test]
async fn async_get_streams_resolves_json() -> Result<(), CoreError> {
    let sandbox = QuickJsSandbox::default();
    let value = sandbox
        .execute(
            r#"
        async function getStreams(tmdbId, mediaType, season, episode) {
            await Promise.resolve();
            return [{url: "https://media.example/fixture.m3u8", title: tmdbId + mediaType}];
        }
    "#,
            json!(["123", "movie", null, null]),
        )
        .await?;
    assert_eq!(
        value,
        json!([{"url": "https://media.example/fixture.m3u8", "title": "123movie"}])
    );
    Ok(())
}

#[tokio::test]
async fn cpu_microtasks_and_unresolved_promises_are_bounded() {
    let sandbox = QuickJsSandbox::default();
    for script in [
        "while (true) {}",
        "function getStreams() { while (true) {} }",
        "function getStreams() { return new Promise(() => {}); }",
        "async function getStreams() { while (true) { await Promise.resolve(); } }",
    ] {
        let result =
            tokio::time::timeout(Duration::from_secs(5), sandbox.execute(script, json!([]))).await;
        assert!(
            matches!(result, Ok(Err(_))),
            "sandbox did not reject within its deadline"
        );
    }
}

#[tokio::test]
async fn excessive_allocation_is_rejected() {
    let sandbox = QuickJsSandbox::default();
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        sandbox.execute(
            "function getStreams() { return 'x'.repeat(256 * 1024 * 1024); }",
            json!([]),
        ),
    )
    .await;
    assert!(
        matches!(result, Ok(Err(_))),
        "sandbox allocation escaped memory/deadline bound"
    );
}

#[tokio::test]
async fn script_argument_and_result_sizes_are_bounded() {
    let sandbox = QuickJsSandbox::default();
    assert!(
        sandbox
            .execute("function getStreams() { return []; }", json!({}))
            .await
            .is_err()
    );
    let script = format!(
        "{}; function getStreams() {{ return []; }}",
        " ".repeat(256 * 1024 + 1)
    );
    assert!(sandbox.execute(&script, json!([])).await.is_err());
    assert!(
        sandbox
            .execute(
                "function getStreams() { return []; }",
                json!(["x".repeat(64 * 1024 + 1)])
            )
            .await
            .is_err()
    );
    assert!(
        sandbox
            .execute(
                "function getStreams() { return 'x'.repeat(2 * 1024 * 1024); }",
                json!([])
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn host_fetch_rejects_local_credentials_and_non_https_targets() {
    let sandbox = QuickJsSandbox::default();
    for url in [
        "https://127.0.0.1/",
        "https://[::1]/",
        "https://169.254.169.254/",
        "http://media.example/",
        "file:///etc/passwd",
        "https://user:pass@media.example/",
    ] {
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            sandbox.execute(
                "async function getStreams(url) { return await fetch(url); }",
                json!([url]),
            ),
        )
        .await;
        assert!(
            matches!(result, Ok(Err(_))),
            "unsafe fetch did not fail closed"
        );
    }
}

#[tokio::test]
async fn commonjs_export_is_async_without_a_module_loader() -> Result<(), CoreError> {
    let sandbox = QuickJsSandbox::default();
    for script in [
        "module.exports = {getStreams: async value => { await Promise.resolve(); return [value, typeof require]; }};",
        "exports.getStreams = async value => { await Promise.resolve(); return [value, typeof require]; };",
    ] {
        let result = sandbox.execute(script, json!([7])).await?;
        assert_eq!(result, json!([7, "undefined"]));
    }
    Ok(())
}
