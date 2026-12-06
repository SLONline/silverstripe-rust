//! `SilverStripe\Reports\SiteWideContentReport\Form\GridFieldBasicContentReport` – the GridField of the
//! site-wide content report: its field type (`gridfieldbasiccontentreport` CSS class) and the
//! `updateRowAttributes` extension point (no extension implements it)

use framework::forms::grid_field::grid_field::GridField;

/// The PHP class name of GridFieldBasicContentReport.
pub const CLASS: &str = "SilverStripe\\Reports\\SiteWideContentReport\\Form\\GridFieldBasicContentReport";

/// `GridFieldBasicContentReport`: the GridField of the report.
pub struct GridFieldBasicContentReport;

impl GridFieldBasicContentReport {
    /// a GridField of this class (FormField::Type(): the lower case short class name)
    pub fn apply(gf: &mut GridField) {
        gf.field_type = "gridfieldbasiccontentreport".into();
    }
}
