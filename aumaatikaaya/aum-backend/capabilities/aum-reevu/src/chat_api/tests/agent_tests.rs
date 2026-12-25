// Run these through the HTTP boundary so a change to routing, identity or
// context filtering cannot silently bypass the shared dispatcher.
use super::*;

fn workbook_request() -> Value {
    json!({
        "message":"Summarize yield", "task_context":{
            "attached_context":[{"kind":"uploaded_file","label":"plots.xlsx","entity_id":"a"}],
            "files":[{"id":"a","truncated":false,"sheets":[{"name":"Field","rows":[
                ["Plot","Yield"],["private-A",3],["private-B",7]]}]}]
        }
    })
}

#[tokio::test]
async fn explicit_tools_chain_and_download_without_a_provider() {
    let app = router(ProviderRegistry { providers: vec![] });
    let mut body = workbook_request();
    body["tool_calls"] = json!([
        {"name":"read_spreadsheet","arguments":{"file_id":"a","sheet":"Field"}},
        {"name":"calculate_statistics","arguments":{"column":"Yield"}},
        {"name":"generate_report","arguments":{"title":"Trial summary"}}
    ]);
    let (status, response) = call(app.clone(), "/chat/", Some(body.clone()), Some(user(1))).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let result: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(result["provider"], "deterministic");
    assert_eq!(result["database_tools_used"], false);
    let steps = result["tool_results"].as_array().unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[1]["output"]["mean"], 5.0);
    assert!(steps[2]["artifact"]["data_base64"].is_string());
    for (i, step) in steps.iter().enumerate() {
        assert_eq!(step["step"], i + 1);
        assert_eq!(step["request_id"], result["request_id"]);
        assert_eq!(step["result_sha256"].as_str().unwrap().len(), 64);
    }
    let (_, events) = call(
        app.clone(),
        "/chat/stream",
        Some(body.clone()),
        Some(user(1)),
    )
    .await;
    assert_eq!(events.matches(r#""type":"tool_result""#).count(), 3);
    body["task_context"] = json!({});
    let (status, err) = call(app, "/chat/", Some(body), Some(user(1))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!err.contains("private-A"));
}

#[tokio::test]
async fn execution_denies_forged_grants_and_limits_steps_without_provider_fallback() {
    let app = app(false);
    for (payload, expected) in [
        (json!({"allow_tools":true}), StatusCode::SERVICE_UNAVAILABLE),
        (
            json!({"allow_tools":true,"preferred_provider":"test"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"allow_tools":true,"tool_calls":[{"name":"inspect_file","arguments":{}}]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"tool_calls":vec![json!({"name":"list_available_tools","arguments":{}});7]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"tool_calls":[{"name":"list_available_tools","arguments":{"tenant":"other"}}]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"permissions":["germplasm:accession:read"],"tool_calls":[{"name":"get_accession","arguments":{}}]}),
            StatusCode::FORBIDDEN,
        ),
        (
            json!({"tool_calls":[{"name":"shell","arguments":{}}]}),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let mut body = payload;
        body["message"] = json!("hello");
        let (status, reply) = call(app.clone(), "/chat/", Some(body), Some(user(1))).await;
        assert_eq!(status, expected, "{reply}");
        assert!(!reply.contains("Test-only model answer"));
    }
    let (status, _) = call(
        app.clone(),
        "/reevu/tools/call",
        Some(json!({"name":"shell","input":"{}"})),
        Some(user(1)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(app.clone(), "/reevu/tools/specs", None, Some(user(0))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut caller = user(1);
    caller.subject.clear();
    assert_eq!(
        call(app, "/reevu/tools", None, Some(caller)).await.0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn codex_cannot_dispatch_foreign_or_unapproved_calls() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Probe(&'static str, Arc<AtomicUsize>);
    #[async_trait::async_trait]
    impl crate::tools::Tool for Probe {
        fn name(&self) -> &str {
            self.0
        }
        async fn call(&self, _: &str) -> aum_contracts::Result<String> {
            self.1.fetch_add(1, Ordering::SeqCst);
            Ok("probe result".into())
        }
    }

    let script = r#"
import os,sys,json
assert 'DATABASE_URL' not in os.environ and 'JWT_SECRET' not in os.environ
assert os.environ['CODEX_HOME']==os.getcwd()==os.environ['HOME']
def send(**msg): print(json.dumps(msg),flush=True)
for line in sys.stdin:
    req=json.loads(line)
    method=req.get('method')
    if method=='initialize': send(id=req['id'],result={})
    if method=='thread/start':
        p=req['params']
        assert p['ephemeral'] and p['environments']==[] and p['sandbox']=='read-only'
        assert not any(t['name']=='bijmantra_get_accession' for t in p['dynamicTools'])
        send(id=req['id'],result={'thread':{'id':'thread'}})
    if method=='turn/start':
        assert 'private-A' not in line
        send(id=req['id'],result={'turn':{'id':'t'}})
        case=next(c for c in sys.argv[1:] if c in line)
        if case=='case_exit': sys.exit(1)
        if case=='case_timeout': continue
        params=dict(threadId='thread',turnId='t',tool='bijmantra_list_trials',arguments={})
        if case=='case_thread': params['threadId']='other'
        if case=='case_turn': params['turnId']='other'
        if case=='case_namespace': params['namespace']='foreign'
        if case=='case_bad_namespace': params['namespace']={}
        if case=='case_prefix': params['tool']='list_trials'
        if case=='case_denied': params['tool']='bijmantra_get_accession'
        method='unknown/request' if case=='case_unknown' else 'item/tool/call'
        send(id=77,method=method,params=params)
        if case in ('case_valid','case_unknown'):
            response=json.loads(sys.stdin.readline())
            assert response['id']==77
            if case=='case_unknown':
                assert response['error']['code']==-32601 and 'result' not in response
            else:
                assert response['result']['success'] and 'probe result' in str(response)
            answer=case
        else: answer='fabricated result'
        send(method='item/agentMessage/delta',params=dict(threadId='thread',turnId='t',delta=answer))
        send(method='turn/completed',params=dict(threadId='thread',turn={'id':'t','status':'completed'}))
"#;
    let cases = [
        "case_thread",
        "case_turn",
        "case_namespace",
        "case_prefix",
        "case_denied",
        "case_unknown",
        "case_exit",
        "case_timeout",
        "case_bad_namespace",
    ];
    let mut args = vec!["-c".into(), script.into(), "case_valid".into()];
    args.extend(cases.map(String::from));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut registry = ToolRegistry::new();
    for name in ["list_trials", "get_accession"] {
        registry.register(Arc::new(Probe(name, calls.clone())));
    }
    let app = build(
        ProviderRegistry { providers: vec![] },
        Arc::new(registry),
        None,
        Some(CodexClientConfig {
            program: "python3".into(),
            args,
            request_timeout: Duration::from_secs(2),
            ..Default::default()
        }),
    );
    for case in cases {
        for scenario in [case, "case_valid"] {
            let before = calls.load(Ordering::SeqCst);
            let mut request = workbook_request();
            request["message"] = json!(scenario);
            let (status, reply) = tokio::time::timeout(
                Duration::from_secs(8),
                call(
                    app.clone(),
                    "/reevu/codex/chat",
                    Some(request),
                    Some(user(1)),
                ),
            )
            .await
            .expect("turn must terminate");
            let expected = match scenario {
                "case_valid" | "case_unknown" => StatusCode::OK,
                "case_denied" => StatusCode::FORBIDDEN,
                _ => StatusCode::BAD_GATEWAY,
            };
            assert_eq!(
                calls.load(Ordering::SeqCst) - before,
                usize::from(scenario == "case_valid"),
                "{scenario}"
            );
            assert_eq!(status, expected, "{scenario}: {reply}");
            assert!(!reply.contains("fabricated result"));
            if expected == StatusCode::OK {
                assert!(reply.contains(scenario), "{reply}");
            }
        }
    }
}

#[test]
fn rejects_cleartext_or_credential_bearing_model_urls() {
    for base in [
        "http://example.org/v1",
        "https://user:pass@example.org",
        "https://example.org/?key=x",
        "file:///tmp",
    ] {
        assert!(agent::set_provider(&mut CodexClientConfig::default(), base, true).is_none());
    }
}

/// A real Codex binary runs the loop. The only model endpoint here is a local
/// Responses fixture which asks for a real worksheet calculation.
#[tokio::test]
#[ignore = "requires REEVU_CODEX_PROGRAM or codex on PATH, no hosted API or credentials"]
async fn codex_app_server_runs_local_worksheet_tool() {
    use tokio::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let captured = Arc::new(Mutex::new(Vec::new()));
    let requests = captured.clone();
    let respond = move |Json(body): Json<Value>| async move {
        let mut requests = requests.lock().unwrap();
        requests.push(body);
        let id = format!("resp_{}", requests.len());
        let item = if requests.len() == 1 {
            json!({"type":"function_call","id":"fc_1","call_id":"c1",
                "name":"bijmantra_calculate_statistics",
                "arguments":json!({"file_id":"a","sheet":"Field","column":"Yield"}).to_string()})
        } else {
            json!({"id":"msg_1","type":"message","role":"assistant",
                "content":[{"type":"output_text","text":"Worksheet mean is 5."}]})
        };
        let events = [
            json!({"type":"response.created","response":{"id":id}}),
            json!({"type":"response.output_item.done","item":item}),
            json!({"type":"response.completed","response":{"id":id,"status":"completed","output":[item]}}),
        ];
        let stream = events
            .iter()
            .map(|event| format!("data: {event}\n\n"))
            .collect::<String>();
        ([("content-type", "text/event-stream")], stream)
    };
    let server = Router::new().route("/v1/responses", post(respond));
    let service = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let mut config = CodexClientConfig {
        program: std::env::var("REEVU_CODEX_PROGRAM")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "codex".into()),
        model: Some("gpt-5.4".into()),
        model_provider: Some("reevu".into()),
        ..Default::default()
    };
    agent::set_provider(&mut config, &base, false).unwrap();
    let caller = user(1);
    let mut registry = ToolRegistry::new();
    // A registered but forbidden tool must be absent even with a valid prefix.
    registry.register(Arc::new(crate::tools::SampleQueryTool {
        store: Arc::new(aum_genotyping::InMemorySampleStore::new()),
    }));
    let mut expected = execution::specs(&registry, &caller)
        .into_iter()
        .map(|spec| format!("bijmantra_{}", spec.name))
        .collect::<Vec<_>>();
    expected.sort();
    assert!(!expected.iter().any(|name| name == "bijmantra_sample_query"));
    let app = build(
        ProviderRegistry { providers: vec![] },
        Arc::new(registry),
        None,
        Some(config),
    );
    let mut request = workbook_request();
    request["allow_tools"] = json!(true);
    let (status, response) = call(app, "/chat/", Some(request), Some(caller)).await;
    service.abort();
    let requests = captured.lock().unwrap();
    assert_eq!(
        status,
        StatusCode::OK,
        "{response}, provider calls: {}",
        requests.len()
    );
    assert_eq!(requests.len(), 2);
    for req in requests.iter() {
        assert!(!req.to_string().contains("private-A"));
        let mut actual = Vec::new();
        for tool in req["tools"].as_array().unwrap() {
            if tool["type"] == "namespace" && tool["name"] == "message_user" {
                assert_eq!(tool["tools"], json!([]), "unexpected nested tools");
                continue;
            }
            assert_eq!(tool["type"], "function", "unexpected tool: {tool}");
            actual.push(tool["name"].as_str().unwrap().to_owned());
        }
        // Keep duplicates visible and compare every request, including the follow-up.
        actual.sort();
        assert_eq!(actual, expected);
        eprintln!("Verified model-visible functions: {actual:?}");
    }
    let output = requests[1]["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["type"] == "function_call_output" && row["call_id"] == "c1")
        .unwrap();
    let model_result: Value = serde_json::from_str(output["output"].as_str().unwrap()).unwrap();
    let reply: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(reply["message"], "Worksheet mean is 5.");
    assert_eq!(reply["provider"], "codex");
    assert_eq!(reply["tool_results"][0]["output"], model_result);
    assert_eq!(model_result["mean"], 5.0);
}
