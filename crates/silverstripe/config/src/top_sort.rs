//! `MJS\TopSort\Implementations\ArraySort` (marcj/topsort): a depth-first topological sort that
//! visits the elements in insertion order and each element's dependencies in their order.

use std::collections::HashMap;

/// `ArraySort`: elements with their dependencies, sorted so dependencies come first.
pub struct ArraySort {
    /// element => dependencies, in insertion order
    elements: Vec<(String, Vec<String>)>,
    index: HashMap<String, usize>,
}

impl ArraySort {
    /// An empty sorter.
    pub fn new() -> ArraySort {
        ArraySort { elements: vec![], index: HashMap::new() }
    }

    /// set($elements)
    pub fn set(&mut self, elements: Vec<(String, Vec<String>)>) {
        for (e, deps) in elements {
            self.add(e, deps);
        }
    }

    /// add($element, $dependencies): an existing element keeps its position
    pub fn add(&mut self, element: String, dependencies: Vec<String>) {
        match self.index.get(&element) {
            Some(&i) => self.elements[i].1 = dependencies,
            None => {
                self.index.insert(element.clone(), self.elements.len());
                self.elements.push((element, dependencies));
            }
        }
    }

    /// sort(): Err with the circular path or the missing dependency
    pub fn sort(&self) -> Result<Vec<String>, String> {
        let mut visited = vec![false; self.elements.len()];
        let mut sorted = vec![];
        for i in 0..self.elements.len() {
            let mut parents = vec![];
            self.visit(i, &mut parents, &mut visited, &mut sorted)?;
        }
        Ok(sorted)
    }

    fn visit(&self, i: usize, parents: &mut Vec<usize>, visited: &mut [bool], sorted: &mut Vec<String>) -> Result<(), String> {
        if parents.contains(&i) {
            let mut nodes: Vec<&str> = parents.iter().map(|p| self.elements[*p].0.as_str()).collect();
            nodes.push(&self.elements[i].0);
            return Err(format!("Circular dependency found: {}", nodes.join("->")));
        }
        if !visited[i] {
            parents.push(i);
            visited[i] = true;
            for dep in &self.elements[i].1 {
                let Some(&d) = self.index.get(dep) else {
                    return Err(format!("Dependency `{dep}` not found, required by `{}`", self.elements[i].0));
                };
                let mut new_parents = parents.clone();
                self.visit(d, &mut new_parents, visited, sorted)?;
            }
            sorted.push(self.elements[i].0.clone());
        }
        Ok(())
    }
}

impl Default for ArraySort {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependencies_first() {
        let mut s = ArraySort::new();
        s.set(vec![("a".into(), vec!["c".into()]), ("b".into(), vec![]), ("c".into(), vec![])]);
        assert_eq!(s.sort().unwrap(), vec!["c", "a", "b"]);
    }
}
