//! `SilverStripe\ORM\Connect\MySQLTransactionManager` – one MySQL transaction at a time (START
//! TRANSACTION / COMMIT / ROLLBACK, savepoints); nesting is NestedTransactionManager's.

use super::database_exception::DATABASE_EXCEPTION;
use super::transaction_manager::{truthy, TransactionManager};

/// `$dbConn->query($sql)`: the database the manager runs its statements on
pub trait QueryRunner {
    /// Runs a statement; Err with the error.
    fn query(&self, sql: &str) -> Result<(), String>;
}

impl QueryRunner for crate::orm::DataStore {
    fn query(&self, sql: &str) -> Result<(), String> {
        crate::orm::DataStore::query(self, sql).map(|_| ())
    }
}

/// `SilverStripe\ORM\Connect\MySQLTransactionManager`: one transaction at a time on a connection.
pub struct MySQLTransactionManager<'a> {
    db_conn: std::rc::Rc<dyn QueryRunner + 'a>,
    in_transaction: bool,
}

impl<'a> MySQLTransactionManager<'a> {
    /// new MySQLTransactionManager($dbConn)
    pub fn new(db_conn: std::rc::Rc<dyn QueryRunner + 'a>) -> Self {
        MySQLTransactionManager { db_conn, in_transaction: false }
    }
}

impl TransactionManager for MySQLTransactionManager<'_> {
    fn transaction_start(&mut self, transaction_mode: Option<&str>, session_characteristics: Option<&str>) -> Result<Option<bool>, String> {
        if self.in_transaction {
            return Err(format!("{DATABASE_EXCEPTION}: Already in transaction, can't start another. Consider decorating with NestedTransactionManager."));
        }
        // This sets the isolation level for the NEXT transaction, not the current one.
        if let Some(mode) = truthy(transaction_mode) {
            self.db_conn.query(&format!("SET TRANSACTION {mode}"))?;
        }
        self.db_conn.query("START TRANSACTION")?;
        if let Some(c) = truthy(session_characteristics) {
            self.db_conn.query(&format!("SET SESSION TRANSACTION {c}"))?;
        }
        self.in_transaction = true;
        Ok(Some(true))
    }

    fn transaction_end(&mut self, chain: bool) -> Result<Option<bool>, String> {
        if !self.in_transaction {
            return Err(format!("{DATABASE_EXCEPTION}: Not in transaction, can't end."));
        }
        if chain {
            // user_error(…, E_USER_WARNING)
            eprintln!("Warning: transactionEnd() chain argument no longer implemented. Use NestedTransactionManager");
        }
        self.db_conn.query("COMMIT")?;
        self.in_transaction = false;
        Ok(Some(true))
    }

    fn transaction_rollback(&mut self, savepoint: Option<&str>) -> Result<Option<bool>, String> {
        if !self.in_transaction {
            return Err(format!("{DATABASE_EXCEPTION}: Not in transaction, can't roll back."));
        }
        match truthy(savepoint) {
            Some(savepoint) => self.db_conn.query(&format!("ROLLBACK TO SAVEPOINT {savepoint}"))?,
            None => {
                self.db_conn.query("ROLLBACK")?;
                self.in_transaction = false;
            }
        }
        Ok(Some(true))
    }

    fn transaction_savepoint(&mut self, savepoint: &str) -> Result<Option<bool>, String> {
        self.db_conn.query(&format!("SAVEPOINT {savepoint}"))?;
        Ok(None)
    }

    fn transaction_depth(&self) -> i64 {
        self.in_transaction as i64
    }

    fn supports_savepoints(&self) -> bool {
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    /// the statements run, instead of a database
    #[derive(Default)]
    pub(crate) struct Log(pub RefCell<Vec<String>>);

    impl QueryRunner for Log {
        fn query(&self, sql: &str) -> Result<(), String> {
            self.0.borrow_mut().push(sql.to_string());
            Ok(())
        }
    }

    #[test]
    fn statements() {
        let log = std::rc::Rc::new(Log::default());
        let mut m = MySQLTransactionManager::new(log.clone());
        assert_eq!(m.transaction_end(false).unwrap_err(), "SilverStripe\\ORM\\Connect\\DatabaseException: Not in transaction, can't end.");
        assert_eq!(m.transaction_start(Some("ISOLATION LEVEL READ COMMITTED"), Some("READ ONLY")).unwrap(), Some(true));
        assert_eq!(m.transaction_depth(), 1);
        assert!(m.transaction_start(None, None).unwrap_err().contains("Already in transaction"));
        m.transaction_savepoint("a").unwrap();
        m.transaction_rollback(Some("a")).unwrap();
        assert_eq!(m.transaction_depth(), 1);
        m.transaction_rollback(None).unwrap();
        assert_eq!(m.transaction_depth(), 0);
        m.transaction_start(Some("0"), Some("")).unwrap();
        m.transaction_end(false).unwrap();
        assert_eq!(
            *log.0.borrow(),
            [
                "SET TRANSACTION ISOLATION LEVEL READ COMMITTED",
                "START TRANSACTION",
                "SET SESSION TRANSACTION READ ONLY",
                "SAVEPOINT a",
                "ROLLBACK TO SAVEPOINT a",
                "ROLLBACK",
                "START TRANSACTION",
                "COMMIT"
            ]
        );
    }
}
