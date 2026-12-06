//! `SilverStripe\Forms\MoneyField` – a field for DBMoney: an amount (NumericField, scale 2) and a currency
//! (a HiddenField for one allowed currency, a DropdownField for more, else a TextField), named
//! `<name>[Amount]` and `<name>[Currency]`; the value is DBMoney::getValue() ("amount CUR").

use std::rc::Weak;

use super::dropdown_field::DropdownField;
use super::form::Form;
use super::form_field::{self, FieldRc, FormField, FormFieldTrait};
use super::hidden_field::HiddenField;
use super::numeric_field::NumericField;
use super::text_field::TextField;
use crate::forms::validation::ValidationResult;
use crate::php_serialize::{Key, PhpValue};
use crate::view::i18n::Translator;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\MoneyField`.
pub const MONEY_FIELD: &str = "SilverStripe\\Forms\\MoneyField";
const ANCESTRY: &[&str] = &[MONEY_FIELD, form_field::FORM_FIELD];

/// `MoneyField`: a field for DBMoney: an amount (NumericField, scale 2) and a currency (a HiddenField for one allowed
/// currency, a DropdownField for more, else a TextField), named `<name>[Amount]` and `<name>[Currency]`; the value is
/// DBMoney::getValue() ("amount CUR").
pub struct MoneyField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$allowedCurrencies` (code => title)
    pub allowed_currencies: PhpValue,
    /// `$fieldAmount`: the `<name>[Amount]` NumericField.
    pub field_amount: FieldRc,
    /// `$fieldCurrency`: the `<name>[Currency]` field (hidden, dropdown or text field, depending on the allowed
    /// currencies).
    pub field_currency: FieldRc,
    /// `_t('...FIELDLABELCURRENCY', 'Currency')`, resolved at construction for buildCurrencyField()
    currency_label: String,
    /// i18n::get_locale() (the locale of the amount field without its own)
    current_locale: String,
}

/// MoneyField::__clone(): the child fields are cloned too
impl Clone for MoneyField {
    fn clone(&self) -> Self {
        MoneyField {
            form_field: self.form_field.clone(),
            allowed_currencies: self.allowed_currencies.clone(),
            field_amount: self.field_amount.borrow().clone_field(),
            field_currency: self.field_currency.borrow().clone_field(),
            currency_label: self.currency_label.clone(),
            current_locale: self.current_locale.clone(),
        }
    }
}

