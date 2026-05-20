use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use axum::{
    Json,
    extract::{ConnectInfo, Form, Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqlitePool;
use url::Url;

use crate::{
    config::{AppConfig, CheckoutMode},
    epay, pages,
    store::{self, NewOrder, Order},
};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub pool: SqlitePool,
    pub http: reqwest::Client,
}

#[derive(Deserialize)]
pub struct LimitQuery {
    limit: Option<i64>,
}

#[derive(Serialize)]
struct NotifyReport {
    success: bool,
    result: String,
}

pub async fn healthz() -> impl IntoResponse {
    Json(json!({ "ok": true }))
}

pub async fn frontend_wasm() -> Response {
    let path = std::env::var("LUCKYPAY_WASM_PATH")
        .unwrap_or_else(|_| "public/luckypay_frontend.wasm".to_string());

    match tokio::fs::read(&path).await {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/wasm"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(err) => (
            StatusCode::NOT_FOUND,
            format!("frontend wasm not found at {path}: {err}"),
        )
            .into_response(),
    }
}

pub async fn dashboard(State(state): State<AppState>) -> impl IntoResponse {
    Html(pages::dashboard_page(&state.config))
}

pub async fn submit_get(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    handle_submit(state, params, addr).await
}

pub async fn submit_post(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Form(params): Form<HashMap<String, String>>,
) -> Response {
    handle_submit(state, params, addr).await
}

pub async fn checkout(State(state): State<AppState>, Path(trade_no): Path<String>) -> Response {
    match store::get_order_by_trade_no(&state.pool, &trade_no).await {
        Ok(Some(order)) => html(
            StatusCode::OK,
            pages::checkout_page(
                &order,
                &state.config,
                state.config.checkout_mode == CheckoutMode::Sandbox,
            ),
        ),
        Ok(None) => html(
            StatusCode::NOT_FOUND,
            pages::message_page("订单不存在", "没有找到对应的 LuckyPay 订单。"),
        ),
        Err(err) => internal_error(err),
    }
}

pub async fn checkout_pay(State(state): State<AppState>, Path(trade_no): Path<String>) -> Response {
    if state.config.checkout_mode != CheckoutMode::Sandbox {
        return html(
            StatusCode::ACCEPTED,
            pages::message_page(
                "等待确认",
                "当前是 manual 模式，需要管理员在控制台确认订单。",
            ),
        );
    }

    match mark_paid_and_notify(&state, &trade_no).await {
        Ok(Some(order)) => {
            Redirect::to(&signed_return_url(&order, &state.config.key)).into_response()
        }
        Ok(None) => html(
            StatusCode::NOT_FOUND,
            pages::message_page("订单不存在", "没有找到对应的 LuckyPay 订单。"),
        ),
        Err(err) => internal_error(err),
    }
}

pub async fn merchant_api_get(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    merchant_api(state, params).await
}

pub async fn merchant_api_post(
    State(state): State<AppState>,
    Form(params): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    merchant_api(state, params).await
}

pub async fn admin_config(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(response) = authorize(&headers, &state.config) {
        return response;
    }

    Json(json!({
        "pid": &state.config.pid,
        "merchant_name": &state.config.merchant_name,
        "checkout_mode": state.config.checkout_mode,
        "allowed_methods": &state.config.allowed_methods,
        "payment_instructions": &state.config.payment_instructions,
        "payment_note": &state.config.payment_note,
        "pay_address": state.config.public_base_url.clone().unwrap_or_else(|| format!("http://{}", state.config.bind)),
    }))
    .into_response()
}

pub async fn admin_orders(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LimitQuery>,
) -> Response {
    if let Err(response) = authorize(&headers, &state.config) {
        return response;
    }

    let limit = query.limit.unwrap_or(80);
    match (
        store::list_orders(&state.pool, limit).await,
        store::summarize(&state.pool).await,
    ) {
        (Ok(orders), Ok(summary)) => Json(json!({
            "orders": orders,
            "summary": summary,
        }))
        .into_response(),
        (Err(err), _) | (_, Err(err)) => internal_error(err),
    }
}

pub async fn admin_mark_paid(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(trade_no): Path<String>,
) -> Response {
    if let Err(response) = authorize(&headers, &state.config) {
        return response;
    }

    match mark_paid_and_notify(&state, &trade_no).await {
        Ok(Some(order)) => Json(json!({ "ok": true, "order": order })).into_response(),
        Ok(None) => Json(json!({ "ok": false, "message": "order not found" })).into_response(),
        Err(err) => internal_error(err),
    }
}

