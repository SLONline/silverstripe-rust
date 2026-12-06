//! `SilverStripe\Admin\Navigator\SilverStripeNavigator` – the items of the preview state switcher of a
//! CMSPreviewable record, rendered with `<Controller>_SilverStripeNavigator`.

use std::rc::Rc;

use framework::array_data::ArrayData;
use framework::view::value::Value;
use framework::view::Engine;

use super::silver_stripe_navigator_item::{item_classes, NavigatorContext, NavigatorRecord, SilverStripeNavigatorItem};

/// `SilverStripe\Admin\Navigator\SilverStripeNavigator`: the preview / view mode links of a record.
pub struct SilverStripeNavigator {
    /// The record the links are for.
    pub record: Rc<dyn NavigatorRecord>,
    /// The request context of the items.
    pub ctx: Rc<NavigatorContext>,
}

impl SilverStripeNavigator {
    /// A navigator for the record.
    pub fn new(record: Rc<dyn NavigatorRecord>, ctx: NavigatorContext) -> SilverStripeNavigator {
        SilverStripeNavigator { record, ctx: Rc::new(ctx) }
    }

    /// getItems(): the viewable items of the registered classes by priority
    pub fn get_items(&self) -> Vec<Box<dyn SilverStripeNavigatorItem>> {
        let mut items: Vec<(i64, Box<dyn SilverStripeNavigatorItem>)> = vec![];
        for (_, create) in item_classes() {
            let item = create(self.record.clone(), self.ctx.clone());
            if !item.can_view() {
                continue;
            }
            // This funny little formula ensures that the first item added with the same priority will be left-most.
            let mut priority = item.get_priority() * 100 - 1;
            // Ensure that we can have duplicates with the same (default) priority
            while items.iter().any(|(p, _)| *p == priority) {
                priority += 1;
            }
            items.push((priority, item));
        }
        items.sort_by_key(|(p, _)| *p);
        items.into_iter().map(|(_, i)| i).collect()
    }

    /// the template scope: `$Items` (Link, Title, Name, isActive of each item)
    pub fn value(&self, e: &Engine) -> Value {
        let items: Vec<Value> = self
            .get_items()
            .iter()
            .map(|i| {
                ArrayData::new([
                    ("Link", i.get_link().map(Value::text).unwrap_or(Value::Null)),
                    ("Title", Value::text(i.get_title(e))),
                    ("Name", Value::text(i.get_name())),
                    ("isActive", Value::Bool(i.is_active())),
                ])
                .value()
            })
            .collect();
        ArrayData::new([("Items", Value::List(Rc::new(items)))]).value()
    }
}
