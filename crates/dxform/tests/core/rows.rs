//! Lists as a browser shows them: every row is a component that is only drawn again when its
//! handles change, and what a person does goes to the handles of the last drawing.

mod random;

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use dioxus::core::NoOpMutations;
use futures::{FutureExt, channel::oneshot, executor::block_on};

use super::*;

#[derive(Clone, PartialEq, Debug, Default)]
struct Item {
    name: String,
    count: u32,
    tags: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Default)]
struct Data {
    items: Vec<Item>,
}

type Text<Value> = FieldHandle<Value, Data, String>;

/// The handles of what is on the screen, by the path it was drawn with.
#[derive(Default)]
struct Drawn {
    form: Option<FormRoot<Data>>,
    list: Option<ListHandle<Item, Data>>,
    texts: BTreeMap<String, Text<String>>,
    counts: BTreeMap<String, Text<u32>>,
    /// What the check of a name waits for.
    pending: Option<futures::future::Shared<oneshot::Receiver<()>>>,
}

#[derive(Clone)]
struct Page {
    initial: Data,
    drawn: Rc<RefCell<Drawn>>,
}

impl PartialEq for Page {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.drawn, &other.drawn)
    }
}

fn page(page: Page) -> Element {
    let page = use_context_provider(|| page);
    let form = use_form(|| page.initial.clone());
    let list = form.scope().list(ListSpec::new(
        "items",
        |data: &Data| data.items.clone(),
        |data, items| data.items = items,
    ));
    {
        let mut drawn = page.drawn.borrow_mut();
        drawn.form = Some(form.clone());
        drawn.list = Some(list.clone());
    }
    rsx! {
        for item in list.items() {
            Row { key: "{item.key()}", form: form.clone(), item }
        }
    }
}

#[component]
fn Row(form: FormRoot<Data>, item: ListItemHandle<Item, Data>) -> Element {
    let scope = item.scope();
    // Like a row that shows errors: it is drawn again without the fields inside.
    let errors = form.meta().errors.len();
    rsx! {
        "{errors}"
        Fields { scope: scope.clone() }
        Tags { scope }
    }
}

#[component]
fn Fields(scope: FormScope<Item, Data>) -> Element {
    let page = use_context::<Page>();
    let name = FieldSpec::new(
        "name",
        |item: &Item| item.name.clone(),
        |item, name| item.name = name,
    )
    .input_draft()
    .validator(FieldValidator::async_(
        move |ctx: dxform::FieldValidationContext<Item, String>| {
            let pending = page.drawn.borrow().pending.clone();
            async move {
                if let Some(pending) = pending {
                    let _ = pending.await;
                }
                match ctx.value.is_empty() {
                    true => vec![FormError::field(ctx.path, "required")],
                    false => Vec::new(),
                }
            }
            .boxed_local()
        },
    ));
    let count = FieldSpec::new(
        "count",
        |item: &Item| item.count,
        |item, count| item.count = count,
    )
    .input_draft();
    rsx! {
        TextInput { field: scope.field(name) }
        CountInput { field: scope.field(count) }
    }
}

#[component]
fn Tags(scope: FormScope<Item, Data>) -> Element {
    rsx! {
        for tag in tags_of(&scope).items() {
            Tag { key: "{tag.key()}", tag }
        }
    }
}

#[component]
fn Tag(tag: ListItemHandle<String, Data>) -> Element {
    let field = tag.scope().field(
        FieldSpec::new("text", |tag: &String| tag.clone(), |tag, text| *tag = text).input_draft(),
    );
    rsx! { TextInput { field } }
}

#[component]
fn TextInput(field: Text<String>) -> Element {
    let page = use_context::<Page>();
    let path = field.path().to_string();
    page.drawn.borrow_mut().texts.insert(path, field.clone());
    rsx! { input { value: field.draft() } }
}

#[component]
fn CountInput(field: Text<u32>) -> Element {
    let page = use_context::<Page>();
    let path = field.path().to_string();
    page.drawn.borrow_mut().counts.insert(path, field.clone());
    rsx! { input { value: field.draft() } }
}

struct Screen {
    dom: VirtualDom,
    drawn: Rc<RefCell<Drawn>>,
}

impl Screen {
    fn new(names: &[&str]) -> Self {
        let items = names.iter().map(|name| item(name)).collect();
        let drawn = Rc::<RefCell<Drawn>>::default();
        let mut dom = VirtualDom::new_with_props(
            page,
            Page {
                initial: Data { items },
                drawn: drawn.clone(),
            },
        );
        dom.rebuild_in_place();
        Self { dom, drawn }
    }

