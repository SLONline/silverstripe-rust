//! `SilverStripe\Forms\Tip` – a tip rendered by the React form schema beside a field (TextField `tip`) or
//! its title (FormField `titleTip`).

use crate::php_serialize::PhpValue;

/// Tip::IMPORTANCE_LEVELS
pub const IMPORTANCE_LEVELS: &[(&str, &str)] = &[("NORMAL", "normal"), ("HIGH", "high")];

/// Tip::DEFAULT_ICON
const DEFAULT_ICON: &str = "lamp";

/// Tip::DEFAULT_IMPORTANCE_LEVEL
const DEFAULT_IMPORTANCE_LEVEL: &str = "normal";

/// `Tip`: a tip rendered by the React form schema beside a field (TextField `tip`) or its title (FormField
/// `titleTip`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    icon: String,
    importance_level: String,
    message: String,
}

impl Tip {
    /// Tip::__construct($message, $importance_level = 'normal', $icon = 'lamp'); an importance level outside
    /// IMPORTANCE_LEVELS is an InvalidArgumentException in PHP
    pub fn new(message: &str, importance_level: Option<&str>, icon: Option<&str>) -> Result<Tip, String> {
        let mut tip = Tip { icon: String::new(), importance_level: String::new(), message: String::new() };
        tip.set_message(message);
        tip.set_icon(icon.unwrap_or(DEFAULT_ICON));
        tip.set_importance_level(importance_level.unwrap_or(DEFAULT_IMPORTANCE_LEVEL))?;
        Ok(tip)
    }

    /// Tip::getTipSchema()
    pub fn get_tip_schema(&self) -> PhpValue {
        PhpValue::assoc(vec![
            ("content", PhpValue::str(self.get_message())),
            ("icon", PhpValue::str(self.get_icon())),
            ("importance", PhpValue::str(self.get_importance_level())),
        ])
    }

    /// `Tip::getImportanceLevel()`.
    pub fn get_importance_level(&self) -> &str {
        &self.importance_level
    }

    /// Tip::setImportanceLevel()
    pub fn set_importance_level(&mut self, importance_level: &str) -> Result<&mut Tip, String> {
        if !IMPORTANCE_LEVELS.iter().any(|(_, v)| *v == importance_level) {
            return Err("Provided importance level must be defined in Tip::IMPORTANCE_LEVELS".into());
        }
        self.importance_level = importance_level.into();
        Ok(self)
    }

    /// `Tip::getIcon()`.
    pub fn get_icon(&self) -> &str {
        &self.icon
    }

    /// `Tip::setIcon()`.
    pub fn set_icon(&mut self, icon: &str) -> &mut Tip {
        self.icon = icon.into();
        self
    }

    /// `Tip::getMessage()`.
    pub fn get_message(&self) -> &str {
        &self.message
    }

    /// `Tip::setMessage()`.
    pub fn set_message(&mut self, message: &str) -> &mut Tip {
        self.message = message.into();
        self
    }
}
