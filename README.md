# LuckyPay

LuckyPay 是一个 Rust 写的轻量易支付兼容网关，面向旁边的 `new-api` 项目接入使用。它实现了 `go-epay` 客户端实际依赖的协议面：

- `GET/POST /submit.php`：接收易支付下单表单，验签后生成收银台订单。
- `GET/POST /mapi.php`：同 `/submit.php`，兼容部分易支付客户端命名。
- `GET/POST /api.php`：支持 `act=info`、`act=order`、`act=query` 订单查询。
- 支付完成后向商户 `notify_url` 发送易支付回调，字段包含 `pid`、`type`、`trade_no`、`out_trade_no`、`name`、`money`、`trade_status`、`sign`、`sign_type`。
- `/`：轻量管理页，查看订单、手动确认、补发通知。

## 运行

```bash
cp .env.example .env
# 编辑 .env，至少修改 LUCKYPAY_KEY 和 LUCKYPAY_ADMIN_TOKEN
set -a
. ./.env
set +a
cargo run
```

也可以用脚本后台启动：

```bash
./scripts/start.sh
./scripts/stop.sh
```

默认监听 `0.0.0.0:3100`，SQLite 数据库为 `luckypay.db`。前端交互由 Rust 编译到 `public/luckypay_frontend.wasm`，`./scripts/start.sh` 会自动构建这个 WASM 文件；手动运行 `cargo run` 前先执行：

```bash
./scripts/build-wasm.sh
```

关键环境变量：

| 变量 | 说明 |
| --- | --- |
| `LUCKYPAY_BIND` | Rust 服务监听地址 |
| `LUCKYPAY_PUBLIC_BASE_URL` | 给 `new-api` 填的易支付基础地址，不带 `/submit.php` |
| `LUCKYPAY_PID` | 易支付商户 ID，对应 `new-api` 的 `EpayId` |
| `LUCKYPAY_KEY` | 易支付商户密钥，对应 `new-api` 的 `EpayKey` |
| `LUCKYPAY_ADMIN_TOKEN` | 管理页 API Token |
| `LUCKYPAY_METHODS` | 支持的支付方式，默认 `alipay,wxpay` |
| `LUCKYPAY_CHECKOUT_MODE` | `sandbox` 允许用户在收银台自助完成支付；`manual` 需要管理员在控制台确认 |
| `LUCKYPAY_PAYMENT_NOTE` | 人工收款时展示在收银台的全局备注 |
| `LUCKYPAY_ALIPAY_QR_URL` | 支付宝收款码图片 URL |
| `LUCKYPAY_ALIPAY_ACCOUNT` | 支付宝收款账号 |
| `LUCKYPAY_WXPAY_QR_URL` | 微信收款码图片 URL |
| `LUCKYPAY_WXPAY_ACCOUNT` | 微信收款账号 |

## 接入 new-api

进入 `new-api` 管理后台的支付设置：

```text
PayAddress = http://127.0.0.1:3100
EpayId     = 10001
EpayKey    = replace-with-a-long-random-secret
```

支付方式 JSON 建议：

```json
[
  {
    "name": "支付宝",
    "type": "alipay",
    "color": "#1677FF",
    "min_topup": "1"
  },
  {
    "name": "微信",
    "type": "wxpay",
    "color": "#07C160",
    "min_topup": "1"
  }
]
```

如果 `new-api` 和 LuckyPay 不在同一台机器或容器网络内，`new-api` 的 `CustomCallbackAddress` 必须填 LuckyPay 能访问到的 `new-api` 地址，因为 LuckyPay 会主动请求：

```text
/api/user/epay/notify
/api/subscription/epay/notify
```

`PayAddress` 只填基础地址，`new-api` 的 `go-epay` 客户端会自动拼接 `/submit.php`。

## 模式说明

`sandbox` 适合本地联调：用户打开收银台后点击“完成支付”，LuckyPay 会立刻标记订单成功、通知 `new-api` 并跳转 `return_url`。

`manual` 适合没有真实通道时的人工收款：用户订单保持 pending，管理员在 LuckyPay 首页输入 `LUCKYPAY_ADMIN_TOKEN` 后点击“确认”，系统再回调 `new-api`。

人工收款模式下可以在 `.env` 配置收款码：

```bash
LUCKYPAY_CHECKOUT_MODE=manual
LUCKYPAY_ALIPAY_QR_URL=https://example.com/alipay-qr.png
LUCKYPAY_ALIPAY_ACCOUNT=pay@example.com
LUCKYPAY_WXPAY_QR_URL=https://example.com/wxpay-qr.png
LUCKYPAY_WXPAY_ACCOUNT=微信号或手机号
LUCKYPAY_PAYMENT_NOTE=付款后请备注商户订单号，管理员确认后系统会自动到账。
```

自定义支付方式也按同样规则配置。比如支付方式 `custom1` 对应：

```bash
LUCKYPAY_CUSTOM1_LABEL=自定义支付
LUCKYPAY_CUSTOM1_QR_URL=https://example.com/custom-qr.png
LUCKYPAY_CUSTOM1_ACCOUNT=custom-account
LUCKYPAY_CUSTOM1_NOTE=自定义说明
```

## Docker

```bash
docker compose up -d --build
```

生产部署前修改 `docker-compose.yml` 中的 `LUCKYPAY_KEY`、`LUCKYPAY_ADMIN_TOKEN`、`LUCKYPAY_PUBLIC_BASE_URL` 和收款码配置。SQLite 数据保存在 `./data/luckypay.db`。

当前版本没有接入真实支付宝/微信官方支付清算通道；它提供的是易支付协议层、订单台账和确认/回调能力。要接真实支付渠道，可以在 `mark_paid_and_notify` 前增加外部通道验单逻辑。
