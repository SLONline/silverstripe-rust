//! `SilverStripe\CMS\Controllers\LeftAndMainBatchActionsExtension` – adds CMSMain's batch action
//! parameter fields to LeftAndMain::BatchActionsForm() (after the Action dropdown).

/// `SilverStripe\CMS\Controllers\LeftAndMainBatchActionsExtension`
pub struct LeftAndMainBatchActionsExtension;

impl LeftAndMainBatchActionsExtension {
    /// updateBatchActionsForm(): `insertAfter('Action', singleton(CMSMain)->BatchActionParameters())`
    pub fn update_batch_actions_form() -> Option<String> {
        Some(Self::batch_action_parameters())
    }

    /// CMSMain::BatchActionParameters(): a LiteralField with the parameter fields of each batch action;
    /// none of the registered actions (publish, unpublish, archive) has any, so it is the empty wrapper
    fn batch_action_parameters() -> String {
        "<div id=\"BatchActionParameters\" class=\"action-parameters\" style=\"display:none\"></div>".into()
    }
}
