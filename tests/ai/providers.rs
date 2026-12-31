use serde_json::json;
use thor::ai::{
    providers::{llama_cpp, openrouter, parse_response},
    settings::{LlamaCppSettings, OpenRouterSettings},
    ChatRequest, Message, Part, Role,
};

fn request() -> ChatRequest {
    let part = |text: &str, cacheable| Part {
        text: text.to_string(),
        cacheable,
    };
    ChatRequest {
        messages: vec![
            Message {
                role: Role::System,
                parts: vec![part("rules", true)],
            },
            Message {
                role: Role::User,
                parts: vec![part("memory", true), part("question", false)],
            },
        ],
    }
}

fn openrouter_settings(cache_ttl: Option<&str>) -> OpenRouterSettings {
    OpenRouterSettings {
        base_url: "https://openrouter.test/api/v1".to_string(),
        api_key: "key".to_string(),
        model: "some/model".to_string(),
        max_tokens: 64,
        timeout_secs: 1,
        cache_ttl: cache_ttl.map(str::to_string),
    }
}

#[test]
fn llama_cpp_joins_parts_and_enables_prompt_cache() {
    let settings = LlamaCppSettings {
        base_url: "http://llama.test/v1".to_string(),
        model: "gemma".to_string(),
        max_tokens: 64,
        timeout_secs: 1,
    };

    assert_eq!(
        llama_cpp::build_body(&settings, &request()),
        json!({
            "model": "gemma",
            "max_tokens": 64,
            "stream": false,
            "cache_prompt": true,
            "messages": [
                { "role": "system", "content": "rules" },
                { "role": "user", "content": "memory\n\nquestion" },
            ],
        })
    );
}

#[test]
fn openrouter_marks_only_cacheable_parts() {
    assert_eq!(
        openrouter::build_body(&openrouter_settings(None), &request()),
        json!({
            "model": "some/model",
            "max_tokens": 64,
            "stream": false,
            "messages": [
                { "role": "system", "content": [
                    { "type": "text", "text": "rules", "cache_control": { "type": "ephemeral" } },
                ] },
                { "role": "user", "content": [
                    { "type": "text", "text": "memory", "cache_control": { "type": "ephemeral" } },
                    { "type": "text", "text": "question" },
                ] },
            ],
        })
    );
}

#[test]
fn openrouter_sends_configured_cache_ttl() {
    let body = openrouter::build_body(&openrouter_settings(Some("1h")), &request());

    assert_eq!(
        body["messages"][0]["content"][0]["cache_control"],
        json!({ "type": "ephemeral", "ttl": "1h" })
    );
}

#[test]
fn parse_response_reads_content_and_usage() {
    let body = json!({
        "choices": [{ "message": { "content": "hi" } }],
        "usage": {
            "prompt_tokens": 10,
            "completion_tokens": 3,
            "prompt_tokens_details": { "cached_tokens": 7 },
        },
    });

    let response = parse_response("p", 200, &body.to_string()).unwrap();

    assert_eq!(response.content, "hi");
    assert_eq!(response.usage.prompt_tokens, 10);
    assert_eq!(response.usage.cached_tokens, 7);
    assert_eq!(response.usage.completion_tokens, 3);
}

#[test]
fn parse_response_defaults_missing_cached_tokens_to_zero() {
    let body = json!({
        "choices": [{ "message": { "content": "hi" } }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 3 },
    });

    let response = parse_response("p", 200, &body.to_string()).unwrap();

    assert_eq!(response.usage.cached_tokens, 0);
}

#[test]
fn parse_response_reports_provider_errors() {
    let error = |status, body: &str| parse_response("p", status, body).unwrap_err().to_string();

    let http_error = error(500, r#"{"error":{"message":"boom"}}"#);
    assert!(
        http_error.contains("returned HTTP 500: boom"),
        "{http_error}"
    );

    let empty = error(200, r#"{"choices":[]}"#);
    assert!(empty.contains("returned no message content"), "{empty}");

    let unreadable = error(200, "<html>");
    assert!(
        unreadable.contains("returned an unreadable response"),
        "{unreadable}"
    );
}
