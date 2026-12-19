#![cfg(any(feature = "pod-files", feature = "volume-browser"))]
use gpui_pods::files::Tree;
use serde_json::json;
#[test]
fn tree_hides_dotfiles_and_drops_descendants_on_refresh() {
    let list = || json!({"type":"listing","partial":false,"entries":[{"kind":"directory","name":"dir","modified":0,"bytes":0},{"kind":"regular","name":".hidden","modified":0,"bytes":2}]});
    let mut tree = Tree::default();
    assert!(tree.insert("/", list()));
    assert!(tree.insert("/dir", list()));
    assert_eq!(tree.rows.len(), 3);
    tree.toggle("/dir");
    assert_eq!(tree.rows.len(), 2);
    assert!(tree.list("/dir").is_some());
    tree.reveal("/dir/dir");
    assert_eq!(tree.rows.len(), 3);
    tree.show_hidden(true);
    assert_eq!(tree.rows.len(), 5);
    assert!(tree.insert("/", list()));
    assert_eq!(tree.rows.len(), 3);
    assert!(tree.list("/dir").is_none());
    assert!(!tree.insert("/",json!({"type":"listing","partial":false,"entries":[{"kind":"directory","name":"..","modified":0,"bytes":0}]})));
}

#[test]
fn preview_pages_count_lines_even_when_long_unicode_lines_are_split() {
    let text = "a\n".repeat(499) + &"é".repeat(5000) + "\nlast";
    let p = gpui_pods::files::Preview::new(text.clone(), false).unwrap();
    assert_eq!(p.pages(), 2);
    assert!(p.page(0).len() > 500);
    assert_eq!(p.page_text(1), "last");
    assert_eq!(p.page_text(0).to_string() + p.page_text(1), text);
}
