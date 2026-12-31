use std::io::{BufRead, BufReader, Read};
use std::thread;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::header::{
    ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue, USER_AGENT,
};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::error::{CcError, CcResult};
use crate::models::ProviderConfig;

const ANTHROPIC_VERSION: &str = "2023-06-01";
const MODEL_USER_AGENT: &str = "CodeCauldron/0.2";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilities {
    pub streaming: bool,
    pub non_streaming_fallback: bool,
    pub requires_key: bool,
    pub custom_base_url: bool,
    pub local_only: bool,
    pub estimated_cost: bool,
}

pub fn capabilities(kind: &str) -> CcResult<ProviderCapabilities> {
    match kind {
        "openai_compatible" => Ok(ProviderCapabilities {
            streaming: true,
            non_streaming_fallback: true,
            requires_key: true,
            custom_base_url: true,
            local_only: false,
            estimated_cost: true,
        }),
        "anthropic" => Ok(ProviderCapabilities {
            streaming: true,
            non_streaming_fallback: true,
            requires_key: true,
            custom_base_url: true,
            local_only: false,
            estimated_cost: true,
        }),
        "gemini" => Ok(ProviderCapabilities {
            streaming: true,
            non_streaming_fallback: true,
            requires_key: true,
            custom_base_url: true,
            local_only: false,
            estimated_cost: true,
        }),
        "ollama" => Ok(ProviderCapabilities {
            streaming: true,
            non_streaming_fallback: true,
            requires_key: false,
            custom_base_url: true,
            local_only: true,
            estimated_cost: false,
        }),
        _ => Err(CcError::validation("不支持的模型 provider 类型")),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelCompletion {
    pub text: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub latency_ms: u64,
    pub estimated_cost: Option<f64>,
    pub currency: Option<String>,
    pub model_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteModel {
    pub id: String,
    pub display_name: String,
    pub input_cost_per_million: Option<f64>,
    pub output_cost_per_million: Option<f64>,
    pub currency: Option<String>,
}

pub fn validate_base_url(kind: &str, raw: &str) -> CcResult<Url> {
    capabilities(kind)?;
    let url = Url::parse(raw.trim()).map_err(|_| CcError::validation("模型 Base URL 格式无效"))?;
    let authority = url.as_str().split("://").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or_default();
    if !url.username().is_empty() || authority.contains('@') {
        return Err(CcError::new(
            "URL_CONTAINS_CREDENTIAL",
            "模型 URL 不能包含用户名或口令，请把凭据放进系统凭据库",
        ));
    }
    if url.query().is_some() {
        return Err(CcError::new(
            "URL_HAS_QUERY",
            "模型 Base URL 不能包含查询参数或凭据",
        ));
    }
    if url.fragment().is_some() {
        return Err(CcError::validation("模型 Base URL 不能包含片段"));
    }
    match url.scheme() {
        "https" => {}
        "http" if is_loopback_host(url.host_str().unwrap_or_default()) => {}
        _ => {
            return Err(CcError::new(
                "URL_SCHEME_REJECTED",
                "模型 URL 仅允许 HTTPS，或本机 localhost/127.0.0.1/::1 的 HTTP",
            ));
        }
    }
    if url.host_str().is_none() {
        return Err(CcError::validation("模型 Base URL 缺少主机名"));
    }
    Ok(url)
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1")
}

pub fn safe_url_for_log(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let port = url.port().map(|port| format!(":{port}")).unwrap_or_default();
    format!("{}://{host}{port}{}", url.scheme(), url.path())
}

pub fn build_request_body(
    provider: &ProviderConfig,
    system: &str,
    user: &str,
    stream: bool,
) -> CcResult<Value> {
    capabilities(&provider.kind)?;
    match provider.kind.as_str() {
        "openai_compatible" => Ok(json!({
            "model": provider.model_name,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ],
            "stream": stream
        })),
        "anthropic" => Ok(json!({
            "model": provider.model_name,
            "max_tokens": 4096,
            "system": system,
            "messages": [{"role": "user", "content": user}],
            "stream": stream
        })),
        "gemini" => Ok(json!({
            "systemInstruction": {"parts": [{"text": system}]},
            "contents": [{"role": "user", "parts": [{"text": user}]}],
            "generationConfig": {"temperature": 0.2}
        })),
        "ollama" => Ok(json!({
            "model": provider.model_name,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ],
            "stream": stream,
            "options": {"temperature": 0.2}
        })),
        _ => unreachable!("capabilities validated the provider kind"),
    }
}

pub fn build_request_headers(provider: &ProviderConfig, api_key: Option<&str>) -> CcResult<HeaderMap> {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(USER_AGENT, HeaderValue::from_static(MODEL_USER_AGENT));
    match provider.kind.as_str() {
        "openai_compatible" => {
            match api_key.filter(|key| !key.trim().is_empty()) {
                Some(key) => {
                    headers.insert(
                        AUTHORIZATION,
                        HeaderValue::from_str(&format!("Bearer {key}"))
                            .map_err(|_| CcError::validation("API Key 含无效请求头字符"))?,
                    );
                }
                None if base_url_is_loopback(provider)? => {}
                None => {
                    return Err(CcError::new("MODEL_KEY_MISSING", "该模型需要 API Key"));
                }
            }
        }
        "anthropic" => {
            let key = required_key(api_key)?;
            headers.insert(
                HeaderName::from_static("x-api-key"),
                HeaderValue::from_str(key).map_err(|_| CcError::validation("API Key 含无效请求头字符"))?,
            );
            headers.insert(
                HeaderName::from_static("anthropic-version"),
                HeaderValue::from_static(ANTHROPIC_VERSION),
            );
        }
        "gemini" => {
            let key = required_key(api_key)?;
            headers.insert(
                HeaderName::from_static("x-goog-api-key"),
                HeaderValue::from_str(key).map_err(|_| CcError::validation("API Key 含无效请求头字符"))?,
            );
        }
        "ollama" => {}
        _ => return Err(CcError::validation("不支持的模型 provider 类型")),
    }
    Ok(headers)
}

fn base_url_is_loopback(provider: &ProviderConfig) -> CcResult<bool> {
    let url = validate_base_url(&provider.kind, &provider.base_url)?;
    Ok(url
        .host_str()
        .is_some_and(is_loopback_host))
}

fn required_key(api_key: Option<&str>) -> CcResult<&str> {
    api_key
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| CcError::new("MODEL_KEY_MISSING", "该模型需要 API Key"))
}

