use std::{fs, path::Path, time::Instant};

use serde_json::{Value, json};
use tokio::sync::oneshot::{Receiver, error::TryRecvError};

use super::meeting::MeetingView;
use super::meeting_tests::{House, house};
use crate::meeting::{
    guests::{Bed, MAX_WAKES},
    hook::CLAUDE_CODE,
    protocol::Wake,
};

impl House {
    /// A wake hook of a Claude Code session in `folder`, as the pipe would make it.
    fn hook(&self, session: &str, folder: &Path) -> (Bed, Receiver<Wake>) {
        let real = fs::canonicalize(folder).expect("real path");
        self.reception
            .guests
            .lie_down(session, CLAUDE_CODE, real)
            .expect("a bed")
    }

    fn waking(&self, on: bool) {
        self.reception
            .workspace
            .allow_waking(&self.garden.id, on)
            .expect("switch");
    }

    /// Writes as the user, as `chat_write` does, and says how many hooks woke.
    fn user_writes(&self, text: &str) -> usize {
        let workspace = &self.reception.workspace;
        workspace
            .chat_write(&self.garden.id, text, None)
            .expect("post");
        workspace
            .wake_mentioned(&self.reception.guests, &self.garden.id, text, None)
            .expect("wake")
    }

    fn wake_view(&self) -> (bool, Option<i64>, Vec<(String, bool)>) {
        let meeting = super::meeting::Meeting {
            guests: self.reception.guests.clone(),
            helper: None,
        };
        match self
            .reception
            .workspace
            .meeting_view(&meeting)
            .expect("view")
        {
            MeetingView::Ready {
                waking,
                wake_paused_until_ms,
                agents,
                ..
            } => (
                waking,
                wake_paused_until_ms,
                agents
                    .into_iter()
                    .map(|agent| (agent.name, agent.wakeable))
                    .collect(),
            ),
            MeetingView::NoProject => panic!("no project"),
        }
    }
}

fn mentions(posts: &Value) -> Vec<(String, bool)> {
    posts["posts"]
        .as_array()
        .expect("posts")
        .iter()
        .map(|post| {
            let text = post["text"].as_str().expect("text").to_owned();
            (text, post["mentionsYou"].as_bool().expect("mentionsYou"))
        })
        .collect()
}

#[test]
fn a_mention_by_the_user_wakes_the_hook_of_that_agent() {
    let house = house();
    house.waking(true);
    let _claude = house.agent("Claude Code");
    let (_bed, mut woken) = house.hook("session-1", &house.garden.root);

    assert_eq!(house.user_writes("@Claude Code please look at the plan"), 1);
    assert_eq!(woken.try_recv(), Ok(Wake::ByUser));
    // Woken hooks are gone; the next answer of the agent brings a new one.
    assert_eq!(house.user_writes("@Claude Code again"), 0);
}

