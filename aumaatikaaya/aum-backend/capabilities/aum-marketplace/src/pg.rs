use crate::{ContractError, Order, OrderStore, RegisterOrder, Result};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed order store.
pub struct PgOrderStore {
    pool: PgPool,
}
impl PgOrderStore {
    /// Create a new PostgreSQL order store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS orders (
    id UUID PRIMARY KEY,
    product_name TEXT NOT NULL,
    variety_name TEXT NOT NULL,
    quantity INT NOT NULL,
    unit_price DOUBLE PRECISION NOT NULL,
    total_price DOUBLE PRECISION NOT NULL,
    customer_name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending'
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl OrderStore for PgOrderStore {
    async fn register(&self, input: RegisterOrder) -> Result<Order> {
        if input.product_name.trim().is_empty() {
            return Err(ContractError::Invalid("product_name required".into()));
        }
        let id = Uuid::now_v7();
        let total = input.quantity as f64 * input.unit_price;
        sqlx::query("INSERT INTO orders (id, product_name, variety_name, quantity, unit_price, total_price, customer_name, status) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(&input.product_name).bind(&input.variety_name).bind(input.quantity).bind(input.unit_price).bind(total).bind(&input.customer_name).bind("pending")
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Order {
            id,
            product_name: input.product_name,
            variety_name: input.variety_name,
            quantity: input.quantity,
            unit_price: input.unit_price,
            total_price: total,
            customer_name: input.customer_name,
            status: "pending".into(),
        })
    }
    async fn get(&self, id: Uuid) -> Result<Order> {
        let row: Option<(Uuid, String, String, i32, f64, f64, String, String)> = sqlx::query_as("SELECT id, product_name, variety_name, quantity, unit_price, total_price, customer_name, status FROM orders WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((
                id,
                product_name,
                variety_name,
                quantity,
                unit_price,
                total_price,
                customer_name,
                status,
            )) => Ok(Order {
                id,
                product_name,
                variety_name,
                quantity,
                unit_price,
                total_price,
                customer_name,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Order>> {
        let rows: Vec<(Uuid, String, String, i32, f64, f64, String, String)> = sqlx::query_as("SELECT id, product_name, variety_name, quantity, unit_price, total_price, customer_name, status FROM orders")
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    product_name,
                    variety_name,
                    quantity,
                    unit_price,
                    total_price,
                    customer_name,
                    status,
                )| Order {
                    id,
                    product_name,
                    variety_name,
                    quantity,
                    unit_price,
                    total_price,
                    customer_name,
                    status,
                },
            )
            .collect())
    }
    async fn update_status(&self, id: Uuid, status: String) -> Result<Order> {
        sqlx::query("UPDATE orders SET status = $1 WHERE id = $2")
            .bind(&status)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(id).await
    }
    async fn cancel(&self, id: Uuid) -> Result<Order> {
        let o = self.get(id).await?;
        if o.status != "pending" && o.status != "processing" {
            return Err(ContractError::Invalid("order cannot be cancelled".into()));
        }
        sqlx::query("UPDATE orders SET status = 'cancelled' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(id).await
    }
    async fn refund(&self, id: Uuid) -> Result<Order> {
        let o = self.get(id).await?;
        if o.status != "completed" && o.status != "delivered" {
            return Err(ContractError::Invalid("order cannot be refunded".into()));
        }
        sqlx::query("UPDATE orders SET status = 'refunded' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(id).await
    }
}
