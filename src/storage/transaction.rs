/// transaction.rs — 事务管理（简化版）
///
/// 对应 C++ quack_transaction.cpp
/// 远程事务通过发送 BEGIN/COMMIT/ROLLBACK SQL 实现
use std::sync::Arc;
use crate::client::QuackClientConnection;
use crate::message;

pub enum TransactionState {
    NotStarted,
    Started,
    Finished,
}

pub struct QuackTransaction {
    pub state: TransactionState,
    pub client_conn: Arc<QuackClientConnection>,
}

impl QuackTransaction {
    pub fn new(client_conn: Arc<QuackClientConnection>) -> Self {
        Self {
            state: TransactionState::NotStarted,
            client_conn,
        }
    }

    /// 懒启动：第一次查询时发送 BEGIN TRANSACTION
    pub fn force_start(&mut self) -> Result<(), String> {
        if matches!(self.state, TransactionState::NotStarted) {
            self.state = TransactionState::Started;
            self.query("BEGIN TRANSACTION")?;
        }
        Ok(())
    }

    pub fn commit(&mut self) -> Result<(), String> {
        if matches!(self.state, TransactionState::Started) {
            self.state = TransactionState::Finished;
            self.query("COMMIT")?;
        }
        Ok(())
    }

    pub fn rollback(&mut self) -> Result<(), String> {
        if matches!(self.state, TransactionState::Started) {
            self.state = TransactionState::Finished;
            self.query("ROLLBACK")?;
        }
        Ok(())
    }

    pub fn query(&self, sql: &str) -> Result<(), String> {
        let req = message::make_prepare_request(&self.client_conn.connection_id, sql);
        self.client_conn.request(&req)?;
        Ok(())
    }
}
