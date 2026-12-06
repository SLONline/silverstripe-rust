//! `SilverStripe\TemplateEngine\TemplateParser` (interface)

use crate::exception::SSTemplateParseException;
use crate::ss_template_parser::Node;

/// Compiles template source. PHP returns generated PHP code; here it is the parsed node tree
/// the ScopeManager renders.
pub trait TemplateParser {
    /// TemplateParser::compileString(): parses the template source into its node tree.
    fn compile_string(&self, string: &str, template_name: &str) -> Result<Vec<Node>, SSTemplateParseException>;
}