fn model_list_paths(raw: &str) -> CcResult<Vec<String>> {
    let url = validate_base_url("openai_compatible", raw)?;
    let mut base = url.path().trim_end_matches('/').to_string();
    if let Some(prefix) = base.strip_suffix("/chat/completions") {
        base = prefix.to_string();
    }
    if base.ends_with("/models") {
        return Ok(vec![base]);
    }
    let mut paths = Vec::new();
    if base.is_empty() {
        paths.push("/models".to_string());
        paths.push("/v1/models".to_string());
    } else {
        paths.push(format!("{base}/models"));
        if !base.ends_with("/v1") {
            paths.push(format!("{base}/v1/models"));
        }
    }
    Ok(paths)
}

fn per_million(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    let number = value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse::<f64>().ok()))?;
    (number.is_finite() && number >= 0.0).then_some(number * 1_000_000.0)
}

pub fn list_provider_models(
    kind: &str,
    base_url: &str,
    api_key: Option<&str>,
) -> CcResult<Vec<RemoteModel>> {
    if kind != "openai_compatible" {
        return Err(CcError::validation("该接口仅支持 OpenAI 兼容服务读取模型"));
    }
    let base = validate_base_url(kind, base_url)?;
    let key = api_key.map(str::trim).filter(|value| !value.is_empty());
    if key.is_none() && !base.host_str().is_some_and(is_loopback_host) {
        return Err(CcError::new("MODEL_KEY_MISSING", "该模型需要 API Key"));
    }
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_millis(3_000))
        .build()
        .map_err(|error| CcError::new("MODEL_CLIENT_ERROR", format!("无法创建模型列表客户端: {error}")))?;

    let mut last_status = None;
    for path in model_list_paths(base_url)? {
        let mut url = base.clone();
        url.set_path(&path);
        let mut request = client
            .get(url.clone())
            .header(USER_AGENT, MODEL_USER_AGENT)
            .header(ACCEPT, "application/json");
        if let Some(key) = key {
            request = request.header(AUTHORIZATION, format!("Bearer {key}"));
        }
        let response = request.send().map_err(|error| {
            if error.is_timeout() {
                CcError::new("MODEL_LIST_TIMEOUT", "读取模型列表超时")
            } else {
                CcError::new("MODEL_LIST_UNAVAILABLE", "无法连接模型列表接口")
            }
        })?;
        let status = response.status();
        if status.is_success() {
            let value: Value = response.json().map_err(|_| {
                CcError::new("MODEL_LIST_INVALID_RESPONSE", "模型列表接口返回了无法解析的数据")
            })?;
            let models = value
                .get("data")
                .and_then(Value::as_array)
                .or_else(|| value.get("models").and_then(Value::as_array))
                .map(|items| {
                    let mut seen = std::collections::BTreeSet::new();
                    items
                        .iter()
                        .filter_map(|item| {
                            let id = item
                                .get("id")
                                .or_else(|| item.get("name"))
                                .and_then(Value::as_str)?
                                .trim();
                            if id.is_empty() || !seen.insert(id.to_string()) {
                                return None;
                            }
                            let display_name = item
                                .get("display_name")
                                .or_else(|| item.get("displayName"))
                                .or_else(|| item.get("name"))
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|name| !name.is_empty())
                                .unwrap_or(id)
                                .to_string();
                            let pricing = item.get("pricing");
                            let input = per_million(pricing.and_then(|value| value.get("prompt")));
                            let output =
                                per_million(pricing.and_then(|value| value.get("completion")));
                            Some(RemoteModel {
                                id: id.to_string(),
                                display_name,
                                input_cost_per_million: input,
                                output_cost_per_million: output,
                                currency: (input.is_some() || output.is_some())
                                    .then(|| "USD".to_string()),
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            return Ok(models);
        }
        if status.as_u16() == 404 {
            last_status = Some(status);
            continue;
        }
        return Err(CcError::new(
            format!("MODEL_LIST_HTTP_{}", status.as_u16()),
            format!(
                "模型列表接口返回 HTTP {} {}",
                status.as_u16(),
                status.canonical_reason().unwrap_or("request failed")
            ),
        ));
    }
    let status = last_status.map(|status| status.as_u16()).unwrap_or(404);
    Err(CcError::new(
        format!("MODEL_LIST_HTTP_{status}"),
        format!("模型列表接口返回 HTTP {status}"),
    ))
}

pub fn build_endpoint(provider: &ProviderConfig, stream: bool) -> CcResult<Url> {
    let mut url = validate_base_url(&provider.kind, &provider.base_url)?;
    let trimmed = url.path().trim_end_matches('/').to_string();
    let path = match provider.kind.as_str() {
        "openai_compatible" => {
            if trimmed.ends_with("/chat/completions") {
                trimmed
            } else {
                format!("{trimmed}/chat/completions")
            }
        }
        "anthropic" => {
            if trimmed.ends_with("/v1") {
                format!("{trimmed}/messages")
            } else {
                format!("{trimmed}/v1/messages")
            }
        }
        "gemini" => {
            let model = provider.model_name.trim_start_matches("models/");
            if model.is_empty() {
                return Err(CcError::validation("Gemini 模型名不能为空"));
            }
            let action = if stream { "streamGenerateContent" } else { "generateContent" };
            let prefix = if trimmed.ends_with("/v1beta") || trimmed.ends_with("/v1") {
                trimmed
            } else {
                format!("{trimmed}/v1beta")
            };
            format!("{prefix}/models/{model}:{action}")
        }
        "ollama" => {
            if trimmed.ends_with("/api/chat") {
                trimmed
            } else {
                format!("{trimmed}/api/chat")
            }
        }
        _ => return Err(CcError::validation("不支持的模型 provider 类型")),
    };
    url.set_path(if path.is_empty() { "/" } else { &path });
    if provider.kind == "gemini" && stream {
        url.set_query(Some("alt=sse"));
    }
    Ok(url)
}

pub fn complete_with_callback<F>(
    provider: &ProviderConfig,
    api_key: Option<&str>,
    system: &str,
    user: &str,
    stream: bool,
    mut on_delta: F,
) -> CcResult<ModelCompletion>
where
    F: FnMut(&str),
{
    capabilities(&provider.kind)?;
    if provider.model_name.trim().is_empty() {
        return Err(CcError::validation("模型名不能为空"));
    }
    if provider.timeout_ms < 1_000 || provider.timeout_ms > 180_000 {
        return Err(CcError::validation("模型超时必须介于 1000 和 180000 毫秒"));
    }
    let endpoint = build_endpoint(provider, stream)?;
    let headers = build_request_headers(provider, api_key)?;
    let body = build_request_body(provider, system, user, stream)?;
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_millis(provider.timeout_ms as u64))
        .build()
        .map_err(|error| CcError::new("MODEL_CLIENT_ERROR", format!("无法创建模型客户端: {error}")))?;

    let max_retries = provider.max_retries.clamp(0, 5) as usize;
    let started = Instant::now();
    let mut attempt = 0usize;
    loop {
        attempt += 1;
        let mut emitted = false;
        let result = send_once(
            &client,
            &endpoint,
            &headers,
            &body,
            &provider.kind,
            provider.timeout_ms,
            &mut |delta| {
                if !delta.is_empty() {
                    emitted = true;
                    on_delta(delta);
                }
            },
        );
        match result {
            Ok((text, input_tokens, output_tokens)) => {
                if text.trim().is_empty() {
                    return Err(CcError::new("MODEL_EMPTY_RESPONSE", "模型返回了空正文").retryable());
                }
                let estimated_cost = estimate_cost(provider, input_tokens, output_tokens);
                return Ok(ModelCompletion {
                    text,
                    input_tokens,
                    output_tokens,
                    latency_ms: started.elapsed().as_millis() as u64,
                    estimated_cost,
                    currency: provider.currency.clone(),
                    model_name: provider.model_name.clone(),
                });
            }
            Err(error) if error.retryable && !emitted && attempt <= max_retries => {
                let backoff = 250u64.saturating_mul(2u64.saturating_pow((attempt - 1) as u32));
                thread::sleep(Duration::from_millis(backoff.min(4_000)));
            }
            Err(error) => return Err(error),
        }
    }
}

pub fn complete(
    provider: &ProviderConfig,
    api_key: Option<&str>,
    system: &str,
    user: &str,
    stream: bool,
) -> CcResult<ModelCompletion> {
    complete_with_callback(provider, api_key, system, user, stream, |_| {})
}

pub fn list_ollama_models(base_url: &str) -> CcResult<Vec<String>> {
    let mut url = validate_base_url("ollama", base_url)?;
    let path = format!("{}/api/tags", url.path().trim_end_matches('/'));
    url.set_path(&path);
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_millis(1_500))
        .build()
        .map_err(|error| CcError::new("MODEL_CLIENT_ERROR", format!("无法创建检测客户端: {error}")))?;
    let response = client
        .get(url)
        .header(USER_AGENT, MODEL_USER_AGENT)
        .send()
        .map_err(|_| CcError::new("OLLAMA_UNAVAILABLE", "本机 Ollama 未运行或无法连接"))?;
    if !response.status().is_success() {
        return Err(CcError::new("OLLAMA_UNAVAILABLE", "本机 Ollama 返回了错误状态"));
    }
    let value: Value = response
        .json()
        .map_err(|_| CcError::new("OLLAMA_INVALID_RESPONSE", "Ollama 返回了无法解析的数据"))?;
    Ok(value
        .get("models")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|model| model.get("name").and_then(Value::as_str))
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default())
}

fn send_once<F>(
    client: &Client,
    endpoint: &Url,
    headers: &HeaderMap,
    body: &Value,
    kind: &str,
    timeout_ms: i64,
    on_delta: &mut F,
) -> CcResult<(String, u64, u64)>
where
    F: FnMut(&str),
{
    let response = client
        .post(endpoint.clone())
        .headers(headers.clone())
        .json(body)
        .send()
        .map_err(map_transport_error)?;
    let status = response.status();
    if !status.is_success() {
        let retryable = status.is_server_error() || status.as_u16() == 408 || status.as_u16() == 429;
        let reason = status.canonical_reason().unwrap_or("request failed");
        let mut error = CcError::new(
            format!("MODEL_HTTP_{}", status.as_u16()),
            format!("模型接口返回 HTTP {} {}", status.as_u16(), reason),
        );
        if retryable {
            error = error.retryable();
        }
        return Err(error);
    }

    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let streaming_response = kind == "ollama"
        || content_type.contains("text/event-stream")
        || content_type.contains("ndjson")
        || content_type.contains("jsonl");

    if streaming_response {
        let reader = BufReader::new(response);
        let mut acc = String::new();
        let mut input_tokens = 0u64;
        let mut output_tokens = 0u64;
        let mut saw_payload = false;
        for line in reader.lines() {
            let line = line.map_err(|error| {
                CcError::new("MODEL_STREAM_ERROR", format!("读取模型流失败: {error}")).retryable()
            })?;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(':') || trimmed.starts_with("event:") {
                continue;
            }
            let data = trimmed.strip_prefix("data:").map(str::trim).unwrap_or(trimmed);
            if data == "[DONE]" {
                break;
            }
            let value: Value = match serde_json::from_str(data) {
                Ok(value) => value,
                Err(_) if trimmed.starts_with("data:") => continue,
                Err(_) => {
                    return Err(CcError::new(
                        "MODEL_INVALID_RESPONSE",
                        "模型流包含无法解析的数据块",
                    )
                    .retryable());
                }
            };
            saw_payload = true;
            match kind {
                "openai_compatible" => {
                    if let Some(text) = value
                        .pointer("/choices/0/delta/content")
                        .and_then(Value::as_str)
                    {
                        acc.push_str(text);
                        on_delta(text);
                    }
                    update_usage(&value, &mut input_tokens, &mut output_tokens);
                }
                "anthropic" => {
                    let event_type = value.get("type").and_then(Value::as_str).unwrap_or_default();
                    if event_type == "content_block_delta"
                        && let Some(text) = value.pointer("/delta/text").and_then(Value::as_str)
                    {
                        acc.push_str(text);
                        on_delta(text);
                    }
                    update_usage(&value, &mut input_tokens, &mut output_tokens);
                }
                "gemini" => {
                    if let Some(text) = gemini_text(&value) {
                        acc.push_str(&text);
                        on_delta(&text);
                    }
                    update_usage(&value, &mut input_tokens, &mut output_tokens);
                }
                "ollama" => {
                    if let Some(text) = value.pointer("/message/content").and_then(Value::as_str) {
                        acc.push_str(text);
                        on_delta(text);
                    }
                    if let Some(value) = value.get("prompt_eval_count").and_then(Value::as_u64) {
                        input_tokens = value;
                    }
                    if let Some(value) = value.get("eval_count").and_then(Value::as_u64) {
                        output_tokens = value;
                    }
                }
                _ => {}
            }
        }
        let _ = timeout_ms;
        if !saw_payload {
            return Err(CcError::new("MODEL_EMPTY_STREAM", "模型流没有返回数据").retryable());
        }
        return Ok((acc, input_tokens, output_tokens));
    }

    let mut text_body = String::new();
    let mut response = response;
    response
        .read_to_string(&mut text_body)
        .map_err(|error| CcError::new("MODEL_RESPONSE_ERROR", format!("读取模型响应失败: {error}")).retryable())?;
    let value: Value = serde_json::from_str(&text_body).map_err(|_| {
        CcError::new(
            "MODEL_INVALID_RESPONSE",
            "模型返回了非 JSON 响应，可能是 HTML 或代理错误页",
        )
    })?;
    let (text, input_tokens, output_tokens) = parse_non_stream(kind, &value)?;
    if !text.is_empty() {
        on_delta(&text);
    }
    Ok((text, input_tokens, output_tokens))
}

fn map_transport_error(error: reqwest::Error) -> CcError {
    if error.is_timeout() {
        CcError::new("MODEL_TIMEOUT", "模型请求超时").retryable()
    } else if error.is_redirect() {
        CcError::new("MODEL_REDIRECT_REJECTED", "模型接口试图重定向，已拒绝跟随")
    } else if error.is_connect() {
        CcError::new("MODEL_CONNECT_ERROR", "无法连接模型接口").retryable()
    } else {
        CcError::new("MODEL_TRANSPORT_ERROR", "模型请求失败").retryable()
    }
}

fn parse_non_stream(kind: &str, value: &Value) -> CcResult<(String, u64, u64)> {
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let text = match kind {
        "openai_compatible" => value
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        "anthropic" => value
            .get("content")
            .and_then(Value::as_array)
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block.get("text").and_then(Value::as_str))
                    .collect::<String>()
            })
            .unwrap_or_default(),
        "gemini" => gemini_text(value).unwrap_or_default(),
        "ollama" => value
            .pointer("/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    };
    update_usage(value, &mut input_tokens, &mut output_tokens);
    Ok((text, input_tokens, output_tokens))
}