#[test]
fn nothing_wakes_while_waking_or_agents_are_switched_off() {
    let house = house();
    let _claude = house.agent("Claude Code");
    let (_bed, mut woken) = house.hook("session-1", &house.garden.root);

    assert_eq!(house.user_writes("@Claude Code"), 0);
    assert_eq!(woken.try_recv(), Err(TryRecvError::Empty));

    house.waking(true);
    house
        .reception
        .workspace
        .allow_agents(&house.garden.id, false)
        .expect("off");
    assert_eq!(house.user_writes("@Claude Code"), 0);
    assert_eq!(woken.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn only_a_mentioned_agent_with_a_hook_in_its_folder_wakes() {
    let house = house();
    house.waking(true);
    let _codex = house.agent("Codex");
    let ideas = house.garden.root.join("Ideas");
    let _claude = house.enter("Claude Code", &ideas);
    let (_root_bed, mut in_root) = house.hook("session-1", &house.garden.root);

    // Codex has no hook, and the hook in the project's folder is not Claude Code's.
    assert_eq!(
        house.user_writes("@Codex and Claude Code without a sign"),
        0
    );
    assert_eq!(house.user_writes("@Claude Code"), 0);
    assert_eq!(in_root.try_recv(), Err(TryRecvError::Empty));

    let (_bed, mut in_ideas) = house.hook("session-2", &ideas);
    assert_eq!(house.user_writes("@claude code, your turn"), 1);
    assert_eq!(in_ideas.try_recv(), Ok(Wake::ByUser));
    assert_eq!(in_root.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn a_post_of_an_agent_wakes_another_and_never_itself() {
    let house = house();
    house.waking(true);
    let codex = house.agent("Codex");
    let claude = house.agent("Claude Code");
    let (_bed, mut woken) = house.hook("session-1", &house.garden.root);

    house.done(
        &claude,
        "write_post",
        json!({ "text": "Done, @Claude Code" }),
    );
    assert_eq!(woken.try_recv(), Err(TryRecvError::Empty));

    house.done(
        &codex,
        "write_post",
        json!({ "text": "@Claude Code review it" }),
    );
    assert_eq!(woken.try_recv(), Ok(Wake::ByAgent));
}

#[test]
fn agents_wake_others_only_so_often_and_the_user_always() {
    let house = house();
    house.waking(true);
    let codex = house.agent("Codex");
    let _claude = house.agent("Claude Code");
    for _ in 0..MAX_WAKES - 1 {
        let (_bed, mut woken) = house.hook("session-1", &house.garden.root);
        house.done(&codex, "write_post", json!({ "text": "@Claude Code" }));
        assert_eq!(woken.try_recv(), Ok(Wake::ByAgent));
    }
    assert_eq!(house.wake_view().1, None);
    // The last one that still wakes starts the pause.
    let (bed, mut woken) = house.hook("session-1", &house.garden.root);
    house.done(&codex, "write_post", json!({ "text": "@Claude Code" }));
    assert_eq!(woken.try_recv(), Ok(Wake::ByAgent));
    drop(bed);

    let (_bed, mut woken) = house.hook("session-1", &house.garden.root);
    house.done(&codex, "write_post", json!({ "text": "@Claude Code" }));
    assert_eq!(woken.try_recv(), Err(TryRecvError::Empty));
    let paused = house.wake_view().1.expect("paused");
    let now = super::meeting::millis(std::time::SystemTime::now());
    assert!(paused > now, "{paused} {now}");

    assert_eq!(house.user_writes("@Claude Code"), 1);
    assert_eq!(woken.try_recv(), Ok(Wake::ByUser));
    // The pause counts per project.
    assert!(
        house
            .reception
            .guests
            .may_wake("another project", Instant::now())
    );
}

#[test]
fn read_posts_says_which_posts_mention_the_reader() {
    let house = house();
    let first = house.agent("Codex");
    let second = house.agent("Codex");
    let claude = house.agent("Claude Code");
    house.done(&claude, "write_post", json!({ "text": "@Codex 2 look" }));
    house.done(
        &claude,
        "write_post",
        json!({ "text": "@Claude Code mine" }),
    );
    house.user_writes("@codex too");

    let expected = |second: bool, first: bool| {
        vec![
            ("@Codex 2 look".to_owned(), second),
            ("@Claude Code mine".to_owned(), false),
            ("@codex too".to_owned(), first),
        ]
    };
    let read = |agent| mentions(&house.done(agent, "read_posts", json!({})));
    assert_eq!(read(&second), expected(true, false));
    assert_eq!(read(&first), expected(false, true));
    // Its own post does not mention the writer.
    assert_eq!(read(&claude), expected(false, false));
}

#[test]
fn the_page_shows_the_switch_and_which_agents_can_be_woken() {
    let house = house();
    let _codex = house.agent("Codex");
    let _claude = house.agent("Claude Code");
    assert_eq!(
        house.wake_view(),
        (
            false,
            None,
            vec![
                ("Codex".to_owned(), false),
                ("Claude Code".to_owned(), false)
            ]
        )
    );

    house.waking(true);
    let bed = house.hook("session-1", &house.garden.root);
    assert_eq!(
        house.wake_view(),
        (
            true,
            None,
            vec![
                ("Codex".to_owned(), false),
                ("Claude Code".to_owned(), true)
            ]
        )
    );
    drop(bed);
    assert!(!house.wake_view().2[1].1);
}

#[test]
fn waking_is_switched_only_for_the_open_project() {
    let house = house();
    let workspace = &house.reception.workspace;
    assert!(matches!(
        workspace.allow_waking("another", true),
        Err(super::CommandError::OtherProject)
    ));
}
