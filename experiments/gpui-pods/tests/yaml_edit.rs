use gpui_pods::yaml_edit::{Action::*, Effect, MAX_BYTES, Session};
use serde_json::{Value, json};

fn draft() -> Session {
    let mut s = Session::default();
    assert!(matches!(
        s.finish(
            Ok(json!({"type":"yamlDraft","edit":"e","baseline":"x: 1","yaml":"x: 1"})),
            0
        ),
        Effect::Draft(_)
    ));
    s
}
fn preview(id: &str) -> Value {
    json!({"type":"yamlReview","review":id,"rows":[{"path":"/x","before":"1","after":"2","current":null,"server":false}]})
}
#[test]
fn edits_require_review_and_single_use_apply() {
    let mut s = draft();
    assert!(s.request(Apply, "x: 2", 0).is_none());
    for v in ["x: 1", "", "  ", &"🦀".repeat(MAX_BYTES / 4 + 1)] {
        assert!(s.request(Review, v, 0).is_none());
    }
    assert_eq!(
        s.request(Review, "x: 2", 0),
        Some(json!({"type":"reviewYaml","edit":"e","yaml":"x: 2"}))
    );
    assert!(s.request(Review, "x: 2", 0).is_none());
    s.finish(Ok(preview("a")), 1);
    assert_eq!(
        s.request(Apply, "x: 2", 2),
        Some(json!({"type":"applyYaml","review":"a"}))
    );
    assert!(s.request(Apply, "x: 2", 2).is_none());
    assert!(s.applying());
    s.finish(Ok(preview("b")), 3);
    assert!(s.preview.is_some());
    assert_eq!(s.request(Apply, "x: 2", 4).unwrap()["review"], "b");
    s.finish(Err("outcomeUnknown".into()), 5);
    assert!(s.notice.contains("unknown"));
    assert!(s.request(Apply, "x: 2", 6).is_none());
    assert!(s.request(Review, "x: 2", 7).is_some());
    s.finish(Ok(preview("b")), 8);
    assert!(s.request(Apply, "x: 2", 9).is_none());
}
#[test]
fn changed_expired_or_unavailable_reviews_never_apply() {
    for mode in 0..3 {
        let mut s = draft();
        s.request(Review, "x: 2", 0);
        s.finish(Ok(preview("r")), 10);
        if mode == 1 {
            s.invalidate();
        }
        assert!(
            s.request(
                Apply,
                if mode == 0 { "x: 3" } else { "x: 2" },
                if mode == 2 { 300010 } else { 12 }
            )
            .is_none()
        );
        assert!(s.preview.is_none());
        if mode == 1 {
            assert!(s.request(Review, "x: 2", 13).is_none());
        }
    }
}
#[test]
fn accepting_current_uses_original_conflict_index_and_never_server_rows() {
    let mut s = draft();
    s.request(Review, "x: 2", 0);
    s.finish(
        Ok(json!({"type":"yamlConflict","conflictSet":"set","rows":[
            {"path":"/y","before":"a","after":"b","current":null,"server":true},
            {"path":"/x","before":"1","after":"2","current":"3","server":false}
        ]})),
        1,
    );
    assert!(s.request(Apply, "x: 2", 2).is_none());
    assert!(s.request(Accept(0), "x: 2", 2).is_none());
    assert!(s.request(Accept(2), "x: 2", 2).is_none());
    assert_eq!(
        s.request(Accept(1), "x: 2", 2).unwrap(),
        json!({"type":"acceptYamlCurrent","edit":"e","conflictSet":"set","index":1})
    );
    s.finish(Err(String::new()), 3);
    assert!(s.locked);
    assert!(s.request(Review, "x: 2", 4).is_none());
}
#[test]
fn back_and_invalid_replies_fail_closed() {
    let mut s = draft();
    s.request(Review, "x: 2", 0);
    s.finish(Ok(preview("a")), 1);
    assert_eq!(s.request(Back, "x: 2", 2).unwrap()["type"], "backToYaml");
    s.finish(Ok(json!({"type":"yamlCleared"})), 3);
    assert!(s.preview.is_none());
    for bad in [
        json!({"type":"yamlReview","review":"bad","rows":[]}),
        json!({"type":"yamlReview","review":"bad","rows":[{"path":"missing"}]}),
    ] {
        s.request(Review, "x: 2", 4);
        s.finish(Ok(bad), 5);
        assert!(s.request(Apply, "x: 2", 6).is_none());
    }
    assert_eq!(s.cancel().unwrap(), json!({"type":"cancelYaml","edit":"e"}));
}
#[test]
fn late_reply_cannot_restore_an_invalidated_review() {
    let mut s = draft();
    s.request(Review, "x: 2", 0);
    s.invalidate();
    s.finish(Ok(preview("x")), 1);
    assert!(s.preview.is_none());
    assert!(s.request(Apply, "x: 2", 2).is_none());
}

