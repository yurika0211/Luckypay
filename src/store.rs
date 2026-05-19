use serde::Serialize;
use sqlx::{Row, SqlitePool};

#[derive(Clone, Debug, Serialize)]
pub struct Order {
    pub id: i64,
    pub pid: String,
    pub trade_no: String,
    pub out_trade_no: String,
    pub name: String,
    pub money: String,
    #[serde(rename = "type")]
    pub payment_type: String,
    pub device: String,
    pub notify_url: String,
    pub return_url: String,
    pub status: String,
    pub notify_status: String,
    pub notify_attempts: i64,
    pub last_notify_result: Option<String>,
    pub client_ip: Option<String>,
    pub created_at: i64,
    pub paid_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct OrderSummary {
    pub total: i64,
    pub pending: i64,
    pub success: i64,
    pub notify_failed: i64,
}

#[derive(Clone, Debug)]
pub struct NewOrder {
    pub pid: String,
    pub trade_no: String,
    pub out_trade_no: String,
    pub name: String,
    pub money: String,
    pub payment_type: String,
    pub device: String,
    pub notify_url: String,
    pub return_url: String,
    pub client_ip: Option<String>,
}

pub async fn migrate(pool: &SqlitePool) -> anyhow::Result<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS orders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            pid TEXT NOT NULL,
            trade_no TEXT NOT NULL UNIQUE,
            out_trade_no TEXT NOT NULL,
            name TEXT NOT NULL,
            money TEXT NOT NULL,
            payment_type TEXT NOT NULL,
            device TEXT NOT NULL,
            notify_url TEXT NOT NULL,
            return_url TEXT NOT NULL,
            status TEXT NOT NULL,
            notify_status TEXT NOT NULL DEFAULT 'pending',
            notify_attempts INTEGER NOT NULL DEFAULT 0,
            last_notify_result TEXT,
            client_ip TEXT,
            created_at INTEGER NOT NULL,
            paid_at INTEGER
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_orders_pid_out_trade_no ON orders(pid, out_trade_no)",
    )
    .execute(pool)
    .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_orders_status ON orders(status)")
        .execute(pool)
        .await?;

    Ok(())
}

pub async fn create_order(pool: &SqlitePool, order: NewOrder) -> anyhow::Result<Order> {
    let now = now_ts();
    sqlx::query(
        r#"
        INSERT INTO orders (
            pid, trade_no, out_trade_no, name, money, payment_type, device,
            notify_url, return_url, status, notify_status, client_ip, created_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', 'pending', ?, ?)
        "#,
    )
    .bind(&order.pid)
    .bind(&order.trade_no)
    .bind(&order.out_trade_no)
    .bind(&order.name)
    .bind(&order.money)
    .bind(&order.payment_type)
    .bind(&order.device)
    .bind(&order.notify_url)
    .bind(&order.return_url)
    .bind(&order.client_ip)
    .bind(now)
    .execute(pool)
    .await?;

    get_order_by_trade_no(pool, &order.trade_no)
        .await?
        .ok_or_else(|| anyhow::anyhow!("created order was not found"))
}

pub async fn get_order_by_trade_no(
    pool: &SqlitePool,
    trade_no: &str,
) -> anyhow::Result<Option<Order>> {
    let row = sqlx::query("SELECT * FROM orders WHERE trade_no = ?")
        .bind(trade_no)
        .fetch_optional(pool)
        .await?;

    row.map(row_to_order).transpose()
}

pub async fn get_order_by_out_trade_no(
    pool: &SqlitePool,
    pid: &str,
    out_trade_no: &str,
) -> anyhow::Result<Option<Order>> {
    let row = sqlx::query("SELECT * FROM orders WHERE pid = ? AND out_trade_no = ?")
        .bind(pid)
        .bind(out_trade_no)
        .fetch_optional(pool)
        .await?;

    row.map(row_to_order).transpose()
}

pub async fn list_orders(pool: &SqlitePool, limit: i64) -> anyhow::Result<Vec<Order>> {
    let rows = sqlx::query("SELECT * FROM orders ORDER BY id DESC LIMIT ?")
        .bind(limit.clamp(1, 200))
        .fetch_all(pool)
        .await?;

    rows.into_iter().map(row_to_order).collect()
}

pub async fn summarize(pool: &SqlitePool) -> anyhow::Result<OrderSummary> {
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders")
        .fetch_one(pool)
        .await?;
    let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE status = 'pending'")
        .fetch_one(pool)
        .await?;
    let success: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE status = 'success'")
        .fetch_one(pool)
        .await?;
    let notify_failed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE status = 'success' AND notify_status = 'failed'",
    )
    .fetch_one(pool)
    .await?;

    Ok(OrderSummary {
        total,
        pending,
        success,
        notify_failed,
    })
}

pub async fn mark_paid(pool: &SqlitePool, trade_no: &str) -> anyhow::Result<Option<Order>> {
    let now = now_ts();
    sqlx::query(
        r#"
        UPDATE orders
        SET status = 'success',
            paid_at = COALESCE(paid_at, ?)
        WHERE trade_no = ?
        "#,
    )
    .bind(now)
    .bind(trade_no)
    .execute(pool)
    .await?;

    get_order_by_trade_no(pool, trade_no).await
}

pub async fn update_notify_result(
    pool: &SqlitePool,
    trade_no: &str,
    success: bool,
    result: &str,
) -> anyhow::Result<()> {
    let notify_status = if success { "success" } else { "failed" };
    sqlx::query(
        r#"
        UPDATE orders
        SET notify_status = ?,
            notify_attempts = notify_attempts + 1,
            last_notify_result = ?
        WHERE trade_no = ?
        "#,
    )
    .bind(notify_status)
    .bind(result)
    .bind(trade_no)
    .execute(pool)
    .await?;

    Ok(())
}

pub fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

fn row_to_order(row: sqlx::sqlite::SqliteRow) -> anyhow::Result<Order> {
    Ok(Order {
        id: row.try_get("id")?,
        pid: row.try_get("pid")?,
        trade_no: row.try_get("trade_no")?,
        out_trade_no: row.try_get("out_trade_no")?,
        name: row.try_get("name")?,
        money: row.try_get("money")?,
        payment_type: row.try_get("payment_type")?,
        device: row.try_get("device")?,
        notify_url: row.try_get("notify_url")?,
        return_url: row.try_get("return_url")?,
        status: row.try_get("status")?,
        notify_status: row.try_get("notify_status")?,
        notify_attempts: row.try_get("notify_attempts")?,
        last_notify_result: row.try_get("last_notify_result")?,
        client_ip: row.try_get("client_ip")?,
        created_at: row.try_get("created_at")?,
        paid_at: row.try_get("paid_at")?,
    })
}
