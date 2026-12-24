//! Cycles in the named-type reference graph, found with Tarjan's strongly connected components.

use std::collections::{BTreeMap, BTreeSet};

/// Each strongly connected component that contains a cycle, with its members sorted.
///
/// `references` maps every named type to the names it refers to directly; names that are not
/// keys are undefined types, which cannot take part in a cycle.
pub(super) fn cycles<'a>(references: &BTreeMap<&'a str, BTreeSet<&'a str>>) -> Vec<Vec<&'a str>> {
    let mut search = Search {
        references,
        next_index: 0,
        indices: BTreeMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        cycles: Vec::new(),
    };
    for &name in references.keys() {
        if !search.indices.contains_key(name) {
            search.connect(name);
        }
    }
    search.cycles
}

struct Search<'g, 'a> {
    references: &'g BTreeMap<&'a str, BTreeSet<&'a str>>,
    next_index: usize,
    /// The order in which each visited name was first reached.
    indices: BTreeMap<&'a str, usize>,
    stack: Vec<&'a str>,
    on_stack: BTreeSet<&'a str>,
    cycles: Vec<Vec<&'a str>>,
}

impl<'a> Search<'_, 'a> {
    /// Visits `name` and everything reachable from it, returning its low link: the smallest index
    /// reachable from it through names still on the stack.
    fn connect(&mut self, name: &'a str) -> usize {
        let index = self.next_index;
        self.next_index += 1;
        self.indices.insert(name, index);
        self.stack.push(name);
        self.on_stack.insert(name);
        let mut low_link = index;
        let references = self.references;
        let targets = references.get(name).into_iter().flatten().copied();
        for target in targets.filter(|target| references.contains_key(target)) {
            match self.indices.get(target) {
                None => low_link = low_link.min(self.connect(target)),
                Some(&target_index) if self.on_stack.contains(target) => {
                    low_link = low_link.min(target_index);
                }
                Some(_) => {}
            }
        }
        if low_link == index {
            self.pop_component(name);
        }
        low_link
    }

    /// Pops the component rooted at `root`, keeping it when it is a cycle: more than one name, or
    /// one name that refers to itself.
    fn pop_component(&mut self, root: &'a str) {
        let mut component = Vec::new();
        while let Some(member) = self.stack.pop() {
            self.on_stack.remove(member);
            component.push(member);
            if member == root {
                break;
            }
        }
        let refers_to_itself =
            self.references.get(root).is_some_and(|targets| targets.contains(root));
        if component.len() > 1 || refers_to_itself {
            component.sort_unstable();
            self.cycles.push(component);
        }
    }
}
