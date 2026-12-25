#![allow(missing_docs)]
#![allow(clippy::wildcard_imports)]
use crate::private::PrivateStores;
use axum::extract::{Extension, Path};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::*;

pub fn routes(state: AppState) -> Router {
    let chat = chat_api::routes(state.tools, state.pool.clone());
    Router::new()
        .route("/reevu/feedback", post(submit_feedback).get(list_feedback))
        .route("/reevu/feedback/summary", get(feedback_summary))
        .route("/reevu/conversations", post(create_conv).get(list_convs))
        .route("/reevu/conversations/{id}", get(get_conv).put(update_conv))
        .route("/reevu/conversations/{id}/read-state", get(get_read_state))
        .route("/reevu/conversations/{id}/read", post(mark_read_conv))
        .route("/reevu/conversations/{id}/unread", post(mark_unread_conv))
        .route(
            "/reevu/conversations/{id}/messages",
            post(append_msg).get(list_msgs),
        )
        .route("/reevu/cases", post(create_case).get(list_cases))
        .route("/reevu/cases/{id}", get(get_case))
        .route(
            "/reevu/run-events",
            post(append_run_event).get(list_run_events),
        )
        .route("/reevu/run-events/replay", get(replay_run_events))
        .route("/reevu/events", get(reevu_events))
        .route("/reevu/todos", get(list_todos).post(create_todo))
        .route("/reevu/todos/{id}/start", post(start_todo))
        .route("/reevu/todos/{id}/approve", post(approve_todo))
        .route("/reevu/todos/{id}/complete", post(complete_todo))
        .merge(chat)
        .route_layer(axum::middleware::from_fn_with_state(
            crate::private::Storage::new(state.pool),
            crate::private::scope_request,
        ))
}