    /// Do something with the form, then draw what changed.
    fn act<R>(&mut self, act: impl FnOnce(&FormRoot<Data>, &ListHandle<Item, Data>) -> R) -> R {
        let (form, list) = {
            let drawn = self.drawn.borrow();
            (drawn.form.clone().unwrap(), drawn.list.clone().unwrap())
        };
        let result = self.dom.in_runtime(|| act(&form, &list));
        self.dom.render_immediate(&mut NoOpMutations);
        result
    }

    fn text(&self, path: &str) -> Text<String> {
        self.drawn.borrow().texts[path].clone()
    }

    fn name(&self, index: usize) -> Text<String> {
        self.text(&format!("items[{index}].name"))
    }

    fn tag(&self, index: usize, place: usize) -> Text<String> {
        self.text(&format!("items[{index}].tags[{place}].text"))
    }

    fn count(&self, index: usize) -> Text<u32> {
        self.drawn.borrow().counts[&format!("items[{index}].count")].clone()
    }

    /// Key by key, as a person types.
    fn type_text(&mut self, path: &str, text: &str) {
        for end in 1..=text.len() {
            let field = self.text(path);
            self.act(|_, _| field.set_draft(text[..end].to_string()));
        }
    }

    fn type_count(&mut self, index: usize, text: &str) {
        let field = self.count(index);
        self.act(|_, _| field.set_draft(text.to_string()));
    }

    fn names(&mut self) -> Vec<String> {
        let items = self.act(|form, _| form.values().items);
        items.into_iter().map(|item| item.name).collect()
    }

    fn submit(&mut self) -> Result<Data, SubmitError> {
        self.act(|form, _| block_on(form.submit()))
    }

    fn name_errors(&mut self) -> Vec<Vec<FormError>> {
        let names = (0..self.names().len())
            .map(|index| self.name(index))
            .collect::<Vec<_>>();
        self.act(|_, _| names.iter().map(|name| name.meta().errors).collect())
    }
}

type Change = fn(&FormRoot<Data>, &ListHandle<Item, Data>);

/// Changes of a list with the items A, B and C, and what is in it afterwards.
const CHANGES: [(&str, Change, &[&str]); 8] = [
    ("remove", |_, list| drop(list.remove(0)), &["B", "C"]),
    (
        "remove the last",
        |_, list| drop(list.remove(2)),
        &["A", "B"],
    ),
    ("move", |_, list| list.move_item(0, 1), &["B", "A", "C"]),
    ("swap", |_, list| list.swap(0, 2), &["C", "B", "A"]),
    (
        "insert",
        |_, list| list.insert(0, item("N")),
        &["N", "A", "B", "C"],
    ),
    (
        "move and move back before it is drawn",
        |_, list| {
            list.move_item(0, 1);
            list.move_item(0, 1);
        },
        &["A", "B", "C"],
    ),
    (
        "remove through the form",
        |form, _| form.scope().update_value(|data| drop(data.items.remove(0))),
        &["B", "C"],
    ),
    (
        "insert through the form",
        |form, _| {
            form.scope()
                .update_value(|data| data.items.insert(1, item("N")))
        },
        &["A", "N", "B", "C"],
    ),
];

fn item(name: &str) -> Item {
    Item {
        name: name.to_string(),
        count: 5,
        tags: vec![format!("{name}1"), format!("{name}2")],
    }
}

fn place_of(name: &str, items: &[&str]) -> usize {
    items.iter().position(|item| *item == name).unwrap()
}

#[test]
fn what_is_typed_after_a_change_is_saved_in_its_item() {
    for (change, apply, items) in CHANGES {
        for place in 0..items.len() {
            let mut screen = Screen::new(&["A", "B", "C"]);
            screen.act(apply);
            assert_eq!(screen.names(), items, "{change}");

            screen.type_text(&format!("items[{place}].name"), "typed");
            screen.type_text(&format!("items[{place}].tags[1].text"), "tag");
            screen.type_count(place, "42");

            let saved = screen.submit().expect("everything is valid").items;
            for (index, name) in items.iter().enumerate() {
                let mut expected = item(name);
                if index == place {
                    expected.name = "typed".to_string();
                    expected.tags[1] = "tag".to_string();
                    expected.count = 42;
                }
                assert_eq!(saved[index], expected, "{change}, typed into {place}");
            }
            let shown = screen.name(place);
            assert_eq!(screen.act(|_, _| shown.draft()), "typed", "{change}");
        }
    }
}

