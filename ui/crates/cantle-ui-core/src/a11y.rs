//! Accessibility metadata carried by every node.
//!
//! Plan §12.6: accessibility is not a layer added later — each widget states
//! its meaning. Today this metadata lives in the tree and can be exported as
//! an [`A11yNode`] semantic tree (`Ui::a11y_tree`). There is no platform
//! bridge yet (no UIA / NSAccessibility / AT-SPI), so screen readers cannot
//! read it; the HTML renderer maps it to ARIA attributes where possible.

/// ARIA-like semantic role.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Role {
    #[default]
    Generic,
    Group,
    Text,
    Heading,
    Button,
    TextInput,
    Checkbox,
    Radio,
    Switch,
    Slider,
    List,
    ListItem,
    Table,
    TableRow,
    Cell,
    TabList,
    Tab,
    Dialog,
    Sheet,
    Tooltip,
    Image,
    Icon,
    ProgressBar,
    Menu,
    MenuItem,
    Toast,
    ScrollArea,
    Canvas,
    Separator,
}

impl Role {
    /// Lowercase ARIA role name (`"button"`, `"checkbox"`, ...).
    pub fn aria(self) -> &'static str {
        match self {
            Role::Generic => "generic",
            Role::Group => "group",
            Role::Text => "text",
            Role::Heading => "heading",
            Role::Button => "button",
            Role::TextInput => "textbox",
            Role::Checkbox => "checkbox",
            Role::Radio => "radio",
            Role::Switch => "switch",
            Role::Slider => "slider",
            Role::List => "list",
            Role::ListItem => "listitem",
            Role::Table => "table",
            Role::TableRow => "row",
            Role::Cell => "cell",
            Role::TabList => "tablist",
            Role::Tab => "tab",
            Role::Dialog => "dialog",
            Role::Sheet => "dialog",
            Role::Tooltip => "tooltip",
            Role::Image => "img",
            Role::Icon => "img",
            Role::ProgressBar => "progressbar",
            Role::Menu => "menu",
            Role::MenuItem => "menuitem",
            Role::Toast => "status",
            Role::ScrollArea => "group",
            Role::Canvas => "img",
            Role::Separator => "separator",
        }
    }
}

/// Accessibility metadata of a single node.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct A11y {
    pub role: Role,
    /// Accessible name (label).
    pub label: String,
    /// Current value as text (for inputs, sliders, progress bars).
    pub value: Option<String>,
    /// Longer description / help text.
    pub description: Option<String>,
    pub disabled: bool,
    /// `Some(true/false)` for checkable roles, `None` otherwise.
    pub checked: Option<bool>,
    /// Heading level (1–6) for `Role::Heading`.
    pub level: Option<u8>,
    /// Part of the keyboard tab order.
    pub focusable: bool,
    /// Hidden from assistive tech (e.g. decorative icons).
    pub hidden: bool,
}

impl A11y {
    pub fn new(role: Role, label: impl Into<String>) -> A11y {
        A11y { role, label: label.into(), ..A11y::default() }
    }
    pub fn value(mut self, v: impl Into<String>) -> Self {
        self.value = Some(v.into());
        self
    }
    pub fn description(mut self, d: impl Into<String>) -> Self {
        self.description = Some(d.into());
        self
    }
    pub fn checked(mut self, c: bool) -> Self {
        self.checked = Some(c);
        self
    }
    pub fn level(mut self, l: u8) -> Self {
        self.level = Some(l);
        self
    }
    pub fn focusable(mut self, f: bool) -> Self {
        self.focusable = f;
        self
    }
    pub fn hidden(mut self, h: bool) -> Self {
        self.hidden = h;
        self
    }
}

/// A snapshot of the semantic tree for tests, devtools and the HTML renderer.
#[derive(Clone, PartialEq, Debug)]
pub struct A11yNode {
    pub role: Role,
    pub label: String,
    pub value: Option<String>,
    pub description: Option<String>,
    pub disabled: bool,
    pub checked: Option<bool>,
    pub level: Option<u8>,
    pub focused: bool,
    pub children: Vec<A11yNode>,
}

impl A11yNode {
    /// Depth-first search by role and label.
    pub fn find(&self, role: Role, label: &str) -> Option<&A11yNode> {
        if self.role == role && self.label == label {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(role, label))
    }

    /// Total number of nodes in the snapshot.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(A11yNode::count).sum::<usize>()
    }

    /// Flat list of `(role, label)` pairs in document order (for assertions).
    pub fn flatten(&self) -> Vec<(Role, String)> {
        let mut out = vec![(self.role, self.label.clone())];
        for c in &self.children {
            out.extend(c.flatten());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aria_names() {
        assert_eq!(Role::Button.aria(), "button");
        assert_eq!(Role::TextInput.aria(), "textbox");
        assert_eq!(Role::Sheet.aria(), "dialog");
    }

    #[test]
    fn a11y_node_search() {
        let tree = A11yNode {
            role: Role::Group,
            label: "root".into(),
            value: None,
            description: None,
            disabled: false,
            checked: None,
            level: None,
            focused: false,
            children: vec![
                A11yNode {
                    role: Role::Button,
                    label: "Save".into(),
                    value: None,
                    description: None,
                    disabled: false,
                    checked: None,
                    level: None,
                    focused: true,
                    children: vec![],
                },
                A11yNode {
                    role: Role::Checkbox,
                    label: "Done".into(),
                    value: None,
                    description: None,
                    disabled: false,
                    checked: Some(true),
                    level: None,
                    focused: false,
                    children: vec![],
                },
            ],
        };
        assert_eq!(tree.count(), 3);
        assert!(tree.find(Role::Button, "Save").unwrap().focused);
        assert!(tree.find(Role::Checkbox, "Done").unwrap().checked == Some(true));
        assert!(tree.find(Role::Slider, "x").is_none());
        assert_eq!(tree.flatten().len(), 3);
    }
}