fn gemini_text(value: &Value) -> Option<String> {
    let parts = value
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)?;
    Some(
        parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<String>(),
    )
}

fn update_usage(value: &Value, input: &mut u64, output: &mut u64) {
    if let Some(tokens) = value.get("prompt_eval_count").and_then(Value::as_u64) {
        *input = tokens;
    }
    if let Some(tokens) = value.get("eval_count").and_then(Value::as_u64) {
        *output = tokens;
    }
    if let Some(tokens) = value
        .get("usage")
        .and_then(|usage| usage.get("prompt_tokens"))
        .and_then(Value::as_u64)
    {
        *input = tokens;
    }
    if let Some(tokens) = value
        .get("usage")
        .and_then(|usage| usage.get("completion_tokens"))
        .and_then(Value::as_u64)
    {
        *output = tokens;
    }
    if let Some(tokens) = value
        .get("usage")
        .and_then(|usage| usage.get("input_tokens"))
        .and_then(Value::as_u64)
    {
        *input = tokens;
    }
    if let Some(tokens) = value
        .get("usage")
        .and_then(|usage| usage.get("output_tokens"))
        .and_then(Value::as_u64)
    {
        *output = tokens;
    }
    if let Some(tokens) = value
        .pointer("/usageMetadata/promptTokenCount")
        .and_then(Value::as_u64)
    {
        *input = tokens;
    }
    if let Some(tokens) = value
        .pointer("/usageMetadata/candidatesTokenCount")
        .and_then(Value::as_u64)
    {
        *output = tokens;
    }
    if let Some(tokens) = value
        .pointer("/message_start/message/usage/input_tokens")
        .and_then(Value::as_u64)
    {
        *input = tokens;
    }
    if let Some(tokens) = value
        .pointer("/message/usage/output_tokens")
        .and_then(Value::as_u64)
    {
        *output = tokens;
    }
    if let Some(tokens) = value
        .pointer("/usage/output_tokens")
        .and_then(Value::as_u64)
    {
        *output = tokens;
    }
}

