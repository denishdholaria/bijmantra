use aum_reevu::runtime::{CodexClient, CodexClientConfig};
use std::fs;
use std::time::Duration;
use tokio::time::timeout;

#[tokio::test]
async fn codex_runtime_connects_to_mock_server() {
    let path = std::env::temp_dir().join("codex_mock_m0_ok.py");
    fs::write(
        &path,
        r#"
import sys, json, time
while True:
    line = sys.stdin.readline()
    if not line:
        break
    try:
        req = json.loads(line)
    except Exception:
        continue
    if isinstance(req, dict) and req.get("method") == "initialize":
        resp = {"jsonrpc": "2.0", "id": req.get("id"), "result": {"userAgent": "mock/1.0"}}
        print(json.dumps(resp), flush=True)
    time.sleep(0.05)
"#,
    )
    .unwrap();

    let config = CodexClientConfig {
        program: "python3".into(),
        args: vec![path.to_string_lossy().to_string()],
        cwd: None,
        request_timeout: Duration::from_secs(5),
        model: None,
        model_provider: None,
        reasoning_effort: None,
    };
    let client = CodexClient::connect(config)
        .await
        .expect("connect should succeed");
    client.health_check().expect("health should be ok");
    client.shutdown().await.expect("shutdown should succeed");
    let _ = fs::remove_file(path);
}

#[tokio::test]
async fn codex_runtime_times_out_when_mock_never_responds() {
    let path = std::env::temp_dir().join("codex_mock_m0_timeout.py");
    fs::write(
        &path,
        r#"
import sys, time
while True:
    line = sys.stdin.readline()
    if not line:
        break
    time.sleep(100)
"#,
    )
    .unwrap();

    let config = CodexClientConfig {
        program: "python3".into(),
        args: vec![path.to_string_lossy().to_string()],
        cwd: None,
        request_timeout: Duration::from_millis(300),
        model: None,
        model_provider: None,
        reasoning_effort: None,
    };
    let result = timeout(Duration::from_secs(5), CodexClient::connect(config)).await;
    assert!(result.is_ok(), "connect future should complete");
    assert!(
        result.unwrap().is_err(),
        "connect should fail due to timeout"
    );
    let _ = fs::remove_file(path);
}

#[tokio::test]
async fn codex_runtime_run_turn_collects_streamed_answer() {
    let path = std::env::temp_dir().join("codex_mock_m0_turn.py");
    fs::write(
        &path,
        r#"
import sys, json, time
while True:
    line = sys.stdin.readline()
    if not line:
        break
    try:
        req = json.loads(line)
    except Exception:
        continue
    if not isinstance(req, dict):
        continue
    method = req.get("method")
    rid = req.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"userAgent":"mock/1.0"}}), flush=True)
    elif method == "thread/start":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"thread":{"id":"thread-1"}}}), flush=True)
    elif method == "turn/start":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"turn":{"id":"turn-1","status":"inProgress"}}}), flush=True)
        print(json.dumps({"jsonrpc":"2.0","method":"item/agentMessage/delta","params":{"threadId":"thread-1","turnId":"turn-1","itemId":"m1","delta":"Hello "}}), flush=True)
        time.sleep(0.05)
        print(json.dumps({"jsonrpc":"2.0","method":"item/agentMessage/delta","params":{"threadId":"thread-1","turnId":"turn-1","itemId":"m1","delta":"world."}}), flush=True)
        time.sleep(0.05)
        print(json.dumps({"jsonrpc":"2.0","method":"turn/completed","params":{"threadId":"thread-1","turn":{"id":"turn-1","status":"completed"}}}), flush=True)
    time.sleep(0.02)
"#,
    )
    .unwrap();

    let config = CodexClientConfig {
        program: "python3".into(),
        args: vec![path.to_string_lossy().to_string()],
        cwd: None,
        request_timeout: Duration::from_secs(5),
        model: None,
        model_provider: None,
        reasoning_effort: None,
    };
    let client = CodexClient::connect(config).await.expect("connect");
    let thread_id = client
        .start_thread(None, Some("test instructions"), None)
        .await
        .expect("thread");
    assert_eq!(thread_id, "thread-1");
    let answer = client.run_turn(&thread_id, "hi").await.expect("turn");
    assert_eq!(answer, "Hello world.");
    client.shutdown().await.unwrap();
    let _ = fs::remove_file(path);
}