impl MoneyField {
    /// MoneyField::__construct($name, $title = null, $value = "")
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue, t: &Translator) -> MoneyField {
        // buildAmountField()
        let mut amount = NumericField::new(
            &format!("{name}[Amount]"),
            Some(PhpValue::Str(t.t(&format!("{MONEY_FIELD}.FIELDLABELAMOUNT"), "Amount", &[]))),
            PhpValue::Null,
            None,
        );
        amount.scale = Some(2);
        let currency_label = t.t(&format!("{MONEY_FIELD}.FIELDLABELCURRENCY"), "Currency", &[]);
        let mut form_field = FormField::new(name, title);
        form_field.schema_data_type = Some("MoneyField".into());
        let mut f = MoneyField {
            form_field,
            allowed_currencies: PhpValue::arr(),
            field_amount: form_field::rc(amount),
            field_currency: form_field::rc(TextField::new(&format!("{name}[Currency]"), None, PhpValue::Null, None)),
            currency_label,
            current_locale: t.locale.clone(),
        };
        f.field_currency = f.build_currency_field(false, None);
        // FormField::__construct(): setValue($value)
        f.set_value(value);
        f
    }

    /// MoneyField::buildCurrencyField($forceTextField = false)
    fn build_currency_field(&mut self, force_text_field: bool, current: Option<&FieldRc>) -> FieldRc {
        let name = self.get_name();
        let mut field: Option<FieldRc> = None;
        let mut currency_value = current.map(|c| c.borrow().data_value()).unwrap_or(PhpValue::Null);
        if !force_text_field {
            let allowed = self.allowed_currencies.entries();
            if allowed.len() == 1 {
                // Hidden field for single currency
                field = Some(form_field::rc(HiddenField::new(&format!("{name}[Currency]"), None, PhpValue::Null)));
                currency_value = allowed[0].0.to_value();
            } else if !allowed.is_empty() {
                // Dropdown field for multiple currencies
                field = Some(form_field::rc(DropdownField::new(
                    &format!("{name}[Currency]"),
                    Some(PhpValue::str(self.currency_label.as_str())),
                    self.allowed_currencies.clone(),
                    PhpValue::Null,
                )));
            }
        }
        let field = field.unwrap_or_else(|| {
            // Free-text entry for currency value
            form_field::rc(TextField::new(&format!("{name}[Currency]"), Some(PhpValue::str(self.currency_label.as_str())), PhpValue::Null, None))
        });
        {
            let mut f = field.borrow_mut();
            f.set_readonly(self.is_readonly());
            f.set_disabled(self.is_disabled());
            if currency_value.truthy() {
                f.set_value(currency_value);
            }
            // the field is created without a form (setForm() of MoneyField passes it to the children)
        }
        self.field_currency = field.clone();
        field
    }

    /// MoneyField::getCurrencyField()
    pub fn get_currency_field(&self) -> FieldRc {
        self.field_currency.clone()
    }

    /// MoneyField::getAmountField()
    pub fn get_amount_field(&self) -> FieldRc {
        self.field_amount.clone()
    }

    /// MoneyField::getAllowedCurrencies()
    pub fn get_allowed_currencies(&self) -> PhpValue {
        self.allowed_currencies.clone()
    }

    /// MoneyField::setAllowedCurrencies($currencies)
    pub fn set_allowed_currencies(&mut self, currencies: PhpValue) {
        let currencies = if !currencies.truthy() {
            PhpValue::arr()
        } else if let PhpValue::Str(s) = &currencies {
            let mut a = PhpValue::arr();
            a.set(s, currencies.clone());
            a
        } else if !is_associative(&currencies) {
            // array_combine($currencies, $currencies)
            let mut out = PhpValue::arr();
            for (_, v) in currencies.entries() {
                out.set(&v.to_php_string(), v.clone());
            }
            out
        } else {
            currencies
        };
        self.allowed_currencies = currencies;
        // Rebuild currency field
        let current = self.field_currency.clone();
        self.build_currency_field(false, Some(&current));
    }

    /// MoneyField::setLocale($locale)
    pub fn set_locale(&mut self, locale: &str) {
        if let Some(n) = self.field_amount.borrow_mut().downcast_mut::<NumericField>() {
            n.locale = Some(locale.to_string());
        }
    }

    /// MoneyField::getLocale(): NumericField::getLocale()
    pub fn get_locale(&self) -> String {
        let f = self.field_amount.borrow();
        f.downcast_ref::<NumericField>().and_then(|n| n.locale.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| self.current_locale.clone())
    }

    /// MoneyField::getDBMoney()->getValue(): `amount` or `amount currency` of the child data values
    /// (DBComposite::setValue() stores them as they are)
    fn get_db_money_value(&self) -> PhpValue {
        let currency = self.field_currency.borrow().data_value();
        let amount = self.field_amount.borrow().data_value();
        // Ensure $amount is stringable (isset() of setValue() skips null)
        if amount.is_null() || amount.is_array() {
            return PhpValue::Null;
        }
        let amount = match amount {
            PhpValue::Bool(false) => PhpValue::str(""),
            a => a,
        };
        if !currency.truthy() {
            return amount;
        }
        PhpValue::Str(format!("{} {}", amount.to_php_string(), currency.to_php_string()))
    }
}

/// ArrayLib::is_associative(): the keys are not 0..n
fn is_associative(array: &PhpValue) -> bool {
    array.entries().iter().enumerate().any(|(i, (k, _))| *k != Key::Int(i as i64))
}

/// `in_array($needle, $haystack)` (loose comparison)
fn in_array(needle: &PhpValue, haystack: &PhpValue) -> bool {
    haystack.entries().iter().any(|(_, v)| v.loose_eq(needle))
}