#[test]
fn an_item_keeps_what_was_typed_and_found_when_the_list_changes() {
    for (change, apply, items) in CHANGES {
        let mut screen = Screen::new(&["A", "B", "C"]);
        // The name of B is missing, and its number is none yet.
        let name = screen.name(1);
        screen.act(|_, _| name.set_draft(String::new()));
        screen.type_count(1, "7x");
        assert!(screen.submit().is_err());
        let tags = screen.act(|_, list| tag_keys(list, 1));

        screen.act(apply);

        let place = place_of("B", items);
        let (count, name) = (screen.count(place), screen.name(place));
        screen.act(|_, _| {
            assert_eq!(count.draft(), "7x", "{change}");
            assert_eq!(count.value(), 5, "{change}");
            assert_eq!(
                count.path(),
                FieldPath::root().child("items").index(place).child("count")
            );
            for meta in [count.meta(), name.meta()] {
                assert_eq!(meta.errors.len(), 1, "{change}: {}", meta.path);
                assert_eq!(meta.errors[0].path.as_ref(), Some(&meta.path), "{change}");
                assert!(meta.touched && meta.dirty, "{change}: {}", meta.path);
            }
        });
        assert_eq!(
            screen.act(|_, list| tag_keys(list, place)),
            tags,
            "{change}"
        );
        for other in (0..items.len()).filter(|other| *other != place) {
            let (count, name) = (screen.count(other), screen.name(other));
            screen.act(|_, _| {
                assert_eq!(count.draft(), "5", "{change}");
                assert!(count.meta().errors.is_empty(), "{change}");
                assert!(name.meta().errors.is_empty(), "{change}");
                assert!(!name.meta().dirty, "{change}: only B was edited");
            });
        }
        assert!(screen.submit().is_err(), "{change}: B is still not valid");

        screen.type_text(&format!("items[{place}].name"), "B");
        screen.type_count(place, "8");
        let saved = screen.submit().expect("everything is valid").items;
        assert_eq!(saved[place].count, 8, "{change}");
    }
}

fn tags_of(scope: &FormScope<Item, Data>) -> ListHandle<String, Data> {
    scope.list(ListSpec::new(
        "tags",
        |item: &Item| item.tags.clone(),
        |item, tags| item.tags = tags,
    ))
}

fn tag_keys(list: &ListHandle<Item, Data>, index: usize) -> Vec<u64> {
    let tags = tags_of(&list.items()[index].scope());
    tags.items().iter().map(ListItemHandle::key).collect()
}

#[test]
fn an_item_that_was_never_edited_is_checked_after_a_change() {
    for (change, apply, items) in CHANGES {
        let mut screen = Screen::new(&["A", "B", ""]);
        screen.act(apply);

        let expected = items.iter().map(|item| *item == "C").collect::<Vec<_>>();
        let refused = screen.submit().is_err();
        assert_eq!(refused, expected.contains(&true), "{change}");

        let marked = screen.name_errors();
        let marked = marked.iter().map(|errors| !errors.is_empty());
        assert_eq!(marked.collect::<Vec<_>>(), expected, "{change}");
    }
}

#[test]
fn a_reset_forgets_added_items_and_brings_removed_ones_back() {
    let resets: [(&str, Change); 4] = [
        ("form", |form, _| form.reset()),
        ("scope", |form, _| form.scope().reset()),
        ("list", |_, list| list.reset()),
        ("new values", |form, _| {
            let items = ["A", "B", "C"].map(item).to_vec();
            form.reset_to(Data { items });
        }),
    ];
    for (reset, apply_reset) in resets {
        for (change, apply, _) in CHANGES {
            for drawn_between in [true, false] {
                let case = format!("{change}, then reset of the {reset}");
                let mut screen = Screen::new(&["A", "B", "C"]);
                screen.type_count(1, "7x");
                let blank = |_: &FormRoot<Data>, list: &ListHandle<Item, Data>| {
                    list.push(Item::default());
                };
                if drawn_between {
                    screen.act(apply);
                    screen.act(blank);
                    assert!(screen.submit().is_err(), "{case}: the added item is blank");
                    screen.act(apply_reset);
                } else {
                    screen.act(|form, list| {
                        apply(form, list);
                        blank(form, list);
                        apply_reset(form, list);
                    });
                }

                let count = screen.count(1);
                assert_eq!(screen.act(|_, _| count.draft()), "5", "{case}");
                screen.act(|form, list| {
                    let meta = list.meta();
                    assert!(!meta.dirty && !meta.touched, "{case}: {meta:?}");
                    assert!(!form.meta().dirty, "{case}");
                });
                let saved = screen.submit().expect("the blank item is gone").items;
                assert_eq!(saved, ["A", "B", "C"].map(item), "{case}");

                for place in 0..3 {
                    screen.type_text(&format!("items[{place}].name"), "typed");
                }
                assert_eq!(screen.names(), ["typed"; 3], "{case}");
            }
        }
    }
}