#[tokio::test]
async fn unscoped_protocol_client_cannot_dispatch_item_tool_call() {
    let path = std::env::temp_dir().join("codex_mock_m0_toolcall.py");
    std::fs::write(
        &path,
        r#"
import sys, json, time
def send(obj):
    print(json.dumps(obj), flush=True)
while True:
    line = sys.stdin.readline()
    if not line:
        break
    try:
        req = json.loads(line)
    except Exception:
        continue
    if not isinstance(req, dict):
        continue
    method = req.get("method")
    rid = req.get("id")
    if method == "initialize":
        send({"jsonrpc":"2.0","id":rid,"result":{"userAgent":"mock/1.0"}})
    elif method == "thread/start":
        send({"jsonrpc":"2.0","id":rid,"result":{"thread":{"id":"thread-1"}}})
    elif method == "turn/start":
        send({"jsonrpc":"2.0","id":rid,"result":{"turn":{"id":"turn-1","status":"inProgress"}}})
        send({"jsonrpc":"2.0","id":999,"method":"item/tool/call","params":{"threadId":"thread-1","turnId":"turn-1","tool":"bijmantra_echo","arguments":{"x":"hi"}}})
        resp_line = sys.stdin.readline()
        try:
            resp = json.loads(resp_line)
        except Exception:
            resp = {}
        text = "no-result"
        r = resp.get("result", {}) if isinstance(resp, dict) else {}
        ci = r.get("contentItems", [])
        if ci:
            text = ci[0].get("text", text)
        if not r.get("success", False):
            text = "FAILED"
        send({"jsonrpc":"2.0","method":"item/agentMessage/delta","params":{"threadId":"thread-1","turnId":"turn-1","itemId":"m1","delta":text}})
        time.sleep(0.05)
        send({"jsonrpc":"2.0","method":"turn/completed","params":{"threadId":"thread-1","turn":{"id":"turn-1","status":"completed"}}})
    time.sleep(0.02)
"#,
    )
    .unwrap();

    let config = CodexClientConfig {
        program: "python3".into(),
        args: vec![path.to_string_lossy().to_string()],
        cwd: None,
        request_timeout: std::time::Duration::from_secs(5),
        model: None,
        model_provider: None,
        reasoning_effort: None,
    };

    let client = CodexClient::connect(config).await.expect("connect");
    let thread_id = client
        .start_thread(None, Some("test instructions"), None)
        .await
        .expect("thread");
    assert_eq!(thread_id, "thread-1");
    let error = client.run_turn(&thread_id, "hi").await.unwrap_err();
    assert!(error.to_string().contains("without an authenticated turn"));
    client.shutdown().await.unwrap();
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn codex_runtime_errors_when_process_exits_mid_turn() {
    let path = std::env::temp_dir().join("codex_mock_m0_exit.py");
    std::fs::write(
        &path,
        r#"
import sys, json, time
while True:
    line = sys.stdin.readline()
    if not line:
        break
    try:
        req = json.loads(line)
    except Exception:
        continue
    if not isinstance(req, dict):
        continue
    method = req.get("method")
    rid = req.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"userAgent":"mock/1.0"}}), flush=True)
    elif method == "thread/start":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"thread":{"id":"thread-1"}}}), flush=True)
    elif method == "turn/start":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"turn":{"id":"turn-1","status":"inProgress"}}}), flush=True)
        # exit without completing turn
        sys.exit(0)
    time.sleep(0.02)
"#,
    )
    .unwrap();

    let config = CodexClientConfig {
        program: "python3".into(),
        args: vec![path.to_string_lossy().to_string()],
        cwd: None,
        request_timeout: std::time::Duration::from_secs(5),
        model: None,
        model_provider: None,
        reasoning_effort: None,
    };
    let client = CodexClient::connect(config).await.expect("connect");
    let thread_id = client
        .start_thread(None, Some("test instructions"), None)
        .await
        .expect("thread");
    let result = client.run_turn(&thread_id, "hi").await;
    assert!(result.is_err(), "turn should fail when process exits");
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn codex_runtime_interrupt_turn_succeeds() {
    let path = std::env::temp_dir().join("codex_mock_interrupt.py");
    std::fs::write(
        &path,
        r#"
import sys, json, time
while True:
    line = sys.stdin.readline()
    if not line:
        break
    try:
        req = json.loads(line)
    except Exception:
        continue
    if not isinstance(req, dict):
        continue
    method = req.get("method")
    rid = req.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"userAgent":"mock/1.0"}}), flush=True)
    elif method == "thread/start":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"thread":{"id":"thread-1"}}}), flush=True)
    elif method == "turn/start":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{"turn":{"id":"turn-1","status":"inProgress"}}}), flush=True)
    elif method == "turn/interrupt":
        print(json.dumps({"jsonrpc":"2.0","id":rid,"result":{}}), flush=True)
    time.sleep(0.02)
"#,
    )
    .unwrap();

    let config = CodexClientConfig {
        program: "python3".into(),
        args: vec![path.to_string_lossy().to_string()],
        cwd: None,
        request_timeout: std::time::Duration::from_secs(5),
        model: None,
        model_provider: None,
        reasoning_effort: None,
    };
    let client = CodexClient::connect(config).await.expect("connect");
    let thread_id = client
        .start_thread(None, Some("test"), None)
        .await
        .expect("thread");
    let turn_id = client.start_turn(&thread_id, "hi").await.expect("turn");
    client
        .interrupt_turn(&thread_id, &turn_id)
        .await
        .expect("interrupt");
    client.shutdown().await.unwrap();
    let _ = std::fs::remove_file(path);
}
