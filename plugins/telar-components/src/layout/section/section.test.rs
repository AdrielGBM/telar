use telar::{ComponentList, HeadingLevel, Role};

use crate::test_support::text_body;
use crate::{SectionProps, section};

fn headings(props: SectionProps) -> Vec<(Role, String)> {
    crate::test_support::fresh_layout_runtime();
    let item = section(props).unwrap();
    telar::testing::lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| matches!(node.role, Role::Heading(_)))
        .map(|node| (node.role, node.name))
        .collect()
}

#[test]
fn a_section_s_title_is_a_second_level_heading() {
    let props = SectionProps::props()
        .title("Profile")
        .children(text_body("Body"))
        .build();
    assert_eq!(
        headings(props),
        vec![(Role::Heading(HeadingLevel::Two), "Profile".to_string())]
    );
}

#[test]
fn a_section_s_title_takes_the_heading_level_it_is_given() {
    let props = SectionProps::props()
        .title("Profile")
        .heading_level(4)
        .children(text_body("Body"))
        .build();
    assert_eq!(
        headings(props),
        vec![(Role::Heading(HeadingLevel::Four), "Profile".to_string())]
    );
}