#[test]
fn an_item_is_compared_with_and_reset_to_its_own_start() {
    for (change, apply, items) in CHANGES {
        let mut screen = Screen::new(&["A", "B", "C"]);
        screen.act(apply);
        for (place, name) in items.iter().enumerate() {
            let field = screen.name(place);
            assert!(!screen.act(|_, _| field.meta().dirty), "{change}: {name}");
            screen.type_text(&format!("items[{place}].name"), "typed");
            assert!(screen.act(|_, _| field.meta().dirty), "{change}: {name}");
            screen.act(|_, _| field.reset());
            assert!(!screen.act(|_, _| field.meta().dirty), "{change}: {name}");
        }
        assert_eq!(screen.names(), items, "{change}");

        // What is saved now is the start of everything that follows.
        screen.act(|form, _| form.commit_current_as_initial());
        assert!(!screen.act(|form, _| form.meta().dirty), "{change}");
        screen.act(|_, list| drop(list.remove(0)));
        screen.act(|form, _| form.reset());
        assert_eq!(screen.names(), items, "{change}");
    }
}

#[test]
fn a_handle_from_before_a_change_belongs_to_its_item() {
    for (change, apply, items) in CHANGES {
        let mut screen = Screen::new(&["A", "B", "C"]);
        let (first, second) = (screen.name(0), screen.name(1));
        let second_item = screen.act(|_, list| list.items().remove(1));
        let place = place_of("B", items);
        screen.act(|form, list| {
            apply(form, list);
            second.set_draft("typed".to_string());
            assert_eq!(second.path().to_string(), format!("items[{place}].name"));
            assert_eq!(second_item.index(), place, "{change}");
            if !items.contains(&"A") {
                first.set_draft("nobody".to_string());
                block_on(first.validate()).expect("there is nothing to check");
            }
        });
        let mut expected = items.to_vec();
        expected[place] = "typed";
        assert_eq!(screen.names(), expected, "{change}");

        screen.act(|_, _| second_item.remove());
        expected.remove(place);
        assert_eq!(screen.names(), expected, "{change}");
        screen.act(|_, _| second_item.remove());
        assert_eq!(screen.names(), expected, "{change}: it is gone already");
    }
}

#[test]
fn a_check_that_ends_after_a_change_is_about_the_item_it_began_with() {
    for (change, apply, items) in CHANGES {
        let mut screen = Screen::new(&["", "", "C"]);
        let (done, pending) = oneshot::channel();
        screen.drawn.borrow_mut().pending = Some(pending.shared());
        let mut check = screen.act(|form, _| {
            let form = form.clone();
            async move { form.validate().await }.boxed_local()
        });
        let mut context = std::task::Context::from_waker(futures::task::noop_waker_ref());
        assert!(screen.act(|_, _| check.as_mut().poll(&mut context).is_pending()));
        screen.act(apply);
        done.send(()).unwrap();
        let errors = screen.act(|_, _| block_on(check)).unwrap_err();

        let expected = items
            .iter()
            .enumerate()
            .filter(|(_, item)| ["A", "B"].contains(item))
            .map(|(place, _)| format!("items[{place}].name"))
            .collect::<Vec<_>>();
        let paths = |errors: &[FormError]| {
            let mut paths = errors
                .iter()
                .map(|error| error.path.as_ref().unwrap().to_string())
                .collect::<Vec<_>>();
            paths.sort();
            paths
        };
        assert_eq!(paths(&errors), expected, "{change}");
        assert_eq!(paths(&screen.name_errors().concat()), expected, "{change}");
        assert!(!screen.act(|form, _| form.meta().validating), "{change}");
    }
}
