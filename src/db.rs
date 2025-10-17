use crate::models::{ReceiptStatus, Request, RequestStatus};
use anyhow::Result;
use sqlx::{Row, SqlitePool};

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let pool = SqlitePool::connect(database_url).await?;
        Ok(Self { pool })
    }

    pub async fn init(&self) -> Result<()> {
        // Create tables if they do not exist
        let schema = r#"
        CREATE TABLE IF NOT EXISTS requests (
          id INTEGER PRIMARY KEY,
          user_id INTEGER NOT NULL,
          amount REAL NOT NULL,
          btc_address TEXT NOT NULL,
          status TEXT NOT NULL,
          created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
          updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TRIGGER IF NOT EXISTS trg_requests_updated_at
        AFTER UPDATE ON requests
        BEGIN
            UPDATE requests SET updated_at = CURRENT_TIMESTAMP WHERE id = NEW.id;
        END;

        CREATE TABLE IF NOT EXISTS receipts (
          id INTEGER PRIMARY KEY,
          request_id INTEGER NOT NULL,
          file_path TEXT,
          status TEXT NOT NULL,
          comment TEXT,
          FOREIGN KEY(request_id) REFERENCES requests(id)
        );
        "#;
        sqlx::query(schema).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn create_request(&self, user_id: i64, amount_btc: f64, btc_address: &str) -> Result<i64> {
        let res = sqlx::query(
            "INSERT INTO requests (user_id, amount, btc_address, status) VALUES (?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(amount_btc)
        .bind(btc_address)
        .bind(RequestStatus::Pending.as_str())
        .execute(&self.pool)
        .await?;
        Ok(res.last_insert_rowid())
    }

    pub async fn get_request(&self, request_id: i64) -> Result<Option<Request>> {
        let row = sqlx::query("SELECT id, user_id, amount, btc_address, status, created_at, updated_at FROM requests WHERE id = ?")
            .bind(request_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(row_to_request))
    }

    pub async fn update_request_status(&self, request_id: i64, status: RequestStatus) -> Result<()> {
        sqlx::query("UPDATE requests SET status = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(request_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn list_active_for_polling(&self) -> Result<Vec<Request>> {
        // Approved or Paid within last 24h
        let rows = sqlx::query(
            r#"SELECT id, user_id, amount, btc_address, status, created_at, updated_at
               FROM requests
               WHERE status IN ('approved','paid')
                 AND created_at >= datetime('now', '-24 hours')
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(row_to_request).collect())
    }

    pub async fn timeout_old_requests(&self, hours: i64) -> Result<Vec<Request>> {
        // Mark pending/approved older than hours as rejected
        let rows = sqlx::query(
            r#"SELECT id, user_id, amount, btc_address, status, created_at, updated_at
               FROM requests
               WHERE status IN ('pending','approved')
                 AND created_at <= datetime('now', ?)
            "#,
        )
        .bind(format!("-{} hours", hours))
        .fetch_all(&self.pool)
        .await?;
        let mut timed_out = Vec::new();
        for row in rows {
            let req = row_to_request(row);
            sqlx::query("UPDATE requests SET status = 'rejected' WHERE id = ?")
                .bind(req.id)
                .execute(&self.pool)
                .await?;
            timed_out.push(req);
        }
        Ok(timed_out)
    }

    pub async fn create_receipt(&self, request_id: i64, file_path: &str) -> Result<i64> {
        let res = sqlx::query(
            "INSERT INTO receipts (request_id, file_path, status) VALUES (?, ?, ?)",
        )
        .bind(request_id)
        .bind(file_path)
        .bind(ReceiptStatus::Uploaded.as_str())
        .execute(&self.pool)
        .await?;
        Ok(res.last_insert_rowid())
    }

    pub async fn update_receipt_status(&self, receipt_id: i64, status: ReceiptStatus, comment: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE receipts SET status = ?, comment = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(comment)
            .bind(receipt_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

fn row_to_request(row: sqlx::sqlite::SqliteRow) -> Request {
    let status_str: String = row.get("status");
    Request {
        id: row.get("id"),
        user_id: row.get("user_id"),
        amount_btc: row.get("amount"),
        btc_address: row.get("btc_address"),
        status: RequestStatus::from_str(&status_str).unwrap_or(RequestStatus::Pending),
        created_at: row.try_get("created_at").ok(),
        updated_at: row.try_get("updated_at").ok(),
    }
}
