//! The graph of a project (M5-001): its notes, the notes links ask for that do not
//! exist yet, its tags, and the tasks that link notes, with one directed edge per
//! pair. Links are resolved exactly as for backlinks and Ctrl + click, so all three
//! agree. Only the cache is read; nothing is written.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::Connection;
use serde::Serialize;

use super::{
    all_stored_links,
    backlinks::project_tags,
    links::{self, NoteSet, Target},
};
use crate::storage::{db::DbError, fs::RelPath};

/// More than this is cut, so the page never gets a graph it cannot draw.
pub const MAX_NODES: usize = 5000;
pub const MAX_EDGES: usize = 20_000;

/// A task as the graph needs it: only tasks that are not in the trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskLinks {
    pub id: String,
    pub title: String,
    /// Note paths as stored with the task; one that is gone becomes a missing node.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "GraphNode.ts"))]
pub enum GraphNode {
    Note {
        path: String,
    },
    /// A note a link asks for that does not exist yet: the path following the link
    /// would create, or the path a task still names.
    Missing {
        path: String,
    },
    /// Spelled as first met in note order; tags are compared without case.
    Tag {
        tag: String,
    },
    Task {
        id: String,
        title: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "GraphEdge.ts"))]
pub struct GraphEdge {
    /// Places in `nodes`.
    pub from: u32,
    pub to: u32,
    /// How many links lead this way; 1 for a tag or a task's note.
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "NoteGraph.ts"))]
pub struct NoteGraph {
    /// Notes by path, then missing notes by path, tags, and tasks in board order.
    pub nodes: Vec<GraphNode>,
    /// Sorted by `from`, then `to`.
    pub edges: Vec<GraphEdge>,
    /// The project has more than the limits; the notes with the most links stayed.
    pub truncated: bool,
    /// Links that fit more than one note; they give no edge.
    pub ambiguous_links: u32,
    /// The tasks could not be read, so the graph has none.
    pub tasks_unreadable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Key {
    /// A place in the note set.
    Note(usize),
    /// Lower-case path.
    Missing(String),
    /// Lower-case tag.
    Tag(String),
    /// A place in the task list.
    Task(usize),
}

/// The graph of the notes in `set`, from the links and tags in the cache, and of
/// `tasks` when they could be read.
pub fn note_graph(
    conn: &Connection,
    set: &NoteSet,
    tasks: Option<&[TaskLinks]>,
) -> Result<NoteGraph, DbError> {
    graph_within(conn, set, tasks, MAX_NODES, MAX_EDGES)
}

pub(super) fn graph_within(
    conn: &Connection,
    set: &NoteSet,
    tasks: Option<&[TaskLinks]>,
    max_nodes: usize,
    max_edges: usize,
) -> Result<NoteGraph, DbError> {
    let paths = set.paths();
    let index_of: HashMap<String, usize> = paths
        .iter()
        .enumerate()
        .map(|(index, path)| (path.to_lowercase(), index))
        .collect();
    let mut missing: BTreeMap<String, String> = BTreeMap::new();
    let mut tags: BTreeMap<String, String> = BTreeMap::new();
    let mut edges: BTreeMap<(Key, Key), u32> = BTreeMap::new();
    let mut ambiguous_links = 0_u32;

    for (source, link) in all_stored_links(conn)? {
        let Some(&from) = index_of.get(&source.to_lowercase()) else {
            continue;
        };
        let Ok(source_path) = RelPath::parse(&source) else {
            continue;
        };
        let to = match links::resolve(&source_path, &link, set) {
            Target::Note { path } => match index_of.get(&path.to_lowercase()) {
                Some(&to) if to != from => Key::Note(to),
                _ => continue,
            },
            Target::Missing { path } => Key::Missing(remember(&mut missing, path)),
            Target::Ambiguous { .. } => {
                ambiguous_links = ambiguous_links.saturating_add(1);
                continue;
            }
            Target::NotNote => continue,
        };
        let count = edges.entry((Key::Note(from), to)).or_insert(0);
        *count = count.saturating_add(1);
    }
    for (tag, sources) in project_tags(conn)? {
        let lower = tag.to_lowercase();
        for source in sources {
            if let Some(&from) = index_of.get(&source.to_lowercase()) {
                tags.entry(lower.clone()).or_insert_with(|| tag.clone());
                edges.insert((Key::Note(from), Key::Tag(lower.clone())), 1);
            }
        }
    }
    for (index, task) in tasks.unwrap_or_default().iter().enumerate() {
        for path in &task.notes {
            let to = match index_of.get(&path.to_lowercase()) {
                Some(&note) => Key::Note(note),
                None => Key::Missing(remember(&mut missing, path.clone())),
            };
            edges.insert((Key::Task(index), to), 1);
        }
    }

    let mut notes: Vec<usize> = (0..paths.len()).collect();
    notes.sort_by(|a, b| {
        paths[*a]
            .to_lowercase()
            .cmp(&paths[*b].to_lowercase())
            .then_with(|| paths[*a].cmp(&paths[*b]))
    });
    let linked_tasks: BTreeSet<usize> = edges
        .keys()
        .filter_map(|(from, _)| match from {
            Key::Task(index) => Some(*index),
            _ => None,
        })
        .collect();
    let mut keys: Vec<Key> = notes.into_iter().map(Key::Note).collect();
    keys.extend(missing.keys().cloned().map(Key::Missing));
    keys.extend(tags.keys().cloned().map(Key::Tag));
    keys.extend(linked_tasks.into_iter().map(Key::Task));

    let truncated = keys.len() > max_nodes || edges.len() > max_edges;
    if truncated {
        let kept = keep_most_linked(&keys, &edges, paths, max_nodes);
        keys.retain(|key| kept.contains(key));
        edges.retain(|(from, to), _| kept.contains(from) && kept.contains(to));
        if edges.len() > max_edges {
            let mut by_count: Vec<((Key, Key), u32)> =
                std::mem::take(&mut edges).into_iter().collect();
            // Stable: equal counts keep their order.
            by_count.sort_by_key(|edge| Reverse(edge.1));
            edges = by_count.into_iter().take(max_edges).collect();
        }
    }

    let place: HashMap<&Key, u32> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| (key, u32::try_from(index).unwrap_or(u32::MAX)))
        .collect();
    let mut graph_edges: Vec<GraphEdge> = edges
        .iter()
        .filter_map(|((from, to), count)| {
            Some(GraphEdge {
                from: *place.get(from)?,
                to: *place.get(to)?,
                count: *count,
            })
        })
        .collect();
    graph_edges.sort_by_key(|edge| (edge.from, edge.to));
    let tasks_unreadable = tasks.is_none();
    let tasks = tasks.unwrap_or_default();
    let nodes = keys
        .iter()
        .map(|key| match key {
            Key::Note(index) => GraphNode::Note {
                path: paths[*index].clone(),
            },
            Key::Missing(lower) => GraphNode::Missing {
                path: missing[lower].clone(),
            },
            Key::Tag(lower) => GraphNode::Tag {
                tag: tags[lower].clone(),
            },
            Key::Task(index) => GraphNode::Task {
                id: tasks[*index].id.clone(),
                title: tasks[*index].title.clone(),
            },
        })
        .collect();
    Ok(NoteGraph {
        nodes,
        edges: graph_edges,
        truncated,
        ambiguous_links,
        tasks_unreadable,
    })
}

