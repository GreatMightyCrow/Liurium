use std::{fs, path::PathBuf, time::Instant};

use tempfile::TempDir;

use super::backlinks::backlinks;
use super::graph::{GraphNode, NoteGraph, TaskLinks, graph_within, note_graph};
use super::links::NoteSet;
use super::refresh;
use crate::storage::{
    db,
    fs::{ProjectRoot, RelPath},
};
use crate::test_support::temp_dir;

const ID: &str = "5c2d1e3f-4a5b-4c6d-9e7f-8091a2b3c4d5";

struct Fixture {
    dir: TempDir,
    project: PathBuf,
    root: ProjectRoot,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = temp_dir();
        let project = dir.path().join("project");
        fs::create_dir_all(&project).expect("project");
        fs::create_dir(dir.path().join("app")).expect("app");
        let root = ProjectRoot::open(&project).expect("root");
        let f = Self { dir, project, root };
        for (rel, text) in files {
            f.write(rel, text);
        }
        f
    }

    fn app(&self) -> PathBuf {
        self.dir.path().join("app")
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.project.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("folders");
        fs::write(path, text).expect("note");
    }

    /// Walks, so the cache holds the files as they are now.
    fn set(&self) -> NoteSet {
        let index = refresh(&self.app(), ID, &self.root).expect("walk");
        NoteSet::new(index.notes.iter().map(|note| note.path.clone()))
    }

    fn graph_within(&self, tasks: Option<&[TaskLinks]>, nodes: usize, edges: usize) -> NoteGraph {
        let set = self.set();
        let cache = db::open_cache(&self.app(), ID).expect("cache");
        graph_within(&cache.connection, &set, tasks, nodes, edges).expect("graph")
    }

    fn graph(&self, tasks: Option<&[TaskLinks]>) -> NoteGraph {
        let set = self.set();
        let cache = db::open_cache(&self.app(), ID).expect("cache");
        note_graph(&cache.connection, &set, tasks).expect("graph")
    }
}

fn name(node: &GraphNode) -> String {
    match node {
        GraphNode::Note { path } => format!("note {path}"),
        GraphNode::Missing { path } => format!("missing {path}"),
        GraphNode::Tag { tag } => format!("tag {tag}"),
        GraphNode::Task { id, title } => format!("task {id} {title}"),
    }
}

fn nodes(graph: &NoteGraph) -> Vec<String> {
    graph.nodes.iter().map(name).collect()
}

/// Each edge as "from -> to xcount", in the graph's order.
fn edges(graph: &NoteGraph) -> Vec<String> {
    graph
        .edges
        .iter()
        .map(|edge| {
            format!(
                "{} -> {} x{}",
                name(&graph.nodes[edge.from as usize]),
                name(&graph.nodes[edge.to as usize]),
                edge.count
            )
        })
        .collect()
}

