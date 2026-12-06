//! `SilverStripe\ORM\Connect\TransactionManager` – starts, ends and rolls back transactions, with
//! savepoints. The PHP return values (true, or nothing) are `Some(bool)` / `None`; exceptions are Err.

/// `SilverStripe\ORM\Connect\TransactionManager`: the transaction interface.
pub trait TransactionManager {
    /// transactionStart($transactionMode, $sessionCharacteristics)
    fn transaction_start(&mut self, transaction_mode: Option<&str>, session_characteristics: Option<&str>) -> Result<Option<bool>, String>;

    /// transactionEnd($chain)
    fn transaction_end(&mut self, chain: bool) -> Result<Option<bool>, String>;

    /// transactionRollback($savepoint)
    fn transaction_rollback(&mut self, savepoint: Option<&str>) -> Result<Option<bool>, String>;

    /// transactionSavepoint($savepoint)
    fn transaction_savepoint(&mut self, savepoint: &str) -> Result<Option<bool>, String>;

    /// transactionDepth()
    fn transaction_depth(&self) -> i64;

    /// supportsSavepoints()
    fn supports_savepoints(&self) -> bool;
}

/// a truthy string argument (`if ($savepoint)`): not empty and not "0"
pub(crate) fn truthy(s: Option<&str>) -> Option<&str> {
    s.filter(|s| !s.is_empty() && *s != "0")
}