#[test]
fn multiline_edits_preserve_unicode_indent_and_undo() {
    use gpui_pods::yaml_edit::Buffer;
    let mut text = "spec:\n  label: é🦀\n".to_string();
    let mut b = Buffer::new(&text);
    let at = text.len() - 1;
    assert_eq!(b.line(at), 1);
    assert_eq!(b.line(at + 1), 2);
    assert_eq!(b.indent(&text, at), "\n  ");
    assert_eq!(b.vertical(&text, at, true), 5);
    assert_eq!(b.vertical(&text, at, false), at + 1);
    let new = b.replace(&mut text, at..at, "\n  new: yes").unwrap();
    assert_eq!(b.len(), 4);
    assert_eq!(&text[b.range(2)], "  new: yes");
    assert_eq!(b.undo(&mut text, false), Some(at));
    assert_eq!(b.undo(&mut text, true), Some(new));
    b.replace(&mut text, 0..new, "a\nb");
    assert_eq!(&text, "a\nb\n");
    assert_eq!(b.undo(&mut text, false), Some(new));
    b.replace(&mut text, 0..0, "#");
    assert_eq!(b.undo(&mut text, true), None);
}
#[test]
fn accepting_current_rotates_edit_id_and_baseline() {
    let mut s = draft();
    s.request(Review, "x: 2", 0);
    s.finish(
        Ok(json!({"type":"yamlConflict","conflictSet":"set","rows":[
            {"path":"/x","before":"1","after":"2","current":"3","server":false}
        ]})),
        1,
    );
    s.request(Accept(0), "x: 2", 2).unwrap();
    assert!(matches!(
        s.finish(
            Ok(json!({"type":"yamlDraft","edit":"new","baseline":"x: 3","yaml":"x: 3"})),
            3
        ),
        Effect::Draft(_)
    ));
    assert!(!s.dirty("x: 3"));
    assert_eq!(s.request(Review, "x: 4", 4).unwrap()["edit"], "new");
}
#[test]
fn stalled_apply_requires_reopening_and_cannot_replay() {
    let mut s = draft();
    s.request(Review, "x: 2", 0).unwrap();
    s.finish(Ok(preview("one")), 1);
    s.request(Apply, "x: 2", 2).unwrap();
    s.finish(Err("timeout".into()), 30002);
    assert!(!s.applying());
    assert!(s.notice.contains("unknown"));
    assert!(s.request(Review, "x: 2", 30003).is_none());
    assert!(s.cancel().is_some());
}

#[test]
fn oversized_paste_preserves_document_and_history() {
    use gpui_pods::yaml_edit::Buffer;
    let mut text = "x: 1".to_string();
    let mut b = Buffer::new(&text);
    b.replace(&mut text, 3..4, "2");
    assert!(
        b.replace(&mut text, 0..4, &"a".repeat(2 * MAX_BYTES + 1))
            .is_none()
    );
    assert!(text == "x: 2");
    assert_eq!(b.undo(&mut text, false), Some(4));
    assert_eq!(text, "x: 1");
}