fn estimate_cost(provider: &ProviderConfig, input_tokens: u64, output_tokens: u64) -> Option<f64> {
    if provider.kind == "ollama" {
        return Some(0.0);
    }
    let input_rate = provider.input_cost_per_million?;
    let output_rate = provider.output_cost_per_million?;
    Some(
        ((input_tokens as f64 * input_rate) + (output_tokens as f64 * output_rate)) / 1_000_000.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    fn provider(kind: &str, base_url: &str) -> ProviderConfig {
        ProviderConfig {
            id: "p1".into(),
            kind: kind.into(),
            preset: None,
            display_name: "test".into(),
            base_url: base_url.into(),
            model_name: "test-model".into(),
            keyring_account: Some("p1".into()),
            enabled: true,
            priority: 1,
            timeout_ms: 5_000,
            max_retries: 0,
            input_cost_per_million: Some(2.0),
            output_cost_per_million: Some(4.0),
            currency: Some("USD".into()),
            created_at: String::new(),
            has_key: true,
        }
    }

    #[test]
    fn validates_urls_and_rejects_credentials_in_query_or_userinfo() {
        assert!(validate_base_url("openai_compatible", "https://api.example.test/v1").is_ok());
        assert!(validate_base_url("ollama", "http://127.0.0.1:11434").is_ok());
        assert_eq!(
            validate_base_url("openai_compatible", "http://api.example.test/v1")
                .unwrap_err()
                .code,
            "URL_SCHEME_REJECTED"
        );
        let query_url = format!("https://api.example.test/v1?key={}", ["fixture", "credential"].concat());
        assert_eq!(
            validate_base_url("gemini", &query_url).unwrap_err().code,
            "URL_HAS_QUERY"
        );
        let userinfo = format!("https://user:{}@api.example.test/v1", ["fixture", "credential"].concat());
        assert_eq!(
            validate_base_url("openai_compatible", &userinfo).unwrap_err().code,
            "URL_CONTAINS_CREDENTIAL"
        );
    }

    #[test]
    fn gemini_key_is_header_only_and_never_in_endpoint() {
        let p = provider("gemini", "https://generativelanguage.googleapis.com");
        let key = ["fixture", "gemini", "key"].concat();
        let headers = build_request_headers(&p, Some(&key)).unwrap();
        assert_eq!(headers.get("x-goog-api-key").unwrap(), key.as_str());
        let endpoint = build_endpoint(&p, true).unwrap();
        assert!(!endpoint.as_str().contains(&key));
        assert_eq!(endpoint.query(), Some("alt=sse"));
        assert!(endpoint.path().ends_with("/v1beta/models/test-model:streamGenerateContent"));
    }

    #[test]
    fn keyless_openai_compatible_requests_are_allowed_only_on_loopback() {
        let local = provider("openai_compatible", "http://127.0.0.1:3425/v1");
        let headers = build_request_headers(&local, None).unwrap();
        assert!(headers.get(AUTHORIZATION).is_none());

        let remote = provider("openai_compatible", "https://api.example.test/v1");
        assert_eq!(
            build_request_headers(&remote, None).unwrap_err().code,
            "MODEL_KEY_MISSING"
        );
    }

    #[test]
    fn lists_magpie_compatible_models_with_pricing_without_a_key() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 8192];
            let request = stream.read(&mut buffer).unwrap_or_default();
            let request = String::from_utf8_lossy(&buffer[..request]);
            assert!(request.starts_with("GET /v1/models "));
            let body = r#"{"data":[{"id":"auto/glm-5.3-flash","display_name":"GLM-5.3-Flash","pricing":{"prompt":"0.00000011952","completion":"0.00000041831"}},{"id":"auto/gpt-6-sol","name":"GPT-6 Sol"}]}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let models = list_provider_models(
            "openai_compatible",
            &format!("http://{address}/v1"),
            None,
        )
        .unwrap();
        server.join().unwrap();

        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "auto/glm-5.3-flash");
        assert_eq!(models[0].display_name, "GLM-5.3-Flash");
        assert!((models[0].input_cost_per_million.unwrap() - 0.11952).abs() < 1e-9);
        assert!((models[0].output_cost_per_million.unwrap() - 0.41831).abs() < 1e-9);
        assert_eq!(models[1].display_name, "GPT-6 Sol");
        assert_eq!(models[1].currency, None);
    }

    #[test]
    fn parses_non_stream_responses_for_all_provider_shapes() {
        let openai = json!({"choices":[{"message":{"content":"hello"}}],"usage":{"prompt_tokens":11,"completion_tokens":7}});
        assert_eq!(parse_non_stream("openai_compatible", &openai).unwrap(), ("hello".into(), 11, 7));
        let anthropic = json!({"content":[{"type":"text","text":"hi"}],"usage":{"input_tokens":5,"output_tokens":3}});
        assert_eq!(parse_non_stream("anthropic", &anthropic).unwrap(), ("hi".into(), 5, 3));
        let gemini = json!({"candidates":[{"content":{"parts":[{"text":"a"},{"text":"b"}]}}],"usageMetadata":{"promptTokenCount":2,"candidatesTokenCount":4}});
        assert_eq!(parse_non_stream("gemini", &gemini).unwrap(), ("ab".into(), 2, 4));
        let ollama = json!({"message":{"content":"ok"},"prompt_eval_count":8,"eval_count":2});
        assert_eq!(parse_non_stream("ollama", &ollama).unwrap(), ("ok".into(), 8, 2));
    }

    #[test]
    fn handles_non_stream_json_when_stream_was_requested() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 8192];
            let _ = stream.read(&mut buffer);
            let body = r#"{"choices":[{"message":{"content":"fallback text"}}],"usage":{"prompt_tokens":9,"completion_tokens":4}}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let p = provider("openai_compatible", &format!("http://{address}"));
        let mut chunks = Vec::new();
        let completion = complete_with_callback(&p, Some("fixture-key"), "system", "user", true, |chunk| {
            chunks.push(chunk.to_string())
        })
        .unwrap();
        server.join().unwrap();
        assert_eq!(completion.text, "fallback text");
        assert_eq!(completion.input_tokens, 9);
        assert_eq!(completion.output_tokens, 4);
        assert_eq!(chunks, vec!["fallback text"]);
        assert_eq!(completion.estimated_cost, Some(0.000034));
    }

    #[test]
    fn streams_openai_sse_deltas() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 8192];
            let _ = stream.read(&mut buffer);
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
                "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n",
                "data: [DONE]\n\n"
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let p = provider("openai_compatible", &format!("http://{address}"));
        let mut chunks = Vec::new();
        let completion = complete_with_callback(&p, Some("fixture-key"), "system", "user", true, |chunk| {
            chunks.push(chunk.to_string())
        })
        .unwrap();
        server.join().unwrap();
        assert_eq!(completion.text, "Hello");
        assert_eq!(chunks, vec!["Hel", "lo"]);
        assert_eq!(completion.input_tokens, 3);
    }
}