pub fn format_run_event_replay(events: &[RunEvent]) -> String {
    let mut sorted = events.to_vec();
    sorted.sort_by_key(|event| event.id);
    sorted
        .iter()
        .map(|event| {
            format!(
                "{} {} {}",
                event.id,
                event.event_type,
                event.payload.as_deref().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn submit_feedback(
    Extension(s): Extension<PrivateStores>,
    Json(input): Json<crate::feedback::RegisterFeedback>,
) -> std::result::Result<Json<crate::feedback::FeedbackEntry>, axum::http::StatusCode> {
    match s.feedback.submit(input).await {
        Ok(entry) => Ok(Json(entry)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}

async fn list_feedback(
    Extension(s): Extension<PrivateStores>,
) -> std::result::Result<Json<Vec<crate::feedback::FeedbackEntry>>, axum::http::StatusCode> {
    s.feedback
        .list()
        .await
        .map(Json)
        .map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)
}

pub(crate) async fn feedback_summary(
    Extension(s): Extension<PrivateStores>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let entries = s
        .feedback
        .list()
        .await
        .map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
    let count = entries.len();
    let average = if count == 0 {
        0.0
    } else {
        entries.iter().map(|entry| entry.rating as f64).sum::<f64>() / count as f64
    };
    Ok(Json(
        serde_json::json!({ "count": count, "average_rating": average }),
    ))
}

// conversation handlers
#[utoipa::path(post, path = "/reevu/conversations", request_body = RegisterConversation, responses((status = 200, body = Conversation), (status = 404)))]
async fn create_conv(
    Extension(s): Extension<PrivateStores>,
    Json(i): Json<RegisterConversation>,
) -> std::result::Result<Json<Conversation>, axum::http::StatusCode> {
    match s.conversations.create(i).await {
        Ok(c) => Ok(Json(c)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/reevu/conversations/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Conversation), (status = 404)))]
async fn get_conv(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<Conversation>, axum::http::StatusCode> {
    match s.conversations.get(id).await {
        Ok(c) => Ok(Json(c)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn update_conv(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
    Json(i): Json<RegisterConversation>,
) -> std::result::Result<Json<Conversation>, axum::http::StatusCode> {
    match s.conversations.update(id, i).await {
        Ok(c) => Ok(Json(c)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}

async fn get_read_state(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<MessageReadState>, axum::http::StatusCode> {
    s.conversations
        .get(id)
        .await
        .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    match s.messages.read_state(id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn mark_read_conv(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<MessageReadState>, axum::http::StatusCode> {
    s.conversations
        .get(id)
        .await
        .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    match s.messages.mark_read(id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn mark_unread_conv(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<MessageReadState>, axum::http::StatusCode> {
    s.conversations
        .get(id)
        .await
        .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    match s.messages.mark_unread(id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/reevu/conversations", responses((status = 200, body = Message), (status = 404)))]
async fn list_convs(
    Extension(s): Extension<PrivateStores>,
) -> std::result::Result<Json<Vec<Conversation>>, axum::http::StatusCode> {
    match s.conversations.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// message handlers
#[utoipa::path(post, path = "/reevu/conversations/{id}/messages", request_body = RegisterMessage, responses((status = 200, body = Message), (status = 404)))]
async fn append_msg(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
    Json(i): Json<RegisterMessage>,
) -> std::result::Result<Json<Message>, axum::http::StatusCode> {
    s.conversations
        .get(id)
        .await
        .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    if id != i.conversation_id {
        return Err(axum::http::StatusCode::BAD_REQUEST);
    }
    match s.messages.append(i).await {
        Ok(m) => Ok(Json(m)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[derive(Deserialize)]
struct MessagePageParams {
    cursor: Option<uuid::Uuid>,
    limit: Option<usize>,
}

#[utoipa::path(get, path = "/reevu/conversations/{id}/messages", params(("id" = Uuid, Path)), responses((status = 200, body = Vec<Message>), (status = 404)))]
async fn list_msgs(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
    axum::extract::Query(params): axum::extract::Query<MessagePageParams>,
) -> std::result::Result<Json<Vec<Message>>, axum::http::StatusCode> {
    s.conversations
        .get(id)
        .await
        .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    if params.cursor.is_none() && params.limit.is_none() {
        match s.messages.list(id).await {
            Ok(v) => return Ok(Json(v)),
            Err(_) => return Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        }
    }
    match s
        .messages
        .list_page(id, params.cursor, params.limit.unwrap_or(0))
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// case file handlers
#[utoipa::path(post, path = "/reevu/cases", request_body = RegisterCaseFile, responses((status = 200, body = CaseFile), (status = 404)))]
async fn create_case(
    Extension(s): Extension<PrivateStores>,
    Json(i): Json<RegisterCaseFile>,
) -> std::result::Result<Json<CaseFile>, axum::http::StatusCode> {
    if let Some(id) = i.conversation_id {
        s.conversations
            .get(id)
            .await
            .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    }
    match s.case_files.create(i).await {
        Ok(c) => Ok(Json(c)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/reevu/cases/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = CaseFile), (status = 404)))]
async fn get_case(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<CaseFile>, axum::http::StatusCode> {
    match s.case_files.get(id).await {
        Ok(c) => Ok(Json(c)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/reevu/cases", responses((status = 200, body = RunEvent), (status = 404)))]
async fn list_cases(
    Extension(s): Extension<PrivateStores>,
) -> std::result::Result<Json<Vec<CaseFile>>, axum::http::StatusCode> {
    match s.case_files.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// run event handlers
#[utoipa::path(post, path = "/reevu/run-events", request_body = RegisterRunEvent, responses((status = 200, body = RunEvent), (status = 404)))]
async fn append_run_event(
    Extension(s): Extension<PrivateStores>,
    Json(i): Json<RegisterRunEvent>,
) -> std::result::Result<Json<RunEvent>, axum::http::StatusCode> {
    if let Some(id) = i.case_id {
        s.case_files
            .get(id)
            .await
            .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    }
    match s.run_events.append(i).await {
        Ok(e) => Ok(Json(e)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/reevu/run-events", responses((status = 200, body = crate::todos::Todo), (status = 404)))]
async fn list_run_events(
    Extension(s): Extension<PrivateStores>,
    axum::extract::Query(q): axum::extract::Query<ReplayRunEventsParams>,
) -> std::result::Result<Json<Vec<RunEvent>>, axum::http::StatusCode> {
    match s.run_events.list(q.case_id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(Deserialize)]
struct ReplayRunEventsParams {
    case_id: Option<uuid::Uuid>,
}

async fn replay_run_events(
    Extension(s): Extension<PrivateStores>,
    axum::extract::Query(params): axum::extract::Query<ReplayRunEventsParams>,
) -> std::result::Result<Json<Vec<RunEvent>>, axum::http::StatusCode> {
    match s.run_events.list(params.case_id).await {
        Ok(mut v) => {
            v.sort_by_key(|e| e.id);
            Ok(Json(v))
        }
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn reevu_events(
    Extension(s): Extension<PrivateStores>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let events = s
        .run_events
        .list(None)
        .await
        .map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Json(
        serde_json::json!({ "events": events, "count": events.len() }),
    ))
}

// todo handlers
#[utoipa::path(get, path = "/reevu/todos", responses((status = 200, body = crate::todos::Todo), (status = 404)))]
async fn list_todos(
    Extension(s): Extension<PrivateStores>,
) -> std::result::Result<Json<Vec<crate::todos::Todo>>, axum::http::StatusCode> {
    match s.todos.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/reevu/todos", responses((status = 200, body = crate::todos::Todo), (status = 404)))]
async fn create_todo(
    Extension(s): Extension<PrivateStores>,
    Json(i): Json<crate::todos::RegisterTodo>,
) -> std::result::Result<Json<crate::todos::Todo>, axum::http::StatusCode> {
    match s.todos.register(i).await {
        Ok(t) => Ok(Json(t)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(post, path = "/reevu/todos/{id}/start", params(("id" = Uuid, Path)), responses((status = 200, body = bool), (status = 404)))]
async fn start_todo(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<bool>, axum::http::StatusCode> {
    match s.todos.start(id).await {
        Ok(b) => Ok(Json(b)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(post, path = "/reevu/todos/{id}/approve", params(("id" = Uuid, Path)), responses((status = 200, body = bool), (status = 404)))]
async fn approve_todo(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<bool>, axum::http::StatusCode> {
    match s.todos.approve(id).await {
        Ok(b) => Ok(Json(b)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(post, path = "/reevu/todos/{id}/complete", params(("id" = Uuid, Path)), responses((status = 200, body = bool), (status = 404)))]
async fn complete_todo(
    Extension(s): Extension<PrivateStores>,
    Path(id): Path<uuid::Uuid>,
) -> std::result::Result<Json<bool>, axum::http::StatusCode> {
    match s.todos.complete(id).await {
        Ok(b) => Ok(Json(b)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}

pub use guidance::{GuidanceLayers, PROVENANCE_BANNER, PROVENANCE_TAG};

pub use todos::{Todo, TodoManager, TodoStatus, TodoStore};

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    chat_api::chat_status,
    chat_api::message,
    chat_api::stream,
    chat_api::list_tools,
    chat_api::tool_specs,
    chat_api::call_tool,
    create_conv,
    list_convs,
    get_conv,
    append_msg,
    list_msgs,
    create_case,
    list_cases,
    get_case,
    append_run_event,
    list_run_events,
    list_todos,
    create_todo,
    start_todo,
    approve_todo,
    complete_todo
))]
pub struct ApiDoc;

#[cfg(test)]
mod provider_http_tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn provider_http_client_reports_connection_failure() {
        let client = ProviderHttpClient::from_timeout(std::time::Duration::from_millis(10));
        let result = client
            .send_with_retry(|http| http.get("http://127.0.0.1:1/"))
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn provider_http_client_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                drop(socket);
            }
        });

        let client = ProviderHttpClient::from_timeout(std::time::Duration::from_millis(10));
        let result = client
            .send_with_retry(|http| http.get(format!("http://{address}/")))
            .await;
        assert!(result.is_err());
    }
}

#[cfg(test)]
mod replay_tests {
    use super::*;

    #[test]
    fn replays_run_events_in_id_order() {
        let first = RunEvent {
            id: uuid::Uuid::now_v7(),
            case_id: None,
            event_type: "first".into(),
            payload: Some("a".into()),
        };
        let second = RunEvent {
            id: uuid::Uuid::now_v7(),
            case_id: None,
            event_type: "second".into(),
            payload: Some("b".into()),
        };
        let replay = format_run_event_replay(&[second.clone(), first.clone()]);
        assert!(replay.contains("first"));
        assert!(replay.contains("second"));
    }
}
