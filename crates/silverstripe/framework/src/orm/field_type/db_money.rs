//! `SilverStripe\ORM\FieldType\DBMoney` – a DBComposite of `Currency` (Varchar(3)) and `Amount`
//! (Decimal(19,4)), formatted with the ICU currency data of the locale (`view::field_type::db_money`).

use super::db_composite::{self, db_composite_forward, DBCompositeBase, DBCompositeTrait, DB_COMPOSITE};
use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::money_field::MoneyField;
use crate::i18n::i18n::I18n;
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBMoney::class
pub const DB_MONEY: &str = "SilverStripe\\ORM\\FieldType\\DBMoney";

/// `SilverStripe\ORM\FieldType\DBMoney`: an amount with its currency.
#[derive(Clone, Debug)]
pub struct DBMoney {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
    /// The DBComposite properties.
    pub composite: DBCompositeBase,
    /// protected ?string $locale
    pub locale: Option<String>,
}

impl DBMoney {
    /// __construct($name = null, $options = []) (DBField's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBMoney {
        let mut f = DBMoney { base: DBFieldBase::new(name), composite: DBCompositeBase::default(), locale: None };
        f.init(options);
        f
    }

    /// the template-side money of the current amount and currency
    fn view_money(&self) -> crate::view::field_type::db_money::DBMoney {
        let amount = self.get_amount();
        let amount = amount.is_numeric().then(|| amount.to_float());
        crate::view::field_type::db_money::DBMoney::new(amount, self.get_currency().as_deref())
    }

    /// Nice(): the amount in the locale's currency format ('' without an amount)
    pub fn nice(&self) -> String {
        if !self.exists() {
            return String::new();
        }
        self.view_money().nice_in(&self.get_locale())
    }

    /// getCurrency()
    pub fn get_currency(&self) -> Option<String> {
        Some(self.get_field("Currency")).filter(|v| !v.is_null()).map(|v| v.to_php_string())
    }

    /// setCurrency($currency, $markChanged = true)
    pub fn set_currency(&mut self, currency: Option<&str>, mark_changed: bool) {
        let v = currency.map(PhpValue::str).unwrap_or(PhpValue::Null);
        self.set_field("Currency", v, mark_changed).expect("Currency is a composite field");
    }

    /// getAmount()
    pub fn get_amount(&self) -> PhpValue {
        self.get_field("Amount")
    }

    /// setAmount($amount, $markChanged = true): a float (null stays null)
    pub fn set_amount(&mut self, amount: PhpValue, mark_changed: bool) {
        // Retain nullability to mark this field as empty
        let amount = if amount.is_null() { amount } else { PhpValue::Float(amount.to_float()) };
        self.set_field("Amount", amount, mark_changed).expect("Amount is a composite field");
    }

    /// hasAmount()
    pub fn has_amount(&self) -> bool {
        let a = self.get_amount();
        !a.is_empty() && a.is_numeric()
    }

    /// setLocale()
    pub fn set_locale(&mut self, locale: &str) {
        self.locale = Some(locale.to_string());
    }

    /// getLocale(): the set locale, else the current one
    pub fn get_locale(&self) -> String {
        self.locale.clone().filter(|l| !l.is_empty() && l != "0").unwrap_or_else(I18n::get_locale)
    }

    /// getSymbol()
    pub fn get_symbol(&self) -> String {
        self.view_money().symbol_in(&self.get_locale())
    }
}

impl DBFieldTrait for DBMoney {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_MONEY
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_MONEY, DB_COMPOSITE, DB_FIELD].contains(&class)
    }
    db_composite_forward!();

    /// getValue(): "amount currency" (the amount alone without a currency; null for a non scalar)
    fn get_value(&self) -> PhpValue {
        let amount = self.get_amount();
        // Ensure $amount is stringable
        if !amount.is_scalar() {
            return PhpValue::Null;
        }
        match self.get_currency().filter(|c| !c.is_empty() && c != "0") {
            None => match amount {
                PhpValue::Str(_) => amount,
                other => PhpValue::Str(other.to_php_string()),
            },
            Some(c) => PhpValue::Str(format!("{} {c}", amount.to_php_string())),
        }
    }

    /// exists(): a numeric amount
    fn exists(&self) -> bool {
        self.get_amount().is_numeric()
    }

    /// scaffoldFormField(): a MoneyField in the field's locale
    fn scaffold_form_field(&self, title: Option<PhpValue>, e: &Engine) -> Option<FieldRc> {
        let mut field = MoneyField::new(&self.get_name(), title, PhpValue::str(""), &e.i18n);
        field.set_locale(&self.get_locale());
        Some(rc(field))
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        let s = PhpValue::Str;
        Some(match method {
            "nice" => s(self.nice()),
            "getcurrency" => self.get_currency().map(PhpValue::Str).unwrap_or(PhpValue::Null),
            "getamount" => self.get_amount(),
            "hasamount" => PhpValue::Bool(self.has_amount()),
            "getlocale" => s(self.get_locale()),
            "getsymbol" => s(self.get_symbol()),
            "setcurrency" | "setamount" | "setlocale" => return None,
            _ => return db_composite::call(self, method, args),
        })
    }
}

impl DBCompositeTrait for DBMoney {
    fn composite(&self) -> &DBCompositeBase {
        &self.composite
    }
    fn composite_mut(&mut self) -> &mut DBCompositeBase {
        &mut self.composite
    }
}