/// The lower-case key of a missing path, keeping the spelling first met.
fn remember(missing: &mut BTreeMap<String, String>, path: String) -> String {
    let lower = path.to_lowercase();
    missing.entry(lower.clone()).or_insert(path);
    lower
}

/// The nodes that stay when the graph is too large: notes with the most links first
/// (then by path), then other nodes with the most links that touch a kept note.
fn keep_most_linked(
    keys: &[Key],
    edges: &BTreeMap<(Key, Key), u32>,
    paths: &[String],
    max_nodes: usize,
) -> HashSet<Key> {
    let mut weight: HashMap<&Key, u64> = HashMap::new();
    let mut notes_of: HashMap<&Key, Vec<&Key>> = HashMap::new();
    for ((from, to), count) in edges {
        *weight.entry(from).or_default() += u64::from(*count);
        *weight.entry(to).or_default() += u64::from(*count);
        match (from, to) {
            (Key::Note(_), Key::Note(_)) => {}
            (Key::Note(_), other) => notes_of.entry(other).or_default().push(from),
            (other, Key::Note(_)) => notes_of.entry(other).or_default().push(to),
            _ => {}
        }
    }
    let weight_of = |key: &Key| weight.get(key).copied().unwrap_or(0);
    let path_of = |key: &Key| match key {
        Key::Note(index) => paths[*index].to_lowercase(),
        _ => String::new(),
    };
    let mut notes: Vec<&Key> = keys
        .iter()
        .filter(|key| matches!(key, Key::Note(_)))
        .collect();
    notes.sort_by(|a, b| {
        weight_of(b)
            .cmp(&weight_of(a))
            .then_with(|| path_of(a).cmp(&path_of(b)))
    });
    let mut kept: HashSet<Key> = notes.into_iter().take(max_nodes).cloned().collect();
    let mut others: Vec<&Key> = keys
        .iter()
        .filter(|key| !matches!(key, Key::Note(_)))
        .collect();
    // Stable: equal weights keep the order of `keys`.
    others.sort_by_key(|key| Reverse(weight_of(key)));
    for other in others {
        if kept.len() >= max_nodes {
            break;
        }
        let touches_kept = notes_of
            .get(other)
            .is_some_and(|notes| notes.iter().any(|note| kept.contains(*note)));
        if touches_kept {
            kept.insert(other.clone());
        }
    }
    kept
}
