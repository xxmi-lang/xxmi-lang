//! A walk over a syntax tree in document order.

use tree_sitter::Node;

/// Calls `enter` with each node and its ancestors, the closest last;
/// where it returns true, the walk goes on into the node's children.
///
/// A loop, not a recursion: an expression can nest deeper than the stack allows.
pub fn walk<'tree>(root: Node<'tree>, mut enter: impl FnMut(Node<'tree>, &[Node<'tree>]) -> bool) {
    let mut cursor = root.walk();
    let mut ancestors = Vec::new();

    loop {
        let node = cursor.node();
        if enter(node, &ancestors) && cursor.goto_first_child() {
            ancestors.push(node);
            continue;
        }

        while !cursor.goto_next_sibling() {
            if ancestors.pop().is_none() {
                return;
            }
            cursor.goto_parent();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::new_parser;

    #[test]
    fn visits_only_the_children_it_is_sent_into() {
        let source = "[CommandListA]\n$a = 1 + 2\n$b = 3\n";
        let tree = new_parser().parse(source, None).expect("parses");
        let mut seen = Vec::new();

        walk(tree.root_node(), |node, ancestors| {
            if node.kind() == "assignment_statement" {
                let text = &source[node.start_byte()..node.end_byte()];
                let parent = ancestors.last().map(|parent| parent.id());
                assert_eq!(parent, node.parent().map(|parent| parent.id()));
                seen.push(text.trim().to_string());
                return false;
            }
            assert_ne!(node.kind(), "binary_expression");
            true
        });
        assert_eq!(seen, ["$a = 1 + 2", "$b = 3"]);
    }
}
