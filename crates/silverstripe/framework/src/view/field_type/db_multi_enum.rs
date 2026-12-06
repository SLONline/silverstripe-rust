//! SilverStripe\ORM\FieldType\DBMultiEnum – comma separated DBEnum values; template methods are
//! DBEnum's (PHP 6.x throws MissingTemplateException for `$MultiEnum` on its own in a template).

/// `DBMultiEnum`: the same as `DBEnum` for templates.
pub type DBMultiEnum = super::DBEnum;
