//! Random changes of a list and of what is typed into it, compared with a plain model.

use super::*;

/// Enough to find every mix-up that single changes do not show, in well under a second.
const RUNS: u64 = 12;
const DRAWINGS: usize = 30;
const MAX_ITEMS: usize = 7;
const MAX_TAGS: usize = 5;

type Id = u64;

#[derive(Clone)]
struct ModelTag {
    id: Id,
    text: String,
}

#[derive(Clone)]
struct ModelItem {
    id: Id,
    name: String,
    count: u32,
    /// Text in the input of the count that is no number.
    not_a_count: Option<String>,
    tags: Vec<ModelTag>,
}

/// What a person expects of the form.
struct Model {
    initial: Vec<ModelItem>,
    now: Vec<ModelItem>,
    last_id: Id,
}

impl Model {
    fn new(items: &[Item]) -> Self {
        let mut model = Self {
            initial: Vec::new(),
            now: Vec::new(),
            last_id: 0,
        };
        model.initial = items.iter().map(|item| model.item(item)).collect();
        model.now = model.initial.clone();
        model
    }

    fn id(&mut self) -> Id {
        self.last_id += 1;
        self.last_id
    }

    fn tag(&mut self, text: &str) -> ModelTag {
        ModelTag {
            id: self.id(),
            text: text.to_string(),
        }
    }

    fn item(&mut self, item: &Item) -> ModelItem {
        ModelItem {
            id: self.id(),
            name: item.name.clone(),
            count: item.count,
            not_a_count: None,
            tags: item.tags.iter().map(|tag| self.tag(tag)).collect(),
        }
    }

    fn get(&mut self, id: Id) -> Option<&mut ModelItem> {
        self.now.iter_mut().find(|item| item.id == id)
    }

    /// Everything is as it was at first. What had been removed is new to the handles from before.
    fn reset(&mut self) {
        let mut initial = std::mem::take(&mut self.initial);
        for item in &mut initial {
            let known = self.now.iter().find(|now| now.id == item.id);
            let known_tags = known
                .iter()
                .flat_map(|item| &item.tags)
                .map(|tag| tag.id)
                .collect::<Vec<_>>();
            if known.is_none() {
                item.id = self.id();
            }
            for tag in &mut item.tags {
                if !known_tags.contains(&tag.id) {
                    tag.id = self.id();
                }
            }
        }
        self.now = initial.clone();
        self.initial = initial;
    }

    fn commit(&mut self) {
        self.initial = self.now.clone();
        for item in &mut self.initial {
            item.not_a_count = None;
        }
    }
}

fn values(items: &[ModelItem]) -> Vec<Item> {
    items
        .iter()
        .map(|item| Item {
            name: item.name.clone(),
            count: item.count,
            tags: item.tags.iter().map(|tag| tag.text.clone()).collect(),
        })
        .collect()
}

/// Always the same numbers for a seed.
struct Random(u64);

