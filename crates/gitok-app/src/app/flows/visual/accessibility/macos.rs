//! Baca hanya jendela uji milik proses ini.
use objc2::rc::Retained;
use objc2_app_kit::{NSAccessibility, NSAccessibilityElement, NSView};
use objc2_foundation::{NSNumber, NSString};

fn view() -> Retained<NSView> {
    super::super::test_window().contentView().unwrap()
}

// Aktifkan AccessKit tanpa menyalakan VoiceOver atau mengubah izin sistem.
pub(super) fn activate() {
    let _ = view().accessibilityChildren();
}

fn control(title: &str) -> Retained<NSAccessibilityElement> {
    let mut queue = vec![view().accessibilityChildren().expect("AX children")];
    while let Some(children) = queue.pop() {
        for child in children.iter() {
            let Ok(node) = child.downcast::<NSAccessibilityElement>() else {
                continue;
            };
            if node
                .accessibilityTitle()
                .is_some_and(|t| t.to_string() == title)
            {
                return node;
            }
            if let Some(children) = node.accessibilityChildren() {
                queue.push(children);
            }
        }
    }
    panic!("missing AX control {title:?}")
}

pub(super) fn height(title: &str) -> f64 {
    control(title).accessibilityFrame().size.height
}

pub(super) fn check_repo(title: &str, selected: bool) {
    assert_eq!(
        control(title).isAccessibilitySelected(),
        selected,
        "{title}"
    );
}

pub(super) fn check_tabs(active: &str) {
    for title in ["Changes", "History", "All Changes"] {
        let tab = control(title);
        assert_eq!(
            tab.accessibilitySubrole().unwrap().to_string(),
            "AXTabButton"
        );
        let value = tab
            .accessibilityValue()
            .unwrap()
            .downcast::<NSNumber>()
            .expect("tab selection");
        assert_eq!(value.as_bool(), title == active, "{title}");
    }
}

pub(super) fn press(title: &str) {
    assert!(
        control(title).accessibilityPerformPress(),
        "AXPress {title}"
    );
}

pub(super) fn check_message(title: &str, subrole: &str) {
    let node = control(title);
    assert_eq!(node.accessibilitySubrole().unwrap().to_string(), subrole);
    let value = node
        .accessibilityValue()
        .expect("AX announcement value")
        .downcast::<NSString>()
        .expect("AX message");
    assert_eq!(value.to_string(), title);
}
