//! `SilverStripe\ORM\Connect\NestedTransactionManager` – nested transactions on a TransactionManager:
//! the outer one is the child's transaction, the inner ones its savepoints (`nesting<n>`). Without
//! savepoints a rolled back inner transaction makes the outer one roll back too.

use super::database_exception::DATABASE_EXCEPTION;
use super::transaction_manager::{truthy, TransactionManager};

/// `SilverStripe\ORM\Connect\NestedTransactionManager`: nested transactions on top of a child TransactionManager.
pub struct NestedTransactionManager<'a> {
    transaction_nesting: i64,
    child: Box<dyn TransactionManager + 'a>,
    must_rollback: bool,
}

impl<'a> NestedTransactionManager<'a> {
    /// new NestedTransactionManager($child)
    pub fn new(child: Box<dyn TransactionManager + 'a>) -> Self {
        NestedTransactionManager { transaction_nesting: 0, child, must_rollback: false }
    }
}

impl TransactionManager for NestedTransactionManager<'_> {
    fn transaction_start(&mut self, transaction_mode: Option<&str>, session_characteristics: Option<&str>) -> Result<Option<bool>, String> {
        if self.transaction_nesting <= 0 {
            self.transaction_nesting = 1;
            self.child.transaction_start(transaction_mode, session_characteristics)?;
        } else {
            if self.child.supports_savepoints() {
                self.child.transaction_savepoint(&format!("nesting{}", self.transaction_nesting))?;
            }
            self.transaction_nesting += 1;
        }
        Ok(None)
    }

    fn transaction_end(&mut self, chain: bool) -> Result<Option<bool>, String> {
        if self.must_rollback {
            return Err(format!("{DATABASE_EXCEPTION}: Child transaction was rolled back, so parent can't be committed"));
        }
        if self.transaction_nesting < 1 {
            return Err(format!("{DATABASE_EXCEPTION}: Not within a transaction, so can't commit"));
        }
        self.transaction_nesting -= 1;
        if self.transaction_nesting == 0 {
            self.child.transaction_end(false)?;
        }
        if chain {
            return self.transaction_start(None, None);
        }
        Ok(None)
    }

    fn transaction_rollback(&mut self, savepoint: Option<&str>) -> Result<Option<bool>, String> {
        if self.transaction_nesting < 1 {
            return Err(format!("{DATABASE_EXCEPTION}: Not within a transaction, so can't roll back"));
        }
        if let Some(savepoint) = truthy(savepoint) {
            return self.child.transaction_rollback(Some(savepoint));
        }
        self.transaction_nesting -= 1;
        if self.transaction_nesting == 0 {
            self.child.transaction_rollback(None)?;
            self.must_rollback = false;
        } else if self.child.supports_savepoints() {
            self.child.transaction_rollback(Some(&format!("nesting{}", self.transaction_nesting)))?;
            self.must_rollback = false;
        } else {
            // Without savepoints, parent transactions must roll back if a child one has
            self.must_rollback = true;
        }
        Ok(None)
    }

    fn transaction_depth(&self) -> i64 {
        self.transaction_nesting
    }

    fn transaction_savepoint(&mut self, savepoint: &str) -> Result<Option<bool>, String> {
        self.child.transaction_savepoint(savepoint)
    }

    fn supports_savepoints(&self) -> bool {
        self.child.supports_savepoints()
    }
}

#[cfg(test)]
mod tests {
    use super::super::my_sql_transaction_manager::tests::Log;
    use super::super::my_sql_transaction_manager::MySQLTransactionManager;
    use super::*;

    /// a child without savepoints
    struct NoSavepoints(Vec<String>);

    impl TransactionManager for NoSavepoints {
        fn transaction_start(&mut self, _: Option<&str>, _: Option<&str>) -> Result<Option<bool>, String> {
            self.0.push("start".into());
            Ok(Some(true))
        }
        fn transaction_end(&mut self, _: bool) -> Result<Option<bool>, String> {
            self.0.push("end".into());
            Ok(Some(true))
        }
        fn transaction_rollback(&mut self, s: Option<&str>) -> Result<Option<bool>, String> {
            self.0.push(format!("rollback {s:?}"));
            Ok(Some(true))
        }
        fn transaction_savepoint(&mut self, s: &str) -> Result<Option<bool>, String> {
            self.0.push(format!("savepoint {s}"));
            Ok(None)
        }
        fn transaction_depth(&self) -> i64 {
            0
        }
        fn supports_savepoints(&self) -> bool {
            false
        }
    }

    #[test]
    fn nesting() {
        let log = std::rc::Rc::new(Log::default());
        {
            let mut m = NestedTransactionManager::new(Box::new(MySQLTransactionManager::new(log.clone())));
            assert!(m.transaction_end(false).unwrap_err().ends_with("Not within a transaction, so can't commit"));
            m.transaction_start(None, None).unwrap();
            m.transaction_start(None, None).unwrap();
            m.transaction_start(None, None).unwrap();
            assert_eq!(m.transaction_depth(), 3);
            m.transaction_rollback(None).unwrap();
            m.transaction_end(true).unwrap();
            assert_eq!(m.transaction_depth(), 2);
            m.transaction_rollback(Some("x")).unwrap();
            m.transaction_end(false).unwrap();
            m.transaction_end(false).unwrap();
            assert_eq!(m.transaction_depth(), 0);
            assert!(m.transaction_rollback(None).unwrap_err().ends_with("Not within a transaction, so can't roll back"));
        }
        assert_eq!(
            *log.0.borrow(),
            ["START TRANSACTION", "SAVEPOINT nesting1", "SAVEPOINT nesting2", "ROLLBACK TO SAVEPOINT nesting2", "SAVEPOINT nesting1", "ROLLBACK TO SAVEPOINT x", "COMMIT"]
        );

        let mut m = NestedTransactionManager::new(Box::new(NoSavepoints(vec![])));
        m.transaction_start(None, None).unwrap();
        m.transaction_start(None, None).unwrap();
        m.transaction_rollback(None).unwrap();
        assert!(m.transaction_end(false).unwrap_err().ends_with("Child transaction was rolled back, so parent can't be committed"));
        m.transaction_rollback(None).unwrap();
        m.transaction_start(None, None).unwrap();
        m.transaction_end(false).unwrap();
    }
}