pub async fn admin_resend_notify(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(trade_no): Path<String>,
) -> Response {
    if let Err(response) = authorize(&headers, &state.config) {
        return response;
    }

    match store::get_order_by_trade_no(&state.pool, &trade_no).await {
        Ok(Some(order)) if order.status == "success" => {
            let report = send_notify(&state, &order).await;
            Json(json!({ "ok": report.success, "result": report.result })).into_response()
        }
        Ok(Some(_)) => Json(json!({ "ok": false, "message": "order is not paid" })).into_response(),
        Ok(None) => Json(json!({ "ok": false, "message": "order not found" })).into_response(),
        Err(err) => internal_error(err),
    }
}

async fn handle_submit(
    state: AppState,
    params: HashMap<String, String>,
    addr: SocketAddr,
) -> Response {
    let req = match validate_submit(&state.config, &params) {
        Ok(req) => req,
        Err(message) => {
            return html(
                StatusCode::BAD_REQUEST,
                pages::message_page("支付请求无效", &message),
            );
        }
    };

    match store::get_order_by_out_trade_no(&state.pool, &req.pid, &req.out_trade_no).await {
        Ok(Some(order)) => {
            return Redirect::to(&format!("/checkout/{}", order.trade_no)).into_response();
        }
        Ok(None) => {}
        Err(err) => return internal_error(err),
    }

    let order = NewOrder {
        pid: req.pid,
        trade_no: next_trade_no(),
        out_trade_no: req.out_trade_no,
        name: req.name,
        money: req.money,
        payment_type: req.payment_type,
        device: req.device,
        notify_url: req.notify_url,
        return_url: req.return_url,
        client_ip: Some(addr.ip().to_string()),
    };

    match store::create_order(&state.pool, order).await {
        Ok(order) => Redirect::to(&format!("/checkout/{}", order.trade_no)).into_response(),
        Err(err) => internal_error(err),
    }
}

async fn merchant_api(state: AppState, params: HashMap<String, String>) -> Json<serde_json::Value> {
    if params.get("pid") != Some(&state.config.pid) || params.get("key") != Some(&state.config.key)
    {
        return Json(json!({ "code": -1, "msg": "商户验证失败" }));
    }

    let act = params
        .get("act")
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "order".to_string());

    if act == "info" {
        return Json(json!({
            "code": 1,
            "msg": "ok",
            "pid": &state.config.pid,
            "name": &state.config.merchant_name,
            "methods": &state.config.allowed_methods,
        }));
    }

    if act != "order" && act != "query" {
        return Json(json!({ "code": -1, "msg": "不支持的接口动作" }));
    }

    let order = if let Some(trade_no) = params.get("trade_no").filter(|value| !value.is_empty()) {
        store::get_order_by_trade_no(&state.pool, trade_no).await
    } else if let Some(out_trade_no) = params.get("out_trade_no").filter(|value| !value.is_empty())
    {
        store::get_order_by_out_trade_no(&state.pool, &state.config.pid, out_trade_no).await
    } else {
        return Json(json!({ "code": -1, "msg": "缺少订单号" }));
    };

    match order {
        Ok(Some(order)) => Json(json!({
            "code": 1,
            "msg": "查询订单号成功",
            "pid": order.pid,
            "trade_no": order.trade_no,
            "out_trade_no": order.out_trade_no,
            "type": order.payment_type,
            "name": order.name,
            "money": order.money,
            "status": if order.status == "success" { 1 } else { 0 },
            "trade_status": epay::merchant_status(&order.status),
            "addtime": order.created_at,
            "endtime": order.paid_at,
        })),
        Ok(None) => Json(json!({ "code": -1, "msg": "订单不存在" })),
        Err(err) => Json(json!({ "code": -1, "msg": err.to_string() })),
    }
}

async fn mark_paid_and_notify(state: &AppState, trade_no: &str) -> anyhow::Result<Option<Order>> {
    let Some(order) = store::mark_paid(&state.pool, trade_no).await? else {
        return Ok(None);
    };

    let report = send_notify(state, &order).await;
    tracing::info!(
        trade_no = %order.trade_no,
        out_trade_no = %order.out_trade_no,
        notify_success = report.success,
        notify_result = %report.result,
        "order marked paid"
    );

    store::get_order_by_trade_no(&state.pool, trade_no).await
}

