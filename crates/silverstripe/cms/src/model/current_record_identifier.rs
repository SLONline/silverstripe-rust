//! `SilverStripe\CMS\Model\CurrentRecordIdentifier` – a controller that knows the record it edits
//! (CMSMain implements it for the page tree's current marking).

use std::rc::Rc;

use admin::left_and_main::LeftAndMain;

/// `SilverStripe\CMS\Model\CurrentRecordIdentifier`
pub trait CurrentRecordIdentifier {
    /// currentRecordID()
    fn current_record_id(&self) -> Option<i64>;
    /// isCurrentRecord(): `$record->ID == $this->currentRecordID()`
    fn is_current_record(&self, id: i64) -> bool {
        self.current_record_id().unwrap_or(0) == id
    }
}

/// CMSMain implements CurrentRecordIdentifier
impl CurrentRecordIdentifier for Rc<LeftAndMain> {
    fn current_record_id(&self) -> Option<i64> {
        LeftAndMain::current_record_id(self)
    }
}
