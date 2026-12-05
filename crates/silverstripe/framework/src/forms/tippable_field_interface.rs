//! `SilverStripe\Forms\TippableFieldInterface` – a field that can show a Tip beside its input.

use super::tip::Tip;

pub trait TippableFieldInterface {
    fn get_tip(&self) -> Option<&Tip>;
    fn set_tip(&mut self, tip: Option<Tip>);
}
