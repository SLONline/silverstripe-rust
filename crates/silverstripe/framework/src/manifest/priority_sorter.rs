//! `SilverStripe\Core\Manifest\PrioritySorter` – sorts named items by a priority list, where
//! `...rest` stands for the items the list doesn't name and variables (`$project`) are resolved.

/// `PrioritySorter`: orders named items by a priority list.
pub struct PrioritySorter<T> {
    rest_key: Option<String>,
    variables: Vec<(String, String)>,
    items: Vec<(String, T)>,
    priorities: Vec<String>,
    names: Vec<String>,
}

impl<T: Clone> PrioritySorter<T> {
    /// __construct($items, $priorities)
    pub fn new(items: Vec<(String, T)>, priorities: Vec<String>) -> PrioritySorter<T> {
        let names = items.iter().map(|(n, _)| n.clone()).collect();
        PrioritySorter { rest_key: Some("...rest".into()), variables: vec![], items, priorities, names }
    }

    /// getSortedList()
    pub fn get_sorted_list(&mut self) -> Vec<(String, T)> {
        self.add_variables();
        let unspecified: Vec<String> = self.names.iter().filter(|n| !self.priorities.contains(n)).cloned().collect();
        if !unspecified.is_empty() {
            self.include_rest(unspecified);
        }
        let mut sorted: Vec<(String, T)> = vec![];
        for name in &self.priorities {
            if let Some((_, item)) = self.items.iter().find(|(n, _)| n == name) {
                // `$sortedList[$itemName] = …` keeps the first position of a repeated name
                match sorted.iter_mut().find(|(n, _)| n == name) {
                    Some(e) => e.1 = item.clone(),
                    None => sorted.push((name.clone(), item.clone())),
                }
            }
        }
        sorted
    }

    /// setPriorities()
    pub fn set_priorities(&mut self, priorities: Vec<String>) -> &mut Self {
        self.priorities = priorities;
        self
    }

    /// setVariable()
    pub fn set_variable(&mut self, name: &str, value: &str) -> &mut Self {
        match self.variables.iter_mut().find(|(n, _)| n == name) {
            Some(e) => e.1 = value.to_string(),
            None => self.variables.push((name.to_string(), value.to_string())),
        }
        self
    }

    /// setRestKey()
    pub fn set_rest_key(&mut self, key: Option<&str>) -> &mut Self {
        self.rest_key = key.map(str::to_string);
        self
    }

    /// addVariables(): the variables' values are taken out of the names, the priorities resolved
    fn add_variables(&mut self) {
        let values: Vec<&String> = self.variables.iter().map(|(_, v)| v).collect();
        self.names.retain(|n| !values.contains(&n));
        let resolved: Vec<String> = self.priorities.iter().map(|n| self.resolve_value(n)).collect();
        self.priorities = resolved;
    }

    /// includeRest(): the unspecified names replace `...rest`, or are appended
    fn include_rest(&mut self, list: Vec<String>) {
        let index = self.rest_key.as_ref().and_then(|k| self.priorities.iter().position(|p| p == k));
        match index {
            Some(i) => {
                self.priorities.splice(i..=i, list);
            }
            None => self.priorities.extend(list),
        }
    }

    fn resolve_value(&self, name: &str) -> String {
        self.variables.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()).unwrap_or_else(|| name.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_and_variables() {
        let items = vec![("a".to_string(), 1), ("app".to_string(), 2), ("b".to_string(), 3)];
        let mut s = PrioritySorter::new(items, vec!["$project".into(), "b".into(), "...rest".into()]);
        s.set_variable("$project", "app");
        let names: Vec<String> = s.get_sorted_list().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, vec!["app", "b", "a"]);
    }
}
