use std::fmt;

/// The location of a declaration or shape inside a contract, independent of JSON layout.
///
/// Paths name functions, tables, named types, and modules by backend name rather than array
/// position, so a path stays valid when unrelated declarations change. They render as
/// `functions[events:list].arguments[tripId]`, and the configuration's `[names]` table uses the
/// rendered form as its keys.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub(crate) struct ContractPath {
    components: Vec<Component>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Component {
    /// A fixed member such as `result` or `variants`, rendered as `.name`.
    Member(&'static str),
    /// A backend name such as a field, function path, or table, rendered as `[name]`.
    Key(String),
    /// A position in an ordered list, rendered as `[index]`.
    Index(usize),
}

impl ContractPath {
    /// The document root.
    pub(crate) fn root() -> Self {
        Self::default()
    }

    pub(crate) fn function(path: &str) -> Self {
        Self::root().member("functions").key(path)
    }

    pub(crate) fn table(name: &str) -> Self {
        Self::root().member("tables").key(name)
    }

    pub(crate) fn named_type(name: &str) -> Self {
        Self::root().member("types").key(name)
    }

    /// A module namespace, by slash-separated module path.
    pub(crate) fn module(path: &str) -> Self {
        Self::root().member("modules").key(path)
    }

    pub(crate) fn member(&self, name: &'static str) -> Self {
        self.appending(Component::Member(name))
    }

    pub(crate) fn key(&self, name: &str) -> Self {
        self.appending(Component::Key(name.to_owned()))
    }

    pub(crate) fn index(&self, position: usize) -> Self {
        self.appending(Component::Index(position))
    }

    fn appending(&self, component: Component) -> Self {
        let mut components = self.components.clone();
        components.push(component);
        Self { components }
    }
}

impl fmt::Display for ContractPath {
    /// Renders the path, escaping `\` and `]` inside bracketed names with `\`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, component) in self.components.iter().enumerate() {
            match component {
                Component::Member(name) if position == 0 => formatter.write_str(name)?,
                Component::Member(name) => write!(formatter, ".{name}")?,
                Component::Key(name) => {
                    formatter.write_str("[")?;
                    for character in name.chars() {
                        if matches!(character, '\\' | ']') {
                            formatter.write_str("\\")?;
                        }
                        write!(formatter, "{character}")?;
                    }
                    formatter.write_str("]")?;
                }
                Component::Index(index) => write!(formatter, "[{index}]")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::ContractPath;

    #[test]
    fn renders_members_keys_and_indices() {
        let path = ContractPath::function("events:list")
            .member("result")
            .member("variants")
            .index(1)
            .key("tokens");
        assert_eq!(path.to_string(), "functions[events:list].result.variants[1][tokens]");
    }

    #[test]
    fn escapes_brackets_and_backslashes_in_names() {
        assert_eq!(ContractPath::named_type(r"a]b\c").to_string(), r"types[a\]b\\c]");
    }
}