impl FormFieldTrait for MoneyField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// MoneyField::performReadonlyTransformation(): a readonly clone
    fn perform_readonly_transformation(&self) -> FieldRc {
        let clone = self.clone_field();
        clone.borrow_mut().set_readonly(true);
        clone
    }
    /// MoneyField::setSubmittedValue($value, $data)
    fn set_submitted_value(&mut self, value: PhpValue) {
        if !value.truthy() {
            self.form_field.value = PhpValue::Null;
            self.field_currency.borrow_mut().set_value(PhpValue::Null);
            self.field_amount.borrow_mut().set_value(PhpValue::Null);
            return;
        }
        // Handle submitted array value (PHP throws "Value is not submitted array")
        if !value.is_array() {
            return;
        }
        // Update each field
        let currency = value.get("Currency").cloned().unwrap_or(PhpValue::Null);
        let amount = value.get("Amount").cloned().unwrap_or(PhpValue::Null);
        self.field_currency.borrow_mut().set_submitted_value_with_data(currency, &value);
        self.field_amount.borrow_mut().set_submitted_value_with_data(amount, &value);
        // Get data value
        self.form_field.value = self.data_value();
    }
    fn set_submitted_value_with_data(&mut self, value: PhpValue, _data: &PhpValue) {
        self.set_submitted_value(value)
    }
    /// MoneyField::setValue($value, $data)
    fn set_value(&mut self, value: PhpValue) {
        if !value.truthy() {
            self.form_field.value = PhpValue::Null;
            self.field_currency.borrow_mut().set_value(PhpValue::Null);
            self.field_amount.borrow_mut().set_value(PhpValue::Null);
            return;
        }
        // Convert string to array, e.g. `44.00 NZD`
        let value = match &value {
            PhpValue::Str(s) => {
                static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
                let re = RE.get_or_init(|| regex::Regex::new(r"(?i)^(?<amount>[\d\.]+)( (?<currency>\w{3}))?$").unwrap());
                match re.captures(s) {
                    Some(c) => {
                        let currency = c.name("currency").map_or(PhpValue::Null, |m| PhpValue::Str(m.as_str().to_uppercase()));
                        let amount = PhpValue::Float(crate::view::field_type::to_float(&c["amount"]));
                        let mut a = PhpValue::arr();
                        a.set("Currency", currency);
                        a.set("Amount", amount);
                        a
                    }
                    // PHP throws "Invalid currency format"
                    None => return,
                }
            }
            v if v.is_array() => v.clone(),
            // PHP throws "Invalid currency format"
            _ => return,
        };
        // Check that currency is allowed, if not, swap out currency field for a text field so
        // that user can alter the value as it will fail validation
        let currency = value.get("Currency").cloned().unwrap_or(PhpValue::Null);
        if currency.truthy() && !self.allowed_currencies.entries().is_empty() && !in_array(&currency, &self.allowed_currencies) {
            let current = self.field_currency.clone();
            self.build_currency_field(true, Some(&current));
        }
        // Save value
        let amount = value.get("Amount").cloned().unwrap_or(PhpValue::Null);
        self.field_currency.borrow_mut().set_value_with_data(currency, &value);
        self.field_amount.borrow_mut().set_value_with_data(amount, &value);
        self.form_field.value = self.data_value();
    }
    /// MoneyField::getFormattedValue(): localised money (DBMoney::Nice(); setAmount() casts to float)
    fn get_formatted_value(&self) -> PhpValue {
        let currency = self.field_currency.borrow().data_value();
        let amount = self.field_amount.borrow().data_value();
        let amount = (!amount.is_null()).then(|| amount.as_number().unwrap_or(0.0));
        let currency = currency.truthy().then(|| currency.to_php_string());
        PhpValue::Str(crate::view::field_type::db_money::DBMoney::new(amount, currency.as_deref()).nice_in(&self.get_locale()))
    }
    /// MoneyField::dataValue(): non-localised money
    fn data_value(&self) -> PhpValue {
        self.get_db_money_value()
    }
    /// MoneyField::saveInto(): the `<name>Currency` and `<name>Amount` fields of the record (a record has no
    /// `set<name>()` method for a Money field)
    fn save_into(&self, _ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        let name = self.get_name();
        record.set_field(&format!("{name}Currency"), self.field_currency.borrow().data_value());
        record.set_field(&format!("{name}Amount"), self.field_amount.borrow().data_value());
        Ok(())
    }
    /// MoneyField::setReadonly()
    fn set_readonly(&mut self, readonly: bool) {
        self.form_field.readonly = readonly;
        self.field_amount.borrow_mut().set_readonly(readonly);
        self.field_currency.borrow_mut().set_readonly(readonly);
    }
    /// MoneyField::setDisabled()
    fn set_disabled(&mut self, disabled: bool) {
        self.form_field.disabled = disabled;
        self.field_amount.borrow_mut().set_disabled(disabled);
        self.field_currency.borrow_mut().set_disabled(disabled);
    }
    /// MoneyField::setForm()
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        self.field_currency.borrow_mut().set_form(form.clone());
        self.field_amount.borrow_mut().set_form(form.clone());
        self.form_field.form = form;
    }
    /// MoneyField::validate(): the field validators, then (updateValidate) the allowed currency check
    fn validate(&self, t: &Translator) -> ValidationResult {
        let mut result = form_field::validate(self, t);
        let currencies = &self.allowed_currencies;
        let currency = self.field_currency.borrow().data_value();
        if currency.truthy() && !currencies.entries().is_empty() && !in_array(&currency, currencies) {
            let list: Vec<String> = currencies.entries().iter().map(|(_, v)| v.to_php_string()).collect();
            let m = t.t(
                &format!("{MONEY_FIELD}.INVALID_CURRENCY_2"),
                "Currency {currency} is not in the list of allowed currencies. Allowed currencies are: {currencies}.",
                &[("currency", currency.to_php_string()), ("currencies", list.join(", "))],
            );
            result.add_field_error(&self.get_name(), &m, "error");
        }
        result
    }
    /// CompositeFieldValidator's value: the amount and currency fields
    fn get_children_for_validation(&self) -> Vec<FieldRc> {
        vec![self.field_amount.clone(), self.field_currency.clone()]
    }
    /// `$CurrencyField` / `$AmountField` of the MoneyField template
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "currencyfield" => Some(form_field::field_value(&self.field_currency)),
            "amountfield" => Some(form_field::field_value(&self.field_amount)),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}
