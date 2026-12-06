//! `SilverStripe\Forms\TippableFieldInterface` – a field that can show a Tip beside its input.

use super::tip::Tip;

/// `SilverStripe\Forms\TippableFieldInterface`: a field that can show a `Tip`.
pub trait TippableFieldInterface {
    /// `TippableFieldInterface::getTip()`.
    fn get_tip(&self) -> Option<&Tip>;
    /// `TippableFieldInterface::setTip()`.
    fn set_tip(&mut self, tip: Option<Tip>);
}
