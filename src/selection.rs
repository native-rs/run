//! Map the user's selection across an asynchronous SDK catalogue refresh.
//! `0` is the input adapter's initial/query-edited state. `NONE` means a
//! command disappeared; another update alone must not pick a replacement.
pub(crate) const NONE: usize = usize::MAX;

pub(crate) fn reconcile<'a, K: Eq + 'a>(
    selected: usize,
    previous: Option<&K>,
    mut updated: impl Iterator<Item = &'a K>,
) -> usize {
    if selected == NONE {
        return NONE;
    }
    previous.map_or(0, |command| {
        updated.position(|c| c == command).unwrap_or(NONE)
    })
}

pub(crate) fn navigate(selected: usize, len: usize, down: bool) -> usize {
    if len == 0 {
        return NONE;
    }
    if selected >= len {
        return if down { 0 } else { len - 1 };
    }
    if down {
        if selected == len - 1 { 0 } else { selected + 1 }
    } else if selected == 0 {
        len - 1
    } else {
        selected - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn refresh(i: usize, old: &[Value], new: &[Value]) -> usize {
        reconcile(i, old.get(i), new.iter())
    }

    #[test]
    fn reordered_catalog_keeps_exact_app_id() {
        let a = json!({"cmd":"open", "id":"native.path"});
        let b = json!({"cmd":"open", "id":"native.pack"});
        let c = json!({"cmd":"settings"});
        let old = [a.clone(), b.clone(), c.clone()];
        let new = [c, a, b.clone()];
        assert_eq!(new.get(refresh(1, &old, &new)), Some(&b));
    }

    #[test]
    fn disabling_selected_component_cannot_dispatch_its_former_neighbor() {
        let pause = json!({"cmd":"pause","paused":true});
        let resume = json!({"cmd":"pause","paused":false});
        let capture = json!({"cmd":"capture"});
        let old = [capture.clone(), pause.clone(), resume.clone()];
        let new = [capture.clone(), resume.clone()];
        let missing = refresh(1, &old, &new);
        assert_eq!(missing, NONE);
        assert_eq!(new.get(missing), None); // Enter must not resume.
        let still_missing = refresh(missing, &new, &[]);
        let restored = [resume, capture, pause];
        assert_eq!(restored.get(refresh(still_missing, &[], &restored)), None);
        assert_eq!(navigate(missing, restored.len(), true), 0);
        assert_eq!(navigate(missing, restored.len(), false), 2);
    }

    #[test]
    fn sdk_disable_and_reenable_do_not_retarget_pending_enter() {
        use native_contracts::runtime::{Catalog, component};
        use std::{
            fs,
            time::{SystemTime, UNIX_EPOCH},
        };
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("native-run-selection-{}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _owned = Fixture(root.clone());
        let catalog = Catalog::new(root.clone()).unwrap();
        // Catalog only checks existing entries. Nothing is launched.
        for id in ["native.path", "native.pack", "native.clip"] {
            let item = component(id).unwrap();
            let dir = root.join("Programs").join(item.default_dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(item.exe), []).unwrap();
        }
        let actions = || {
            catalog
                .list()
                .into_iter()
                .filter(|app| app.enabled)
                .map(|app| json!({"cmd":"open","id":app.id}))
                .collect::<Vec<_>>()
        };
        let old = actions();
        let pack = json!({"cmd":"open","id":"native.pack"});
        let chosen = old.iter().position(|v| v == &pack).unwrap();
        catalog.set_enabled("native.path", false).unwrap();
        let shifted = actions();
        let chosen = refresh(chosen, &old, &shifted);
        assert_eq!(shifted.get(chosen), Some(&pack));
        catalog.set_enabled("native.pack", false).unwrap();
        let disabled = actions();
        let none = refresh(chosen, &shifted, &disabled);
        assert_eq!(disabled.get(none), None);
        catalog.set_enabled("native.path", true).unwrap();
        let visible = actions();
        let none = refresh(none, &disabled, &visible);
        assert_eq!(visible.get(none), None);
        assert!(visible.get(navigate(none, visible.len(), true)).is_some());
    }

    #[test]
    fn initial_catalog_and_new_query_can_accept_the_first_suggestion() {
        let rows = [json!({"cmd":"settings"})];
        assert_eq!(refresh(0, &[], &rows), 0);
        assert_eq!(refresh(0, &rows, &rows), 0);
        assert_eq!(navigate(0, 0, true), NONE);
    }

    #[test]
    fn deliberate_arrow_selection_wraps_both_directions() {
        assert_eq!([navigate(0, 3, true), navigate(2, 3, true)], [1, 0]);
        assert_eq!([navigate(0, 3, false), navigate(2, 3, false)], [2, 1]);
    }
}
