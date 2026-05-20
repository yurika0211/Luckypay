use serde_json::json;

use crate::{config::AppConfig, store::Order};

pub fn dashboard_page(config: &AppConfig) -> String {
    let public_hint = config
        .public_base_url
        .clone()
        .unwrap_or_else(|| format!("http://{}", config.bind));
    let methods = config.allowed_methods.join(", ");
    let configured_methods = config
        .payment_instructions
        .values()
        .filter(|item| item.qr_url.is_some() || item.account.is_some() || item.note.is_some())
        .count();

    format!(
        r###"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{merchant} 控制台</title>
  <style>
    :root {{
      color-scheme: light;
      --ink: #172033;
      --muted: #667085;
      --line: #d7dde8;
      --panel: #ffffff;
      --blue: #1677ff;
      --green: #12b76a;
      --red: #e5484d;
      --amber: #b7791f;
      --bg: #f6f8fb;
    }}
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0;
      font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif;
      color: var(--ink);
      background: var(--bg);
    }}
    .shell {{ width: min(1180px, calc(100% - 32px)); margin: 0 auto; padding: 24px 0 40px; }}
    header {{ display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; margin-bottom: 18px; }}
    h1 {{ margin: 0 0 6px; font-size: 26px; line-height: 1.2; letter-spacing: 0; }}
    p {{ margin: 0; color: var(--muted); line-height: 1.6; }}
    .actions {{ display: flex; gap: 8px; align-items: center; flex-wrap: wrap; justify-content: flex-end; }}
    input, button, select {{
      height: 38px;
      border-radius: 8px;
      border: 1px solid var(--line);
      background: #fff;
      color: var(--ink);
      font: inherit;
      padding: 0 12px;
    }}
    input {{ min-width: 240px; }}
    button {{ cursor: pointer; display: inline-flex; align-items: center; justify-content: center; gap: 6px; font-weight: 600; }}
    button.primary {{ background: var(--blue); color: #fff; border-color: var(--blue); }}
    button.green {{ background: var(--green); color: #fff; border-color: var(--green); }}
    button.red {{ background: #fff; color: var(--red); border-color: #f4b4b7; }}
    button:disabled {{ cursor: not-allowed; opacity: .55; }}
    .grid {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; margin: 18px 0; }}
    .card {{
      background: var(--panel);
      border: 1px solid var(--line);
      border-radius: 8px;
      padding: 16px;
      min-height: 104px;
    }}
    .metric {{ font-size: 30px; font-weight: 760; margin-top: 8px; }}
    .metric.blue {{ color: var(--blue); }}
    .metric.green {{ color: var(--green); }}
    .metric.amber {{ color: var(--amber); }}
    .metric.red {{ color: var(--red); }}
    .config {{
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 10px;
      margin: 0 0 18px;
    }}
    .config code {{
      display: block;
      overflow-wrap: anywhere;
      background: #eef3fb;
      border: 1px solid #dce6f5;
      border-radius: 8px;
      padding: 10px 12px;
      line-height: 1.55;
      color: #253858;
    }}
    .table-wrap {{ overflow-x: auto; background: #fff; border: 1px solid var(--line); border-radius: 8px; }}
    table {{ border-collapse: collapse; width: 100%; min-width: 980px; }}
    th, td {{ padding: 12px 14px; border-bottom: 1px solid #e8edf5; text-align: left; white-space: nowrap; }}
    th {{ font-size: 13px; color: var(--muted); background: #fbfcfe; }}
    tr:last-child td {{ border-bottom: 0; }}
    .pill {{ display: inline-flex; align-items: center; height: 24px; padding: 0 9px; border-radius: 999px; font-size: 12px; font-weight: 700; }}
    .pending {{ color: #8a5a00; background: #fff2c6; }}
    .success {{ color: #067647; background: #d1fadf; }}
    .failed {{ color: #b42318; background: #fee4e2; }}
    .mono {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }}
    .empty {{ padding: 38px; text-align: center; color: var(--muted); }}
    @media (max-width: 860px) {{
      header {{ display: block; }}
      .actions {{ justify-content: flex-start; margin-top: 14px; }}
      .grid, .config {{ grid-template-columns: 1fr; }}
      input {{ width: 100%; min-width: 0; }}
    }}
  </style>
</head>
<body>
  <main class="shell">
    <header>
      <div>
        <h1>{merchant}</h1>
        <p>PID <span class="mono">{pid}</span> · {mode} · {methods}</p>
      </div>
      <div class="actions">
        <input id="token" type="password" autocomplete="current-password" placeholder="Admin Token">
        <button class="primary" id="saveToken">保存</button>
        <button id="refresh">刷新</button>
      </div>
    </header>

    <section class="config">
      <code>new-api PayAddress: {public_hint}</code>
      <code>new-api EpayId: {pid}</code>
      <code>收款配置: {configured_methods}/{method_count}</code>
      <code>收银台模式: {mode}</code>
    </section>

    <section class="grid">
      <div class="card"><p>订单总数</p><div class="metric blue" id="mTotal">0</div></div>
      <div class="card"><p>待支付</p><div class="metric amber" id="mPending">0</div></div>
      <div class="card"><p>已支付</p><div class="metric green" id="mSuccess">0</div></div>
      <div class="card"><p>通知失败</p><div class="metric red" id="mFailed">0</div></div>
    </section>

    <section class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>平台订单</th>
            <th>商户订单</th>
            <th>金额</th>
            <th>方式</th>
            <th>状态</th>
            <th>通知</th>
            <th>创建时间</th>
            <th>操作</th>
          </tr>
        </thead>
        <tbody id="orders">
          <tr><td colspan="8" class="empty">等待加载</td></tr>
        </tbody>
      </table>
    </section>
  </main>

  <script>
    const $ = (id) => document.getElementById(id);
    const wasm = {{ instance: null, ready: null }};
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();
    const tokenInput = $("token");
    tokenInput.value = localStorage.getItem("luckypay_admin_token") || "";

    function initWasm() {{
      if (wasm.ready) return wasm.ready;
      wasm.ready = fetch("/assets/luckypay_frontend.wasm")
        .then((res) => {{
          if (!res.ok) throw new Error("WASM 加载失败");
          return res.arrayBuffer();
        }})
        .then((bytes) => WebAssembly.instantiate(bytes, {{}}))
        .then((result) => {{
          wasm.instance = result.instance;
          return result.instance;
        }});
      return wasm.ready;
    }}

    async function wasmString(fnName, payload) {{
      const instance = await initWasm();
      const exports = instance.exports;
      const input = encoder.encode(payload);
      const inputPtr = exports.lp_alloc(input.length);
      new Uint8Array(exports.memory.buffer).set(input, inputPtr);
      const outputPtr = exports[fnName](inputPtr, input.length);
      const outputLen = exports.lp_output_len();
      const output = new Uint8Array(exports.memory.buffer, outputPtr, outputLen).slice();
      exports.lp_dealloc(inputPtr, input.length);
      exports.lp_dealloc(outputPtr, outputLen);
      return decoder.decode(output);
    }}

    $("saveToken").onclick = () => {{
      localStorage.setItem("luckypay_admin_token", tokenInput.value.trim());
      loadOrders();
    }};
    $("refresh").onclick = () => loadOrders();

    function token() {{
      return tokenInput.value.trim() || localStorage.getItem("luckypay_admin_token") || "";
    }}

    function headers() {{
      return {{ "x-admin-token": token() }};
    }}

    function fmt(ts) {{
      if (!ts) return "-";
      return new Date(ts * 1000).toLocaleString();
    }}

    async function action(path, button) {{
      button.disabled = true;
      try {{
        const res = await fetch(path, {{ method: "POST", headers: headers() }});
        if (!res.ok) throw new Error(await res.text());
        await loadOrders();
      }} catch (err) {{
        alert(err.message || String(err));
      }} finally {{
        button.disabled = false;
      }}
    }}

    async function loadOrders() {{
      const tbody = $("orders");
      tbody.innerHTML = `<tr><td colspan="8" class="empty">加载中</td></tr>`;
      try {{
        const res = await fetch("/admin/orders?limit=80", {{ headers: headers() }});
        if (!res.ok) throw new Error(res.status === 401 ? "Admin Token 不正确" : await res.text());
        const data = await res.json();
        $("mTotal").textContent = data.summary.total;
        $("mPending").textContent = data.summary.pending;
        $("mSuccess").textContent = data.summary.success;
        $("mFailed").textContent = data.summary.notify_failed;
        tbody.innerHTML = await wasmString("lp_render_orders_json", JSON.stringify(data));
        tbody.querySelectorAll("time[data-ts]").forEach((el) => {{
          el.textContent = fmt(Number(el.getAttribute("data-ts")));
        }});
        tbody.querySelectorAll("button[data-act]").forEach((btn) => {{
          btn.onclick = () => action(btn.getAttribute("data-act"), btn);
        }});
      }} catch (err) {{
        tbody.innerHTML = `<tr><td colspan="8" class="empty">${{err.message || String(err)}}</td></tr>`;
      }}
    }}

    loadOrders();
    setInterval(loadOrders, 12000);
  </script>
</body>
</html>"###,
        merchant = escape_html(&config.merchant_name),
        pid = escape_html(&config.pid),
        mode = config.checkout_mode.as_str(),
        methods = escape_html(&methods),
        public_hint = escape_html(&public_hint),
        configured_methods = configured_methods,
        method_count = config.allowed_methods.len(),
    )
}

pub fn checkout_page(order: &Order, config: &AppConfig, can_self_complete: bool) -> String {
    let title = if order.status == "success" {
        "支付已完成"
    } else {
        "确认支付"
    };
    let status_class = if order.status == "success" {
        "success"
    } else {
        "pending"
    };
    let action = if order.status == "success" {
        r#"<a class="button primary" href="/">返回</a>"#.to_string()
    } else if can_self_complete {
        format!(
            r#"<form method="post" action="/checkout/{}/pay"><button class="button primary" type="submit">完成支付</button></form>"#,
            escape_html(&order.trade_no)
        )
    } else {
        r#"<button class="button" type="button" disabled>等待确认</button>"#.to_string()
    };
    let checkout_payload = checkout_payload_json(order, config, can_self_complete);

    format!(
        r###"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{title} · {merchant}</title>
  <style>
    * {{ box-sizing: border-box; }}
    body {{
      min-height: 100vh;
      margin: 0;
      display: grid;
      place-items: center;
      padding: 22px;
      background: #f4f7fb;
      color: #172033;
      font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif;
    }}
    .panel {{
      width: min(440px, 100%);
      background: #fff;
      border: 1px solid #d9e2ef;
      border-radius: 8px;
      box-shadow: 0 18px 55px rgba(16, 24, 40, .12);
      overflow: hidden;
    }}
    .top {{ padding: 22px 22px 18px; border-bottom: 1px solid #edf1f6; }}
    h1 {{ margin: 0; font-size: 24px; letter-spacing: 0; }}
    .merchant {{ margin-top: 7px; color: #667085; }}
    .amount {{ padding: 24px 22px 12px; font-size: 42px; font-weight: 780; line-height: 1; }}
    .amount small {{ font-size: 17px; color: #667085; font-weight: 650; }}
    dl {{ display: grid; grid-template-columns: 92px 1fr; gap: 12px 10px; padding: 12px 22px 22px; margin: 0; }}
    dt {{ color: #667085; }}
    dd {{ margin: 0; min-width: 0; overflow-wrap: anywhere; }}
    .mono {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }}
    .pill {{ display: inline-flex; align-items: center; height: 24px; padding: 0 9px; border-radius: 999px; font-size: 12px; font-weight: 760; }}
    .pending {{ color: #8a5a00; background: #fff2c6; }}
    .success {{ color: #067647; background: #d1fadf; }}
    .paybox {{
      margin: 0 22px 18px;
      padding: 14px;
      border: 1px solid #d9e2ef;
      border-radius: 8px;
      background: #f8fbff;
    }}
    .paybox h2 {{ margin: 0 0 10px; font-size: 15px; letter-spacing: 0; }}
    .paybox p {{ margin: 8px 0 0; color: #667085; line-height: 1.65; }}
    .qr {{
      display: grid;
      place-items: center;
      min-height: 220px;
      background: #fff;
      border: 1px solid #e4e9f2;
      border-radius: 8px;
      overflow: hidden;
    }}
    .qr img {{ width: 220px; max-width: 100%; aspect-ratio: 1; object-fit: contain; }}
    .account {{
      display: grid;
      grid-template-columns: 70px 1fr;
      gap: 8px;
      margin-top: 10px;
      color: #344054;
      overflow-wrap: anywhere;
    }}
    .account span:first-child {{ color: #667085; }}
    .foot {{ display: flex; gap: 10px; padding: 18px 22px 22px; border-top: 1px solid #edf1f6; }}
    .button {{
      width: 100%;
      height: 42px;
      border-radius: 8px;
      border: 1px solid #cfd8e6;
      background: #fff;
      color: #172033;
      font: inherit;
      font-weight: 700;
      cursor: pointer;
      text-decoration: none;
      display: inline-flex;
      justify-content: center;
      align-items: center;
    }}
    .button.primary {{ background: #1677ff; color: #fff; border-color: #1677ff; }}
    .button:disabled {{ cursor: not-allowed; opacity: .62; }}
    form {{ width: 100%; margin: 0; }}
  </style>
</head>
<body>
  <main class="panel">
    <section class="top">
      <h1>{title}</h1>
      <div class="merchant">{merchant}</div>
    </section>
    <section class="amount"><small>CNY</small> {money}</section>
    <dl>
      <dt>商品</dt><dd>{name}</dd>
      <dt>支付方式</dt><dd>{payment_type}</dd>
      <dt>状态</dt><dd><span class="pill {status_class}">{status}</span></dd>
      <dt>商户订单</dt><dd class="mono">{out_trade_no}</dd>
      <dt>平台订单</dt><dd class="mono">{trade_no}</dd>
    </dl>
    <div id="payment-instruction"></div>
    <section class="foot">{action}</section>
  </main>
  <script type="application/json" id="checkout-payload">{checkout_payload}</script>
  <script>
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();

    async function wasmString(fnName, payload) {{
      const res = await fetch("/assets/luckypay_frontend.wasm");
      if (!res.ok) throw new Error("WASM 加载失败");
      const bytes = await res.arrayBuffer();
      const result = await WebAssembly.instantiate(bytes, {{}});
      const exports = result.instance.exports;
      const input = encoder.encode(payload);
      const inputPtr = exports.lp_alloc(input.length);
      new Uint8Array(exports.memory.buffer).set(input, inputPtr);
      const outputPtr = exports[fnName](inputPtr, input.length);
      const outputLen = exports.lp_output_len();
      const output = new Uint8Array(exports.memory.buffer, outputPtr, outputLen).slice();
      exports.lp_dealloc(inputPtr, input.length);
      exports.lp_dealloc(outputPtr, outputLen);
      return decoder.decode(output);
    }}

    wasmString(
      "lp_render_checkout_instruction_json",
      document.getElementById("checkout-payload").textContent
    ).then((html) => {{
      document.getElementById("payment-instruction").innerHTML = html;
    }}).catch(() => {{}});
  </script>
</body>
</html>"###,
        title = title,
        merchant = escape_html(&config.merchant_name),
        money = escape_html(&order.money),
        name = escape_html(&order.name),
        payment_type = escape_html(&order.payment_type),
        status = escape_html(&order.status),
        status_class = status_class,
        out_trade_no = escape_html(&order.out_trade_no),
        trade_no = escape_html(&order.trade_no),
        checkout_payload = escape_html(&checkout_payload),
        action = action,
    )
}

fn checkout_payload_json(order: &Order, config: &AppConfig, can_self_complete: bool) -> String {
    let instruction = config.payment_instruction(&order.payment_type);
    json!({
        "status": &order.status,
        "can_self_complete": can_self_complete,
        "payment_type": &order.payment_type,
        "instruction": instruction,
        "payment_note": &config.payment_note,
    })
    .to_string()
}

pub fn message_page(title: &str, message: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{title}</title>
  <style>
    body {{
      min-height: 100vh;
      margin: 0;
      display: grid;
      place-items: center;
      padding: 20px;
      background: #f6f8fb;
      color: #172033;
      font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif;
    }}
    main {{
      width: min(520px, 100%);
      background: #fff;
      border: 1px solid #d9e2ef;
      border-radius: 8px;
      padding: 24px;
    }}
    h1 {{ margin: 0 0 10px; font-size: 23px; }}
    p {{ margin: 0; color: #667085; line-height: 1.7; }}
    a {{ color: #1677ff; }}
  </style>
</head>
<body><main><h1>{title}</h1><p>{message}</p></main></body>
</html>"#,
        title = escape_html(title),
        message = escape_html(message),
    )
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
