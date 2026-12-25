use aum_contracts::{
    CaseFileStore, ConversationStore, MessageStore, RegisterCaseFile, RegisterConversation,
    RegisterMessage, RegisterRunEvent, RunEventStore,
};
use aum_reevu::{
    InMemoryCaseFileStore, InMemoryConversationStore, InMemoryMessageStore, InMemoryRunEventStore,
};

#[tokio::test]
async fn conversation_and_message() {
    let convs = InMemoryConversationStore::new();
    let msgs = InMemoryMessageStore::new();
    let c = convs
        .create(RegisterConversation {
            title: Some("t".into()),
        })
        .await
        .unwrap();
    let m = msgs
        .append(RegisterMessage {
            conversation_id: c.id,
            role: "user".into(),
            content: "hi".into(),
        })
        .await
        .unwrap();
    assert_eq!(m.role, "user");
    assert_eq!(msgs.list(c.id).await.unwrap().len(), 1);
}

#[tokio::test]
async fn message_cursor_pagination() {
    let convs = InMemoryConversationStore::new();
    let msgs = InMemoryMessageStore::new();
    let c = convs
        .create(RegisterConversation {
            title: Some("t".into()),
        })
        .await
        .unwrap();
    for i in 0..5 {
        msgs.append(RegisterMessage {
            conversation_id: c.id,
            role: "user".into(),
            content: format!("m{i}"),
        })
        .await
        .unwrap();
    }
    let first = msgs.list_page(c.id, None, 2).await.unwrap();
    assert_eq!(first.len(), 2);
    let second = msgs.list_page(c.id, Some(first[1].id), 2).await.unwrap();
    assert_eq!(second.len(), 2);
    assert!(second[0].id > first[1].id);
}

#[tokio::test]
async fn case_and_run_event() {
    let cases = InMemoryCaseFileStore::new();
    let runs = InMemoryRunEventStore::new();
    let cf = cases
        .create(RegisterCaseFile {
            title: "case1".into(),
            conversation_id: None,
        })
        .await
        .unwrap();
    let e = runs
        .append(RegisterRunEvent {
            case_id: Some(cf.id),
            event_type: "step".into(),
            payload: None,
        })
        .await
        .unwrap();
    assert_eq!(e.event_type, "step");
    assert_eq!(runs.list(Some(cf.id)).await.unwrap().len(), 1);
}
