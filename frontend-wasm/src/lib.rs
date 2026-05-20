use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Deserialize;

static LAST_OUTPUT_LEN: AtomicUsize = AtomicUsize::new(0);

#[derive(Deserialize)]
struct OrdersPayload {
    orders: Vec<OrderRow>,
}

#[derive(Deserialize)]
struct OrderRow {
    trade_no: String,
    out_trade_no: String,
    money: String,
    #[serde(rename = "type")]
    payment_type: String,
    status: String,
    notify_status: String,
    notify_attempts: i64,
    created_at: Option<i64>,
}

#[derive(Deserialize)]
struct CheckoutPayload {
    status: String,
    can_self_complete: bool,
    payment_type: String,
    instruction: Option<PaymentInstructionPayload>,
    payment_note: Option<String>,
}

#[derive(Deserialize)]
struct PaymentInstructionPayload {
    label: String,
    qr_url: Option<String>,
    account: Option<String>,
    note: Option<String>,
}

#[unsafe(no_mangle)]
pub extern "C" fn lp_alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len);
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lp_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        unsafe {
            drop(Vec::from_raw_parts(ptr, 0, len));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn lp_output_len() -> usize {
    LAST_OUTPUT_LEN.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lp_render_orders_json(ptr: *const u8, len: usize) -> *mut u8 {
    let input = unsafe { read_utf8(ptr, len) };
    let output = match input.and_then(|value| serde_json::from_str::<OrdersPayload>(value).ok()) {
        Some(payload) => render_orders(&payload),
        None => empty_row("订单数据解析失败"),
    };
    leak_output(output)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn lp_render_checkout_instruction_json(
    ptr: *const u8,
    len: usize,
) -> *mut u8 {
    let input = unsafe { read_utf8(ptr, len) };
    let output = match input.and_then(|value| serde_json::from_str::<CheckoutPayload>(value).ok()) {
        Some(payload) => render_checkout_instruction(&payload),
        None => String::new(),
    };
    leak_output(output)
}

unsafe fn read_utf8<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(bytes).ok()
}

fn leak_output(output: String) -> *mut u8 {
    let mut bytes = output.into_bytes().into_boxed_slice();
    let ptr = bytes.as_mut_ptr();
    LAST_OUTPUT_LEN.store(bytes.len(), Ordering::Relaxed);
    std::mem::forget(bytes);
    ptr
}

fn render_orders(payload: &OrdersPayload) -> String {
    if payload.orders.is_empty() {
        return empty_row("暂无订单");
    }

    payload
        .orders
        .iter()
        .map(render_order_row)
        .collect::<Vec<_>>()
        .join("")
}

fn render_order_row(order: &OrderRow) -> String {
    let pay_button = if order.status == "pending" {
        format!(
            r#"<button class="green" data-act="/admin/orders/{}/mark-paid">确认</button>"#,
            attr(&order.trade_no)
        )
    } else {
        String::new()
    };
    let notify_button = if order.status == "success" {
        format!(
            r#"<button data-act="/admin/orders/{}/notify">通知</button>"#,
            attr(&order.trade_no)
        )
    } else {
        String::new()
    };
    let created_at = order
        .created_at
        .map(|ts| format!(r#"<time data-ts="{ts}"></time>"#))
        .unwrap_or_else(|| "-".to_string());

    format!(
        r#"<tr>
<td class="mono">{trade_no}</td>
<td class="mono">{out_trade_no}</td>
<td>{money}</td>
<td>{payment_type}</td>
<td>{status}</td>
<td>{notify_status} · {notify_attempts}</td>
<td>{created_at}</td>
<td class="actions">{pay_button}{notify_button}<a href="/checkout/{trade_no_attr}" target="_blank"><button>打开</button></a></td>
</tr>"#,
        trade_no = text(&order.trade_no),
        out_trade_no = text(&order.out_trade_no),
        money = text(&order.money),
        payment_type = text(&order.payment_type),
        status = pill(&order.status),
        notify_status = pill(&order.notify_status),
        notify_attempts = order.notify_attempts,
        created_at = created_at,
        pay_button = pay_button,
        notify_button = notify_button,
        trade_no_attr = attr(&order.trade_no),
    )
}

fn render_checkout_instruction(payload: &CheckoutPayload) -> String {
    if payload.status == "success" || payload.can_self_complete {
        return String::new();
    }

    let label = payload
        .instruction
        .as_ref()
        .map(|item| item.label.as_str())
        .unwrap_or(payload.payment_type.as_str());
    let qr_html = payload
        .instruction
        .as_ref()
        .and_then(|item| item.qr_url.as_deref())
        .map(|url| {
            format!(
                r#"<div class="qr"><img src="{}" alt="{} 收款码"></div>"#,
                attr(url),
                attr(label)
            )
        })
        .unwrap_or_else(|| r#"<div class="qr"><p>未配置该支付方式的收款码</p></div>"#.to_string());
    let account_html = payload
        .instruction
        .as_ref()
        .and_then(|item| item.account.as_deref())
        .map(|account| {
            format!(
                r#"<div class="account"><span>收款账号</span><span class="mono">{}</span></div>"#,
                text(account)
            )
        })
        .unwrap_or_default();
    let note = payload
        .instruction
        .as_ref()
        .and_then(|item| item.note.as_deref())
        .or(payload.payment_note.as_deref())
        .unwrap_or("付款后请等待管理员确认，订单完成后系统会自动回调商户。");

    format!(
        r#"<section class="paybox"><h2>{}</h2>{}{}<p>{}</p></section>"#,
        text(label),
        qr_html,
        account_html,
        text(note)
    )
}

fn empty_row(message: &str) -> String {
    format!(
        r#"<tr><td colspan="8" class="empty">{}</td></tr>"#,
        text(message)
    )
}

fn pill(value: &str) -> String {
    let class_name = match value {
        "success" => "success",
        "failed" => "failed",
        _ => "pending",
    };
    format!(r#"<span class="pill {class_name}">{}</span>"#, text(value))
}

fn text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn attr(value: &str) -> String {
    text(value)
}