#[test]
fn review_labels_decode_pointers_without_losing_field_boundaries() {
    use gpui_pods::yaml_edit::field_label;
    for (pointer, label) in [
        ("", "Resource"),
        (
            "/spec/template/spec/containers/0/image",
            "spec.template.spec.containers[0].image",
        ),
        (
            "/metadata/labels/app.kubernetes.io~1name",
            r#"metadata.labels["app.kubernetes.io/name"]"#,
        ),
        (
            "/a~01b/00/$name/with-hyphen",
            r#"["a~1b"]["00"].$name.with-hyphen"#,
        ),
        ("/a\"b/~0key//9", r#"["a\"b"]["~key"][""][9]"#),
        ("/1st/☀/line\nbreak", r#"["1st"]["☀"]["line\nbreak"]"#),
    ] {
        assert_eq!(field_label(pointer), label);
    }
}

#[test]
fn review_groups_are_stable_and_keep_original_host_indices() {
    for flags in [
        vec![true, false, false, true, false],
        vec![true],
        vec![false],
    ] {
        let mut session = draft();
        session.request(Review, "x: 2", 0);
        let rows: Vec<_> = flags.iter().enumerate().map(|(i, server)| {
            json!({"path":format!("/field{i}"),"before":"1","after":"2","current":"3","server":server})
        }).collect();
        session.finish(
            Ok(json!({"type":"yamlConflict","conflictSet":"set","rows":rows})),
            1,
        );
        let preview = session.preview.as_ref().unwrap();
        let mut expected: Vec<_> = (0..flags.len()).collect();
        expected.sort_by_key(|i| flags[*i]);
        assert_eq!(preview.user_count(), flags.iter().filter(|s| !**s).count());
        for (position, original) in expected.iter().copied().enumerate() {
            let (index, row) = preview.display_row(position).unwrap();
            assert_eq!(index, original);
            assert_eq!(row.path, format!("/field{original}"));
        }
        assert!(preview.display_row(flags.len()).is_none());
        let index = preview.display_row(0).unwrap().0;
        let command = session.request(Accept(index), "x: 2", 3);
        if flags[index] {
            assert!(command.is_none());
        } else {
            assert_eq!(command.unwrap()["index"], index);
        }
    }
}

#[test]
fn draft_search_is_live_case_aware_and_wraps_without_editing() {
    use gpui_pods::yaml_edit::DraftView;
    let text = "Pod: Écho\npod: écho\n# Pod";
    let mut view = DraftView::new(text, text.into());
    assert!(view.search(text, "pod", false));
    assert_eq!(view.status(), "1 of 3");
    assert_eq!(view.active(), Some(0..3));
    view.advance(text, true);
    assert_eq!(view.status(), "3 of 3");
    assert!(!view.search(text, "pod", false));
    assert_eq!(view.status(), "3 of 3");
    view.advance(text, false);
    assert_eq!(view.active(), Some(0..3));
    assert!(view.search(text, "pod", true));
    assert_eq!(view.status(), "1 of 1");
    assert_eq!(&text[view.active().unwrap()], "pod");
    view.changed("only Pod");
    assert_eq!(view.status(), "No matches");
    assert!(view.active().is_none());
    view.changed("pod");
    assert_eq!(view.active(), Some(0..3));
    view.search(text, "écho", false);
    assert_eq!(view.status(), "1 of 2");
    let start = text.find("pod").unwrap();
    let marks = view.marks(text, start..text.len() - 6);
    assert_eq!(marks, vec![(5..10, false)]);
    view.search(text, "", false);
    assert_eq!(view.status(), "");
    assert!(view.marks(text, 0..text.len()).is_empty());
}

#[test]
fn draft_search_bounds_dense_matches_and_treats_the_query_literally() {
    use gpui_pods::yaml_edit::DraftView;
    let text = ".".repeat(MAX_BYTES);
    let mut view = DraftView::new(&text, "".into());
    view.search(&text, ".", false);
    assert_eq!(view.status(), "1 of 1048576");
    assert_eq!(
        view.marks(&text, 0..MAX_BYTES),
        vec![(0..1, true), (1..MAX_BYTES, false)]
    );
    view.advance(&text, true);
    assert_eq!(view.active(), Some(MAX_BYTES - 1..MAX_BYTES));
    view.search(&text, &"é".repeat(2049), false);
    assert_eq!(view.status(), "Search too long");
    assert!(view.active().is_none());
}

#[test]
fn draft_gutter_tracks_replacements_insertions_deletions_and_undo() {
    use gpui_pods::yaml_edit::DraftView;
    let original = "a\nb\nc\n";
    let mut view = DraftView::new(original, original.into());
    for (text, expected) in [
        ("a\nx\nc\n", vec![1]),
        ("a\nx\ny\nb\nc\n", vec![1, 2]),
        ("a\nc\n", vec![1]),
        ("a\nb\nc", vec![2]),
        ("", vec![0]),
        (original, vec![]),
    ] {
        view.changed(text);
        let dirty: Vec<_> = (0..text.split('\n').count())
            .filter(|&i| view.dirty(i))
            .collect();
        assert_eq!(dirty, expected);
    }
}

#[test]
fn spaced_draft_hits_are_bounded_by_the_visible_columns_and_clipped() {
    use gpui_pods::yaml_edit::DraftView;
    let text = "ab".repeat(MAX_BYTES / 2);
    let mut view = DraftView::new(&text, "".into());
    view.search(&text, "a", true);
    view.advance(&text, true);
    let hits = view.marks(&text, text.len() - 200..text.len());
    assert_eq!(hits.len(), 100);
    assert_eq!(hits.last(), Some(&(198..199, true)));
    view.search(&text, "abab", true);
    assert_eq!(view.marks(&text, 2..6), vec![(0..2, true), (2..4, false)]);
}

#[test]
fn local_reviews_require_distinct_consent_for_each_new_confirmation() {
    let mut s = draft();
    let mut local = preview("local-1");
    local["localOnly"] = json!(true);
    s.request(Review, "x: 2", 0).unwrap();
    s.finish(Ok(preview("server")), 1);
    assert!(s.request(ApplyLocal, "x: 2", 2).is_none());
    assert_eq!(
        s.request(Apply, "x: 2", 3).unwrap(),
        json!({"type":"applyYaml","review":"server"})
    );
    s.finish(Ok(local.clone()), 4);
    for (n, id) in ["local-1", "local-2"].into_iter().enumerate() {
        assert!(s.preview.as_ref().unwrap().local_only);
        assert!(s.request(Apply, "x: 2", 5).is_none());
        assert_eq!(
            s.request(ApplyLocal, "x: 2", 6).unwrap(),
            json!({"type":"applyYaml","review":id,"confirmLocal":true})
        );
        assert!(s.applying());
        assert!(s.cancel().is_none());
        assert!(s.request(ApplyLocal, "x: 2", 7).is_none());
        local["review"] = json!("local-2");
        s.finish(
            Ok(if n == 0 {
                local.clone()
            } else {
                preview("server-2")
            }),
            8,
        );
    }
    assert!(!s.preview.as_ref().unwrap().local_only);
    assert!(s.request(ApplyLocal, "x: 2", 9).is_none());
    assert_eq!(
        s.request(Apply, "x: 2", 10).unwrap(),
        json!({"type":"applyYaml","review":"server-2"})
    );
}

#[test]
fn malformed_or_expired_local_reviews_never_authorize_writes() {
    for mode in [json!("true"), json!(null), json!(true)] {
        let mut s = draft();
        s.request(Review, "x: 2", 0).unwrap();
        let mut local = preview("local");
        local["localOnly"] = mode.clone();
        s.finish(Ok(local), 1);
        assert_eq!(s.preview.is_some(), mode == true);
        assert!(s.request(ApplyLocal, "x: 2", 300_001).is_none());
        assert!(s.request(Apply, "x: 2", 300_001).is_none());
    }
}

#[test]
fn review_errors_keep_safe_locations_until_the_draft_changes() {
    use gpui_pods::yaml_edit::{Buffer, DraftView, review_error};
    let text = "a:\n  é🦀name: demo\n";
    let mut s = draft();
    let mut view = DraftView::new(text, "".into());
    let buffer = Buffer::new(text);
    for (message, expected, offset) in [
        (
            "The YAML patch exceeds 5,000 operations.",
            "The YAML patch exceeds 5,000 operations.",
            None,
        ),
        (
            "The YAML review exceeds the 4 MiB display limit.",
            "The YAML review exceeds the 4 MiB display limit.",
            None,
        ),
        (
            "The YAML patch exceeds the 2 MiB limit.",
            "The YAML patch exceeds the 2 MiB limit.",
            None,
        ),
        (
            "Duplicate mapping key (line 2, column 5).",
            "Duplicate mapping key (line 2, column 5).",
            Some(text.find("name").unwrap()),
        ),
        (
            "private text (line 2, column 99).",
            "Invalid YAML (line 2, column 99).",
            Some(text.len() - 1),
        ),
        (
            "Invalid YAML syntax (line 3, column 1).",
            "Invalid YAML syntax (line 3, column 1).",
            Some(text.len()),
        ),
        (
            "Invalid YAML syntax (line 5, column 1).",
            "Invalid YAML syntax (line 5, column 1).",
            None,
        ),
        (
            "Remove the protected status field from the draft.",
            "Remove the protected status field from the draft.",
            None,
        ),
    ] {
        s.request(Review, text, 0).unwrap();
        let code = review_error(message);
        assert!(!code.contains("private"));
        let Effect::Invalid(error) = s.finish(Err(code), 1) else {
            panic!("missing diagnostic")
        };
        assert_eq!(error.to_string(), expected);
        assert_eq!(view.report(error, &buffer, text), offset);
        view.search(text, "demo", false);
        assert_eq!(view.error(), Some(error));
        assert!(s.notice.is_empty() && s.can_review(text));
        assert!(s.request(Apply, text, 2).is_none());
        view.changed("a: new");
        assert!(view.error().is_none());
    }
}

#[test]
fn malformed_or_stale_validation_errors_cannot_move_the_cursor() {
    use gpui_pods::yaml_edit::review_error;
    for message in [
        "private",
        "private (line 0, column 1).",
        "private (line 2, column 0).",
        "private (line 999999999999999999999, column 1).",
        "private (line 1, column 3). trailing",
    ] {
        assert_eq!(review_error(message), "invalid_yaml");
    }
    let mut s = draft();
    s.request(Review, "x: 2", 0).unwrap();
    s.invalidate();
    assert!(matches!(
        s.finish(
            Err(review_error("Invalid YAML syntax (line 1, column 2).")),
            1
        ),
        Effect::Stay
    ));
    assert!(s.locked);
}

#[test]
fn validation_identifies_only_known_protected_metadata() {
    use gpui_pods::yaml_edit::review_error;
    let mut s = draft();
    for field in [
        "uid",
        "resourceVersion",
        "generation",
        "managedFields",
        "creationTimestamp",
        "deletionTimestamp",
        "deletionGracePeriodSeconds",
        "selfLink",
        "finalizers",
    ] {
        let message = format!("Remove the protected metadata.{field} field from the draft.");
        s.request(Review, "x: 2", 0).unwrap();
        let Effect::Invalid(error) = s.finish(Err(review_error(&message)), 1) else {
            panic!("missing diagnostic");
        };
        assert_eq!(error.to_string(), message);
        assert!(error.row().is_none());
    }
    assert_eq!(
        review_error("Remove the protected metadata.private field from the draft."),
        "invalid_yaml"
    );
}

#[test]
fn discard_confirms_only_the_original_exit_and_never_interrupts_apply() {
    use gpui_pods::yaml_edit::Exit;
    for target in [Exit::Editor, Exit::Window, Exit::Quit] {
        let mut s = draft();
        assert!(s.request_exit(target, false));
        assert!(!s.confirming());
        assert!(!s.request_exit(target, true));
        assert!(s.confirming());
        assert!(!s.request_exit(Exit::Quit, true));
        assert!(s.request(Review, "x: 2", 0).is_none());
        assert_eq!(s.take_exit(), Some(target));
        assert_eq!(s.take_exit(), None);

        s.request(Review, "x: 2", 0).unwrap();
        assert!(!s.request_exit(target, true));
        s.finish(Ok(preview("a")), 1);
        assert!(s.request(Apply, "x: 2", 2).is_none());
        assert_eq!(s.take_exit(), Some(target));
        s.request(Apply, "x: 2", 3).unwrap();
        assert!(!s.request_exit(target, true));
        assert!(!s.request_exit(target, false));
        assert!(!s.confirming());
    }
}

#[test]
fn no_change_review_preserves_a_pending_or_already_kept_draft() {
    use gpui_pods::yaml_edit::Exit;
    let text = "x: 1 # keep this note";
    let result = json!({"type":"yamlResult", "written":false, "adjusted":false, "object":{"x":1}, "yaml":"x: 1"});
    for keep_first in [true, false] {
        let mut s = draft();
        s.request(Review, text, 0).unwrap();
        assert!(!s.request_exit(Exit::Window, s.dirty(text)));
        if keep_first {
            assert_eq!(s.take_exit(), Some(Exit::Window));
        }
        assert!(matches!(s.finish(Ok(result.clone()), 1), Effect::Stay));
        assert!(s.dirty(text) && s.locked);
        assert!(s.notice.contains("No changes needed"));
        assert!(s.cancel().is_none());
        assert_eq!(s.take_exit(), (!keep_first).then_some(Exit::Window));
        assert!(s.request(Review, text, 2).is_none());
        assert!(!s.request_exit(Exit::Editor, s.dirty(text)));
    }
    // A previous prompt must not affect a subsequent ordinary review.
    let mut s = draft();
    s.request(Review, text, 0).unwrap();
    assert!(!s.request_exit(Exit::Editor, true));
    s.take_exit();
    s.finish(Err("invalid_yaml".into()), 1);
    s.request(Review, text, 2).unwrap();
    assert!(matches!(s.finish(Ok(result), 3), Effect::Finished(_)));
}

#[test]
fn edit_timestamp_is_disclosed_for_each_applicable_review_only() {
    let mut s = draft();
    let mut local = preview("local");
    local["localOnly"] = json!(true);
    let mut conflict = preview("blocked");
    conflict["type"] = json!("yamlConflict");
    conflict["conflictSet"] = conflict["review"].take();
    let mut action = Review;
    for (reply, next) in [
        (preview("server"), Apply),
        (local, ApplyLocal),
        (conflict, Back),
    ] {
        s.request(action, "x: 2", 0).unwrap();
        s.finish(Ok(reply), 1);
        let p = s.preview.as_ref().unwrap();
        assert_eq!(p.timestamp_notice(), (next != Back).then_some(
            "Applying these changes sets kubecmdr.io/last-edited-at to the Kubernetes API server time."
        ));
        assert_eq!(p.rows.len(), 1);
        action = next;
    }
}

#[test]
fn timestamp_errors_keep_the_draft_and_require_a_new_review() {
    use gpui_pods::yaml_edit::edit_error;
    let date = "Cannot timestamp this edit. The Kubernetes Date header is missing or invalid.";
    let changed = "Kubernetes removed or changed kubecmdr.io/last-edited-at during preview. Cannot apply this YAML edit.";
    let managed = "Remove kubecmdr.io/last-edited-at from the draft. kubecmdr sets it on Apply.";
    for (code, message) in [
        ("editUnavailable", date),
        ("invalidFields", changed),
        ("invalid_yaml", managed),
        ("invalid_yaml", "Resource annotations must be a mapping."),
    ] {
        for action in [Review, Apply, ApplyLocal] {
            if action != Review && code == "invalid_yaml" {
                continue;
            }
            let mut s = draft();
            s.request(Review, "x: 2", 0).unwrap();
            if action != Review {
                let mut reply = preview("r");
                reply["localOnly"] = json!(action == ApplyLocal);
                s.finish(Ok(reply), 1);
                s.request(action, "x: 2", 2).unwrap();
            }
            let result = s.finish(Err(edit_error(code, message, action == Review)), 3);
            let Effect::Invalid(error) = result else {
                panic!("missing diagnostic")
            };
            assert_eq!(error.to_string(), message);
            assert!(error.row().is_none());
            assert!(s.preview.is_none());
            assert!(s.dirty("x: 2"));
            assert!(s.request(Apply, "x: 2", 4).is_none());
            assert!(s.request(ApplyLocal, "x: 2", 4).is_none());
            assert!(s.request(Review, "x: 2", 5).is_some());
        }
    }

    for reviewing in [true, false] {
        assert_eq!(
            edit_error("editUnavailable", "private", reviewing),
            "editUnavailable"
        );
        assert_eq!(
            edit_error("outcomeUnknown", date, reviewing),
            "outcomeUnknown"
        );
        assert_eq!(
            edit_error("invalid_yaml:private", "private", reviewing),
            "invalid_yaml"
        );
        assert!(
            !edit_error("invalidFields", &format!("{changed} private"), reviewing)
                .contains("private")
        );
    }
}