fn task(id: &str, title: &str, notes: &[&str]) -> TaskLinks {
    TaskLinks {
        id: id.to_owned(),
        title: title.to_owned(),
        notes: notes.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn notes_tags_and_tasks_are_nodes_with_one_edge_per_pair() {
    let f = Fixture::new(&[
        ("Ideas/Plan.md", "# Plan\n\n## Next\n\n#Garden\n"),
        (
            "Home.md",
            "See [[Plan]], [[Plan#Next|next]] and ![[Plan]].\n#garden [[Home]] [Home](Home.md)\n",
        ),
        (
            "Work/Report.md",
            "Back to [plan](../Ideas/Plan.md) and [[Home]].\n",
        ),
        ("Lonely.md", "nothing links here\n"),
    ]);
    let tasks = [
        task("t1", "Water the plants", &["Home.md", "Ideas/plan.md"]),
        task("t2", "No notes", &[]),
    ];

    let graph = f.graph(Some(&tasks));

    assert_eq!(
        nodes(&graph),
        [
            "note Home.md",
            "note Ideas/Plan.md",
            "note Lonely.md",
            "note Work/Report.md",
            "tag garden",
            "task t1 Water the plants",
        ]
    );
    assert_eq!(
        edges(&graph),
        [
            // A link, one to a heading and an embed: one edge, three links; links to
            // the note itself give none.
            "note Home.md -> note Ideas/Plan.md x3",
            "note Home.md -> tag garden x1",
            "note Ideas/Plan.md -> tag garden x1",
            "note Work/Report.md -> note Home.md x1",
            "note Work/Report.md -> note Ideas/Plan.md x1",
            "task t1 Water the plants -> note Home.md x1",
            "task t1 Water the plants -> note Ideas/Plan.md x1",
        ]
    );
    assert!(!graph.truncated);
    assert_eq!(graph.ambiguous_links, 0);
    assert!(!graph.tasks_unreadable);
}

#[test]
fn the_graph_agrees_with_backlinks_for_every_note() {
    let f = Fixture::new(&[
        ("Ideas/Plan.md", "[[Home]] [[Work/Report|r]]\n"),
        ("Home.md", "[[Plan]] [plan](Ideas/Plan.md) [[Report]]\n"),
        (
            "Work/Report.md",
            "[[../Home]] [Home](../Home.md) [[Ideas/Plan#x]]\n",
        ),
        (
            "Work/Sub/Deep.md",
            "[[Report]] [up](../Report.md) ![[Plan]]\n",
        ),
        ("A/Dup.md", "[[Deep]]\n"),
        ("B/Dup.md", "[[Dup]]\n"),
    ]);
    let set = f.set();
    let cache = db::open_cache(&f.app(), ID).expect("cache");
    let graph = note_graph(&cache.connection, &set, None).expect("graph");

    for path in set.paths() {
        let mut from_backlinks: Vec<String> = backlinks(
            &cache.connection,
            &f.root,
            &set,
            &RelPath::parse(path).expect("path"),
        )
        .expect("backlinks")
        .into_iter()
        .map(|source| format!("{} x{}", source.path, source.links.len()))
        .collect();
        from_backlinks.sort();
        let mut from_graph: Vec<String> = graph
            .edges
            .iter()
            .filter(|edge| graph.nodes[edge.to as usize] == GraphNode::Note { path: path.clone() })
            .map(|edge| match &graph.nodes[edge.from as usize] {
                GraphNode::Note { path } => format!("{path} x{}", edge.count),
                other => panic!("{other:?} links a note"),
            })
            .collect();
        from_graph.sort();
        assert_eq!(from_graph, from_backlinks, "links into {path}");
    }
}

#[test]
fn a_missing_note_is_one_node_whatever_its_case_and_an_ambiguous_link_only_counts() {
    let f = Fixture::new(&[
        ("A.md", "[[Nope]] twice: [[Nope]]\n"),
        ("B.md", "[[nope]] and [[Dup]] and [[Dup]]\n"),
        ("X/Dup.md", "x\n"),
        ("Y/Dup.md", "y\n"),
    ]);
    let tasks = [task("t1", "Gone", &["Gone.md", "NOPE.md"])];

    let graph = f.graph(Some(&tasks));

    assert_eq!(
        nodes(&graph),
        [
            "note A.md",
            "note B.md",
            "note X/Dup.md",
            "note Y/Dup.md",
            "missing Gone.md",
            "missing Nope.md",
            "task t1 Gone",
        ]
    );
    assert_eq!(
        edges(&graph),
        [
            "note A.md -> missing Nope.md x2",
            "note B.md -> missing Nope.md x1",
            "task t1 Gone -> missing Gone.md x1",
            "task t1 Gone -> missing Nope.md x1",
        ]
    );
    assert_eq!(graph.ambiguous_links, 2);
}

#[test]
fn links_that_are_no_notes_or_leave_the_project_give_nothing_and_never_panic() {
    let long = "x".repeat(5000);
    let f = Fixture::new(&[(
        "Hostile.md",
        &format!(
            "[[../../Windows/win.ini]] [a](../../outside.md) [b](C:/Windows/x.md) \
             [c](\\\\server\\share\\x.md) [[.liurium/trash/x]] [[.git/config]] \
             [[image.png]] ![[photo.jpg]] [d](https://example.com/x.md) \
             [e](mailto:a@b.c) [[{long}]] [[a\u{0}b]] [[\u{202e}evil]] [[]] [[#]] [[|]]\n"
        ),
    )]);

    let graph = f.graph(None);

    assert!(graph.nodes.contains(&GraphNode::Note {
        path: "Hostile.md".to_owned()
    }));
    for node in &graph.nodes {
        if let GraphNode::Missing { path } = node {
            let parsed = RelPath::parse(path).expect("a missing note stays a path in the project");
            assert!(!path.starts_with('.'), "{path}");
            assert_eq!(parsed.to_string(), *path);
        }
    }
    assert!(
        !graph
            .nodes
            .iter()
            .any(|node| name(node).contains("..") || name(node).contains(':')),
        "{:?}",
        nodes(&graph)
    );
    assert!(graph.tasks_unreadable);
}

#[test]
fn tasks_that_cannot_be_read_leave_the_rest_of_the_graph() {
    let f = Fixture::new(&[("Home.md", "[[Plan]]\n"), ("Plan.md", "x\n")]);

    let graph = f.graph(None);

    assert!(graph.tasks_unreadable);
    assert_eq!(edges(&graph), ["note Home.md -> note Plan.md x1"]);
    let without = f.graph(Some(&[]));
    assert!(!without.tasks_unreadable);
    assert_eq!(without.nodes, graph.nodes);
}

#[test]
fn changes_outside_show_after_the_next_walk() {
    let f = Fixture::new(&[("Home.md", "[[Plan]]\n"), ("Plan.md", "x\n")]);
    assert_eq!(edges(&f.graph(None)), ["note Home.md -> note Plan.md x1"]);

    f.write("Home.md", "now [[New]] #fresh\n");
    fs::remove_file(f.project.join("Plan.md")).expect("delete");

    let graph = f.graph(None);
    assert_eq!(
        nodes(&graph),
        ["note Home.md", "missing New.md", "tag fresh"]
    );
    assert_eq!(
        edges(&graph),
        [
            "note Home.md -> missing New.md x1",
            "note Home.md -> tag fresh x1"
        ]
    );
}

#[test]
fn a_graph_over_the_node_limit_keeps_the_most_linked_notes_and_says_so() {
    let f = Fixture::new(&[
        ("Hub.md", "[[A]] [[B]] [[C]] #big\n"),
        ("A.md", "[[Hub]] [[B]]\n"),
        ("B.md", "[[Hub]]\n"),
        ("C.md", "x\n"),
        ("Alone.md", "#big [[Gone]]\n"),
        ("Zed.md", "nothing\n"),
    ]);
    let tasks = [task("t1", "On C", &["C.md"])];
    let all = f.graph(Some(&tasks));
    assert!(!all.truncated);

    // Notes first: Hub (6 links), A (3), B (3), then Alone before C (2 each, by path).
    let notes_only = f.graph_within(Some(&tasks), 4, 100);
    assert!(notes_only.truncated);
    assert_eq!(
        nodes(&notes_only),
        ["note A.md", "note Alone.md", "note B.md", "note Hub.md"]
    );
    assert_eq!(
        edges(&notes_only),
        [
            "note A.md -> note B.md x1",
            "note A.md -> note Hub.md x1",
            "note B.md -> note Hub.md x1",
            "note Hub.md -> note A.md x1",
            "note Hub.md -> note B.md x1",
        ]
    );

    // Room for one more after the six notes: the tag (2 links) before the missing note
    // and the task (1 each).
    let cut = f.graph_within(Some(&tasks), 7, 100);
    assert!(cut.truncated);
    assert_eq!(
        nodes(&cut),
        [
            "note A.md",
            "note Alone.md",
            "note B.md",
            "note C.md",
            "note Hub.md",
            "note Zed.md",
            "tag big",
        ]
    );
    assert!(edges(&cut).contains(&"note Alone.md -> tag big x1".to_owned()));
}

#[test]
fn a_graph_over_the_edge_limit_keeps_the_heaviest_edges() {
    let f = Fixture::new(&[
        ("A.md", "[[B]] [[B]] [[B]] [[C]] [[D]]\n"),
        ("B.md", "[[C]] [[C]]\n"),
        ("C.md", "x\n"),
        ("D.md", "x\n"),
    ]);

    let cut = f.graph_within(None, 100, 2);

    assert!(cut.truncated);
    assert_eq!(cut.nodes.len(), 4, "every node fits");
    assert_eq!(
        edges(&cut),
        ["note A.md -> note B.md x3", "note B.md -> note C.md x2"]
    );
}

#[test]
fn an_empty_project_has_an_empty_graph() {
    let f = Fixture::new(&[]);

    let graph = f.graph(Some(&[task("t1", "No notes", &[])]));

    assert!(graph.nodes.is_empty());
    assert!(graph.edges.is_empty());
    assert!(!graph.truncated);
}

/// Timing on a made-up large project; run by hand with
/// `cargo test --release graph_timing -- --ignored --nocapture`.
#[test]
#[ignore = "timing, run by hand"]
fn graph_timing() {
    let f = Fixture::new(&[]);
    for n in 0..5000_usize {
        let links: Vec<String> = (1..=8)
            .map(|i| format!("[[{:04}]]", (n * 31 + i * 97) % 5200))
            .collect();
        f.write(
            &format!("notes/{:02}/{n:04}.md", n % 50),
            &format!("# Note {n}\n\n{} #tag{}\n", links.join(" "), n % 40),
        );
    }
    let start = Instant::now();
    let set = f.set();
    println!("walk: {:?}", start.elapsed());
    let cache = db::open_cache(&f.app(), ID).expect("cache");
    let tasks: Vec<TaskLinks> = (0..200)
        .map(|i| {
            task(
                &format!("t{i}"),
                "Task",
                &[&format!("notes/00/{:04}.md", i * 50)],
            )
        })
        .collect();
    let start = Instant::now();
    let graph = note_graph(&cache.connection, &set, Some(&tasks)).expect("graph");
    println!(
        "graph: {:?}; {} nodes, {} edges, truncated {}",
        start.elapsed(),
        graph.nodes.len(),
        graph.edges.len(),
        graph.truncated
    );
    let json = serde_json::to_string(&graph).expect("json");
    println!("as JSON: {} bytes", json.len());
}