async fn send_notify(state: &AppState, order: &Order) -> NotifyReport {
    let params = epay::callback_params(order, &state.config.key);
    let report = match state
        .http
        .post(&order.notify_url)
        .form(&params)
        .send()
        .await
    {
        Ok(response) => {
            let status = response.status();
            match response.text().await {
                Ok(body) => {
                    let trimmed = body.trim();
                    let success = status.is_success() && trimmed == "success";
                    NotifyReport {
                        success,
                        result: truncate(&format!("HTTP {status}: {trimmed}"), 500),
                    }
                }
                Err(err) => NotifyReport {
                    success: false,
                    result: truncate(&format!("HTTP {status}, read body failed: {err}"), 500),
                },
            }
        }
        Err(err) => NotifyReport {
            success: false,
            result: truncate(&format!("request failed: {err}"), 500),
        },
    };

    if let Err(err) =
        store::update_notify_result(&state.pool, &order.trade_no, report.success, &report.result)
            .await
    {
        tracing::warn!(trade_no = %order.trade_no, error = %err, "failed to save notify result");
    }

    report
}

struct SubmitRequest {
    pid: String,
    out_trade_no: String,
    name: String,
    money: String,
    payment_type: String,
    device: String,
    notify_url: String,
    return_url: String,
}

fn validate_submit(
    config: &AppConfig,
    params: &HashMap<String, String>,
) -> Result<SubmitRequest, String> {
    let pid = required(params, "pid")?;
    if pid != config.pid {
        return Err("商户 ID 不匹配".to_string());
    }

    if params
        .get("sign_type")
        .is_some_and(|value| !value.eq_ignore_ascii_case(epay::SIGN_TYPE))
    {
        return Err("仅支持 MD5 签名".to_string());
    }

    if !epay::verify(params, &config.key) {
        return Err("签名校验失败".to_string());
    }

    let payment_type = required(params, "type")?.to_ascii_lowercase();
    if !config.method_allowed(&payment_type) {
        return Err(format!("不支持的支付方式: {payment_type}"));
    }

    let money = required(params, "money")?;
    validate_money(&money)?;

    let notify_url = required(params, "notify_url")?;
    validate_url(&notify_url, "notify_url")?;
    let return_url = required(params, "return_url")?;
    validate_url(&return_url, "return_url")?;

    Ok(SubmitRequest {
        pid,
        out_trade_no: required(params, "out_trade_no")?,
        name: required(params, "name")?,
        money,
        payment_type,
        device: params
            .get("device")
            .filter(|value| !value.is_empty())
            .cloned()
            .unwrap_or_else(|| "pc".to_string()),
        notify_url,
        return_url,
    })
}

fn required(params: &HashMap<String, String>, name: &str) -> Result<String, String> {
    params
        .get(name)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("缺少参数: {name}"))
}

fn validate_money(value: &str) -> Result<(), String> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| "金额格式无效".to_string())?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err("金额必须大于 0".to_string());
    }
    Ok(())
}

fn validate_url(value: &str, name: &str) -> Result<(), String> {
    let url = Url::parse(value).map_err(|_| format!("{name} 不是有效 URL"))?;
    match url.scheme() {
        "http" | "https" => Ok(()),
        _ => Err(format!("{name} 仅支持 http/https")),
    }
}

fn signed_return_url(order: &Order, key: &str) -> String {
    let params = epay::callback_params(order, key);
    append_query(&order.return_url, &params)
}

fn append_query(base: &str, params: &HashMap<String, String>) -> String {
    match Url::parse(base) {
        Ok(mut url) => {
            {
                let mut query = url.query_pairs_mut();
                for (name, value) in params {
                    query.append_pair(name, value);
                }
            }
            url.to_string()
        }
        Err(_) => base.to_string(),
    }
}

fn authorize(headers: &HeaderMap, config: &AppConfig) -> Result<(), Response> {
    let token = headers
        .get("x-admin-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer "))
                .map(str::trim)
        });

    if token == Some(config.admin_token.as_str()) {
        Ok(())
    } else {
        Err((StatusCode::UNAUTHORIZED, "unauthorized").into_response())
    }
}

fn next_trade_no() -> String {
    let millis = chrono::Utc::now().timestamp_millis();
    let suffix = rand::thread_rng().gen_range(100_000..=999_999);
    format!("LP{millis}{suffix}")
}

fn truncate(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn html(status: StatusCode, body: String) -> Response {
    (status, Html(body)).into_response()
}

fn internal_error(err: anyhow::Error) -> Response {
    tracing::error!(error = %err, "request failed");
    html(
        StatusCode::INTERNAL_SERVER_ERROR,
        pages::message_page("服务错误", &err.to_string()),
    )
}