impl Random {
    fn new(run: u64) -> Self {
        Self((run + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end.max(1)
    }

    /// One of the last handles that were drawn, so also of what is gone since.
    fn one_of<'a, Handle>(
        &mut self,
        handles: &'a BTreeMap<Id, Handle>,
        last: usize,
    ) -> (Id, &'a Handle) {
        let place = self.below(handles.len().min(last));
        let (id, handle) = handles.iter().nth_back(place).expect("something was drawn");
        (*id, handle)
    }
}

/// The handles of everything that was ever drawn.
#[derive(Default)]
struct Handles {
    items: BTreeMap<Id, ListItemHandle<Item, Data>>,
    names: BTreeMap<Id, Text<String>>,
    counts: BTreeMap<Id, Text<u32>>,
    tag_lists: BTreeMap<Id, ListHandle<String, Data>>,
    tags: BTreeMap<Id, Text<String>>,
}

impl Handles {
    fn collect(&mut self, screen: &mut Screen, items: &[ModelItem]) {
        let handles = screen.act(|_, list| {
            let items = list.items().into_iter();
            items
                .map(|item| (tags_of(&item.scope()), item))
                .collect::<Vec<_>>()
        });
        for (index, (item, (tag_list, handle))) in items.iter().zip(handles).enumerate() {
            self.items.insert(item.id, handle);
            self.names.insert(item.id, screen.name(index));
            self.counts.insert(item.id, screen.count(index));
            self.tag_lists.insert(item.id, tag_list);
            for (place, tag) in item.tags.iter().enumerate() {
                self.tags.insert(tag.id, screen.tag(index, place));
            }
        }
    }
}

/// Do one thing with the form and the model. `number` is used for new texts.
fn change(
    form: &FormRoot<Data>,
    list: &ListHandle<Item, Data>,
    model: &mut Model,
    handles: &Handles,
    random: &mut Random,
    number: u32,
) {
    let len = model.now.len();
    let (from, to) = (random.below(len), random.below(len));
    match random.below(18) {
        0 if len > 0 => {
            list.remove(from);
            model.now.remove(from);
        }
        1 if len > 0 => {
            list.move_item(from, to);
            let item = model.now.remove(from);
            model.now.insert(to, item);
        }
        2 if len > 0 => {
            list.swap(from, to);
            model.now.swap(from, to);
        }
        kind @ (3 | 4) if len < MAX_ITEMS => {
            let new = item(&format!("new{number}"));
            let place = if kind == 3 { from } else { len };
            list.insert(place, new.clone());
            let new = model.item(&new);
            model.now.insert(place, new);
        }
        5 | 6 => {
            let (id, field) = random.one_of(&handles.names, usize::MAX);
            let text = format!("name{number}");
            field.set_draft(text.clone());
            if let Some(item) = model.get(id) {
                item.name = text;
            }
        }
        7 => {
            let (id, field) = random.one_of(&handles.counts, 8);
            field.set_draft(number.to_string());
            if let Some(item) = model.get(id) {
                item.count = number;
                item.not_a_count = None;
            }
        }
        8 => {
            let (id, field) = random.one_of(&handles.counts, 8);
            let text = format!("{number}x");
            field.set_draft(text.clone());
            if let Some(item) = model.get(id) {
                item.not_a_count = Some(text);
            }
        }
        kind @ 9..=11 => change_tags(model, handles, random, kind, number),
        12 => {
            let (id, field) = random.one_of(&handles.tags, 16);
            let text = format!("tag{number}");
            field.set_draft(text.clone());
            let tags = model.now.iter_mut().flat_map(|item| &mut item.tags);
            for tag in tags.filter(|tag| tag.id == id) {
                tag.text = text.clone();
            }
        }
        13 => {
            let (id, item) = random.one_of(&handles.items, 10);
            item.remove();
            model.now.retain(|item| item.id != id);
        }
        14 => match random.below(4) {
            0 => {
                form.reset();
                model.reset();
            }
            1 => {
                list.reset();
                model.reset();
            }
            2 => {
                form.scope().reset();
                model.reset();
            }
            _ => {
                form.commit_current_as_initial();
                model.commit();
            }
        },
        15 if len > 0 => {
            form.scope()
                .update_value(|data| drop(data.items.remove(from)));
            model.now.remove(from);
        }
        16 if len > 0 && len < MAX_ITEMS => {
            let new = item(&format!("other{number}"));
            form.scope()
                .update_value(|data| data.items.insert(from, new.clone()));
            let new = model.item(&new);
            model.now.insert(from, new);
        }
        17 if len > 0 => {
            let id = model.now[from].id;
            let start = model.initial.iter().find(|item| item.id == id);
            if let (Some(start), Some(field)) = (start, handles.names.get(&id)) {
                field.reset();
                model.now[from].name = start.name.clone();
            }
        }
        _ => {}
    }
}

fn change_tags(
    model: &mut Model,
    handles: &Handles,
    random: &mut Random,
    kind: usize,
    number: u32,
) {
    let (id, list) = random.one_of(&handles.tag_lists, 8);
    let new = model.tag(&format!("new{number}"));
    let Some(item) = model.get(id) else {
        list.push("of nobody".to_string());
        return;
    };
    let len = item.tags.len();
    let (from, to) = (random.below(len), random.below(len));
    match kind {
        9 if len > 0 => {
            list.remove(from);
            item.tags.remove(from);
        }
        10 if len > 0 => {
            list.move_item(from, to);
            let tag = item.tags.remove(from);
            item.tags.insert(to, tag);
        }
        _ if len < MAX_TAGS => {
            list.insert(from, new.text.clone());
            item.tags.insert(from, new);
        }
        _ => {}
    }
}

fn compare(screen: &mut Screen, model: &Model) {
    let saved = screen.act(|form, _| form.values().items);
    assert_eq!(saved, values(&model.now));
    let bad = model.now.iter().filter(|item| item.not_a_count.is_some());
    let bad = bad.count();
    for (index, item) in model.now.iter().enumerate() {
        let (name, count) = (screen.name(index), screen.count(index));
        let tags = (0..item.tags.len())
            .map(|place| screen.tag(index, place))
            .collect::<Vec<_>>();
        let start = model.initial.iter().find(|start| start.id == item.id);
        screen.act(|_, _| {
            assert_eq!(name.draft(), item.name, "item {index}");
            let expected = item.not_a_count.clone();
            let expected = expected.unwrap_or_else(|| item.count.to_string());
            assert_eq!(count.draft(), expected, "item {index}");
            for (field, tag) in tags.iter().zip(&item.tags) {
                assert_eq!(field.draft(), tag.text, "item {index}");
            }
            let meta = count.meta();
            assert_eq!(meta.path.to_string(), format!("items[{index}].count"));
            assert_eq!(meta.errors.len(), usize::from(item.not_a_count.is_some()));
            for error in &meta.errors {
                assert_eq!(error.path.as_ref(), Some(&meta.path));
            }
            if let Some(start) = start {
                assert_eq!(name.meta().dirty, start.name != item.name, "item {index}");
            }
        });
    }
    let meta = screen.act(|form, _| form.meta());
    assert_eq!(meta.errors.len(), bad);
    let changed = values(&model.now) != values(&model.initial);
    assert_eq!(meta.dirty, changed || bad > 0);
}

#[test]
fn random_changes_never_mix_up_items() {
    let names = ["A", "B", "C"];
    for run in 0..RUNS {
        let mut random = Random::new(run);
        let mut screen = Screen::new(&names);
        let mut model = Model::new(&names.map(item));
        let mut handles = Handles::default();
        let mut number = 0;
        for drawing in 0..DRAWINGS {
            // Shown when an assertion below fails.
            println!("run {run}, drawing {drawing}");
            handles.collect(&mut screen, &model.now);
            let changes = 1 + random.below(4);
            screen.act(|form, list| {
                for _ in 0..changes {
                    number += 1;
                    change(form, list, &mut model, &handles, &mut random, number);
                }
            });
            compare(&mut screen, &model);
        }
    }
}
