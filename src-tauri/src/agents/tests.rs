use std::{
    sync::{atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

use super::{
    fake::{Control, Fake, change, file_change, read, request},
    provider::{
        AgentEvent, Answer, Availability, FileChange, Level, Look, Outcome, Reply, Tool, Turn,
    },
    session::{
        ENDED_KEPT, End, Entry, Failure, MAX_ENTRIES, MAX_KEPT, MAX_MESSAGE, MAX_QUESTIONS,
        MAX_SESSIONS, MAX_TEXT, MAX_TOOL, NotAnswered, NotSaid, OnlyDown, Patience, Phase, Refusal,
        Session, Sessions, StartRefused, View,
    },
};

const LONG: Duration = Duration::from_secs(20);

/// Waits until the session looks as asked for.
fn until(session: &Session, what: impl Fn(&View) -> bool) -> View {
    let started = Instant::now();
    loop {
        let view = session.view(0);
        if what(&view) {
            return view;
        }
        assert!(started.elapsed() < LONG, "stuck in {:?}", view.phase);
        session.wait(view.revision, Duration::from_secs(1));
    }
}

fn until_ended(session: &Session) -> View {
    until(session, |view| matches!(view.phase, Phase::Ended(_)))
}

fn run(level: Level, script: impl Fn(Control) + Send + Sync + 'static) -> Session {
    Sessions::default()
        .start(&Fake::new(script), &request(level))
        .expect("started")
}

fn texts(view: &View) -> Vec<&str> {
    view.entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_agent_starts_speaks_and_finishes() {
    let fake = Fake::new(|agent| {
        agent.started();
        agent.text("one");
        agent.text("two");
        agent.ended(true);
    });
    let session = Sessions::default()
        .start(&fake, &request(Level::ReadOnly))
        .expect("started");

    let view = until_ended(&session);

    assert_eq!(view.phase, Phase::Ended(End::Finished));
    assert_eq!(texts(&view), ["one", "two"]);
    // Ended by itself, and still everything it started is ended.
    assert_eq!(fake.stops.load(Ordering::SeqCst), 0);
    assert_eq!(fake.kills.load(Ordering::SeqCst), 1);
}

#[test]
fn a_missing_prerequisite_is_named_and_nothing_starts() {
    for missing in [
        Availability::NotInstalled,
        Availability::TooOld,
        Availability::NotSignedIn,
        Availability::CheckFailed,
    ] {
        let sessions = Sessions::default();
        let refused = sessions
            .start(&Fake::missing(missing), &request(Level::ReadOnly))
            .err();
        assert_eq!(refused, Some(StartRefused::Unavailable(missing)));
        assert!(sessions.all().is_empty());
    }
}

#[test]
fn a_program_that_cannot_start_leaves_no_session_and_no_place_taken() {
    let sessions = Sessions::default();
    let edit = request(Level::EditFreely);
    for _ in 0..=MAX_SESSIONS {
        let refused = sessions.start(&Fake::unstartable(), &edit).err();
        assert_eq!(refused, Some(StartRefused::NotStarted));
    }
    assert!(sessions.all().is_empty());
    assert!(sessions.start(&Fake::idle(), &edit).is_ok());
}

#[test]
fn every_call_is_a_question_at_every_level_and_gets_the_users_answer() {
    for level in [Level::ReadOnly, Level::EditWithApproval, Level::EditFreely] {
        for answer in [Answer::Yes, Answer::No] {
            let (report, heard) = mpsc::channel();
            let session = run(level, move |agent| {
                agent.started();
                let answer = agent.call(read("Plan.md")).recv().expect("answer");
                report.send(answer).expect("sent");
                agent.ended(true);
            });

            let view = until(&session, |view| view.phase == Phase::Waiting);
            assert_eq!(view.questions.len(), 1);
            assert_eq!(view.questions[0].tool, read("Plan.md"));
            let question = view.questions[0].id;
            assert_eq!(session.answer(question, answer), Ok(()));

            assert_eq!(heard.recv_timeout(LONG), Ok(answer));
            let view = until_ended(&session);
            assert_eq!(
                view.entries[1..],
                [
                    Entry::Asked {
                        question,
                        target: "Plan.md".to_owned()
                    },
                    Entry::Answered { question, answer },
                ]
            );
        }
    }
}

#[test]
fn an_answer_counts_once_and_only_for_an_open_question_of_its_session() {
    let sessions = Sessions::default();
    let start = || {
        let (report, heard) = mpsc::channel();
        let fake = Fake::new(move |agent| {
            agent.started();
            report.send(agent.call(read("a.md"))).expect("sent");
            agent.until_stopped();
        });
        let session = sessions
            .start(&fake, &request(Level::ReadOnly))
            .expect("started");
        let answer = heard.recv_timeout(LONG).expect("asked");
        (session, answer)
    };
    let (first, first_answer) = start();
    let (second, second_answer) = start();
    assert_ne!(first.id(), second.id());
    let question = first.view(0).questions[0].id;

    assert_eq!(first.answer(question, Answer::Yes), Ok(()));
    assert_eq!(
        first.answer(question, Answer::Yes),
        Err(NotAnswered::NotOpen)
    );

    assert_eq!(first_answer.recv_timeout(LONG), Ok(Answer::Yes));
    assert!(second_answer.try_recv().is_err(), "the other one waits on");
    assert_eq!(second.view(0).phase, Phase::Waiting);

    second.stop();
    assert_eq!(second_answer.recv_timeout(LONG), Ok(Answer::No));
    assert_eq!(
        second.answer(question, Answer::Yes),
        Err(NotAnswered::NotOpen)
    );
    until_ended(&second);
    assert_eq!(
        second.answer(question, Answer::Yes),
        Err(NotAnswered::NotOpen)
    );
}

#[test]
fn unknown_tools_and_changes_at_read_only_are_refused_without_asking() {
    let (report, heard) = mpsc::channel();
    let session = run(Level::ReadOnly, move |agent| {
        agent.started();
        let bash = Tool::Unknown {
            name: "Bash".to_owned(),
        };
        for tool in [bash, change("Plan.md")] {
            let answer = agent.call(tool).recv().expect("answer");
            report.send(answer).expect("sent");
        }
        agent.ended(true);
    });

    let view = until_ended(&session);

    assert_eq!(heard.iter().collect::<Vec<_>>(), [Answer::No, Answer::No]);
    assert_eq!(
        view.entries[1..],
        [
            Entry::Refused {
                target: "Bash".to_owned(),
                reason: Refusal::UnknownTool
            },
            Entry::Refused {
                target: "Plan.md".to_owned(),
                reason: Refusal::Level
            },
        ]
    );
}

#[test]
fn unknown_tools_are_refused_at_every_level() {
    for level in [Level::EditWithApproval, Level::EditFreely] {
        let session = run(level, |agent| {
            agent.started();
            let call = agent.call(Tool::Unknown {
                name: "Bash".to_owned(),
            });
            agent.ended(call.recv() == Ok(Answer::No));
        });
        assert_eq!(until_ended(&session).phase, Phase::Ended(End::Finished));
    }
}

#[test]
fn a_level_only_goes_down_and_takes_the_open_changes_with_it() {
    let (report, heard) = mpsc::channel();
    let session = run(Level::EditWithApproval, move |agent| {
        agent.started();
        let calls = (agent.call(change("a.md")), agent.call(read("b.md")));
        report.send(calls).expect("sent");
        agent.until_stopped();
    });
    let (change_answer, read_answer) = heard.recv_timeout(LONG).expect("asked");

    assert_eq!(session.lower(Level::EditFreely), Err(OnlyDown));
    assert_eq!(session.view(0).level, Level::EditWithApproval);
    assert_eq!(session.view(0).questions.len(), 2);

    assert_eq!(session.lower(Level::ReadOnly), Ok(()));
    assert_eq!(change_answer.recv_timeout(LONG), Ok(Answer::No));
    assert!(read_answer.try_recv().is_err(), "reading stays open");
    let view = session.view(0);
    assert_eq!(view.level, Level::ReadOnly);
    assert_eq!(view.questions.len(), 1);
    assert_eq!(view.questions[0].tool, read("b.md"));

    assert_eq!(session.lower(Level::EditWithApproval), Err(OnlyDown));
    session.stop();
}

#[test]
fn stopping_asks_first_and_refuses_what_is_open() {
    let (report, heard) = mpsc::channel();
    let fake = Fake::new(move |agent| {
        agent.started();
        report.send(agent.call(read("a.md"))).expect("sent");
        agent.until_stopped();
        agent.text("too late");
        report.send(agent.call(read("b.md"))).expect("sent");
        agent.ended(true);
    });
    let session = Sessions::default()
        .start(&fake, &request(Level::ReadOnly))
        .expect("started");
    let answer = heard.recv_timeout(LONG).expect("asked");

    session.stop();

    assert_eq!(answer.recv_timeout(LONG), Ok(Answer::No));
    let late = heard.recv_timeout(LONG).expect("asked again");
    assert_eq!(late.recv_timeout(LONG), Ok(Answer::No));
    let view = until_ended(&session);
    assert_eq!(view.phase, Phase::Ended(End::Stopped));
    assert!(view.questions.is_empty());
    assert!(texts(&view).is_empty());
    assert_eq!(fake.stops.load(Ordering::SeqCst), 1);
    assert_eq!(fake.kills.load(Ordering::SeqCst), 1);
}

#[test]
fn a_question_cannot_be_allowed_while_the_agent_is_still_stopping() {
    let (report, heard) = mpsc::channel();
    let patience = Patience {
        stop: Duration::from_secs(2),
        ..Patience::default()
    };
    let fake = Fake::new(move |agent| {
        agent.started();
        report.send(agent.call(change("a.md"))).expect("sent");
        agent.until_killed();
    });
    let session = Sessions::with_patience(patience)
        .start(&fake, &request(Level::EditWithApproval))
        .expect("started");
    let answer = heard.recv_timeout(LONG).expect("asked");
    let question = session.view(0).questions[0].id;

    session.stop();

    assert_eq!(
        session.answer(question, Answer::Yes),
        Err(NotAnswered::NotOpen)
    );
    assert_eq!(answer.try_recv(), Ok(Answer::No));
    assert_eq!(session.view(0).phase, Phase::Stopping);
}

const SHORT: Patience = Patience {
    start: Duration::from_millis(100),
    stop: Duration::from_millis(100),
    answer: Duration::from_secs(60),
};

#[test]
fn an_agent_that_ignores_the_stop_is_killed_in_time() {
    let fake = Fake::new(|agent| {
        agent.started();
        agent.until_killed();
    });
    let session = Sessions::with_patience(SHORT)
        .start(&fake, &request(Level::ReadOnly))
        .expect("started");
    until(&session, |view| view.phase == Phase::Running);

    session.stop();
    assert_eq!(session.view(0).phase, Phase::Stopping);
    let view = until_ended(&session);

    assert_eq!(view.phase, Phase::Ended(End::Stopped));
    assert_eq!(fake.kills.load(Ordering::SeqCst), 1);
}

#[test]
fn an_agent_without_a_sign_of_life_fails_and_what_it_said_does_not_count() {
    let fake = Fake::new(|agent| {
        agent.text("not started yet");
        assert_eq!(agent.call(read("a.md")).recv(), Ok(Answer::No));
        agent.until_killed();
        agent.started();
    });
    let session = Sessions::with_patience(SHORT)
        .start(&fake, &request(Level::ReadOnly))
        .expect("started");

    let view = until_ended(&session);

    assert_eq!(view.phase, Phase::Ended(End::Failed(Failure::NoStart)));
    // Only what the user wrote.
    assert_eq!(view.entries.len(), 1);
    assert_eq!(fake.kills.load(Ordering::SeqCst), 1);
}

#[test]
fn a_silent_agent_that_started_is_not_ended() {
    let session = Sessions::with_patience(SHORT)
        .start(&Fake::idle(), &request(Level::ReadOnly))
        .expect("started");
    std::thread::sleep(SHORT.start * 4);
    assert_eq!(session.view(0).phase, Phase::Running);
    session.stop();
}

#[test]
fn a_crash_ends_the_session_and_refuses_what_is_open() {
    let (report, heard) = mpsc::channel();
    let fake = Fake::new(move |agent| {
        agent.started();
        report.send(agent.call(change("a.md"))).expect("sent");
        // Gone without a word.
    });
    let session = Sessions::default()
        .start(&fake, &request(Level::EditWithApproval))
        .expect("started");

    let view = until_ended(&session);

    assert_eq!(view.phase, Phase::Ended(End::Failed(Failure::Crashed)));
    assert!(view.questions.is_empty());
    let answer = heard.recv_timeout(LONG).expect("asked");
    assert_eq!(answer.recv_timeout(LONG), Ok(Answer::No));
    assert_eq!(fake.kills.load(Ordering::SeqCst), 1);
}

#[test]
fn a_reported_failure_and_an_end_without_a_start_are_no_success() {
    let failed = run(Level::ReadOnly, |agent| {
        agent.started();
        agent.ended(false);
        // The first end counts.
        agent.ended(true);
    });
    assert_eq!(
        until_ended(&failed).phase,
        Phase::Ended(End::Failed(Failure::Reported))
    );
    let unstarted = run(Level::ReadOnly, |agent| agent.ended(true));
    assert_eq!(
        until_ended(&unstarted).phase,
        Phase::Ended(End::Failed(Failure::NoStart))
    );
}

#[test]
fn a_flood_of_lines_keeps_the_newest_and_counts_the_rest() {
    let extra = 500;
    let session = run(Level::ReadOnly, move |agent| {
        agent.started();
        for line in 0..MAX_ENTRIES + extra {
            agent.text(&line.to_string());
        }
        agent.ended(true);
    });

    let view = until_ended(&session);

    assert_eq!(view.entries.len(), MAX_ENTRIES);
    // And the user's own message, which came first.
    assert_eq!(view.dropped, extra as u64 + 1);
    assert_eq!(view.seen, (MAX_ENTRIES + extra) as u64 + 1);
    assert_eq!(texts(&view)[0], extra.to_string());
    // Asking again gives only what is new.
    assert!(session.view(view.seen).entries.is_empty());
    assert_eq!(session.view(view.seen - 3).entries.len(), 3);
    assert_eq!(session.view(u64::MAX).entries.len(), 0);
}

#[test]
fn large_texts_are_cut_between_characters_and_the_whole_stays_bounded() {
    let session = run(Level::ReadOnly, |agent| {
        agent.started();
        // Three bytes each, so the limit falls inside a character.
        let large = "€".repeat(MAX_TEXT);
        for _ in 0..100 {
            agent.text(&large);
        }
        agent.ended(true);
    });

    let view = until_ended(&session);

    let total: usize = texts(&view).iter().map(|text| text.len()).sum();
    assert!(total <= MAX_KEPT, "{total}");
    assert!(view.dropped > 0);
    for entry in &view.entries {
        let Entry::Text { text, cut } = entry else {
            panic!("only text was sent");
        };
        assert!(*cut && text.len() <= MAX_TEXT && text.len() > MAX_TEXT - 3);
    }
}

#[test]
fn a_call_too_large_to_show_is_refused_and_one_at_the_limit_is_shown_whole() {
    let sized = |length: usize| Tool::Change(file_change("", &"x".repeat(length)));
    let session = run(Level::EditWithApproval, move |agent| {
        agent.started();
        assert_eq!(agent.call(sized(MAX_TOOL + 1)).recv(), Ok(Answer::No));
        let _open = agent.call(sized(MAX_TOOL));
        agent.until_stopped();
    });

    let view = until(&session, |view| view.phase == Phase::Waiting);

    assert_eq!(view.questions.len(), 1);
    assert_eq!(view.questions[0].tool, sized(MAX_TOOL));
    assert_eq!(
        view.entries[1],
        Entry::Refused {
            target: String::new(),
            reason: Refusal::TooLarge
        }
    );
    session.stop();
}

#[test]
fn a_flood_of_questions_ends_the_session() {
    let (report, heard) = mpsc::channel();
    let session = run(Level::ReadOnly, move |agent| {
        agent.started();
        let calls: Vec<_> = (0..=MAX_QUESTIONS)
            .map(|file| agent.call(read(&file.to_string())))
            .collect();
        report.send(calls).expect("sent");
        agent.until_killed();
    });

    let view = until_ended(&session);

    assert_eq!(
        view.phase,
        Phase::Ended(End::Failed(Failure::TooManyQuestions))
    );
    for answer in heard.recv_timeout(LONG).expect("asked") {
        assert_eq!(answer.recv_timeout(LONG), Ok(Answer::No));
    }
}

#[test]
fn three_sessions_run_at_once_and_only_one_may_edit() {
    let sessions = Sessions::with_patience(SHORT);
    let start = |level| sessions.start(&Fake::idle(), &request(level));

    let editor = start(Level::EditWithApproval).expect("first editor");
    for level in [Level::EditWithApproval, Level::EditFreely] {
        assert_eq!(start(level).err(), Some(StartRefused::AlreadyEditing));
    }
    // A change allowed before may still be on its way, so the place stays taken.
    assert_eq!(editor.lower(Level::ReadOnly), Ok(()));
    assert_eq!(
        start(Level::EditFreely).err(),
        Some(StartRefused::AlreadyEditing)
    );

    for _ in 1..MAX_SESSIONS {
        assert!(start(Level::ReadOnly).is_ok());
    }
    assert_eq!(
        start(Level::ReadOnly).err(),
        Some(StartRefused::TooManySessions)
    );

    editor.stop();
    until_ended(&editor);
    assert!(start(Level::EditFreely).is_ok());
    for session in sessions.all() {
        session.stop();
    }
}

#[test]
fn a_stopping_editor_keeps_its_place_until_nothing_of_it_runs() {
    let patience = Patience {
        stop: Duration::from_millis(500),
        ..SHORT
    };
    let sessions = Sessions::with_patience(patience);
    let stubborn = Fake::new(|agent| {
        agent.started();
        agent.until_killed();
    });
    let edit = request(Level::EditFreely);
    let editor = sessions.start(&stubborn, &edit).expect("started");
    until(&editor, |view| view.phase == Phase::Running);

    editor.stop();

    let refused = sessions.start(&Fake::idle(), &edit).err();
    assert_eq!(refused, Some(StartRefused::AlreadyEditing));
    until_ended(&editor);
    assert!(sessions.start(&Fake::idle(), &edit).is_ok());
}

#[test]
fn starts_at_the_same_moment_do_not_share_the_one_editing_place() {
    let sessions = Sessions::default();
    let starts: Vec<_> = (0..8)
        .map(|_| {
            let sessions = sessions.clone();
            std::thread::spawn(move || {
                sessions
                    .start(&Fake::idle(), &request(Level::EditFreely))
                    .is_ok()
            })
        })
        .collect();
    let started = starts
        .into_iter()
        .map(|start| start.join().expect("joined"))
        .filter(|started| *started)
        .count();
    assert_eq!(started, 1);
}

#[test]
fn ended_sessions_stay_readable_until_enough_newer_ones_ended() {
    let sessions = Sessions::default();
    let mut ids = Vec::new();
    for _ in 0..ENDED_KEPT + 3 {
        let session = sessions
            .start(
                &Fake::new(|agent| {
                    agent.started();
                    agent.ended(true);
                }),
                &request(Level::ReadOnly),
            )
            .expect("started");
        until_ended(&session);
        ids.push(session.id());
    }
    // The last start made room before the last session ended.
    let kept: Vec<_> = sessions.all().iter().map(Session::id).collect();
    assert_eq!(kept, ids[2..]);
    assert!(sessions.get(ids[0]).is_none());
    assert!(sessions.get(ids[5]).is_some());
}

#[test]
fn a_waiting_page_hears_of_a_change_at_once_and_gives_up_after_its_time() {
    let session = run(Level::ReadOnly, |agent| {
        agent.started();
        agent.until_stopped();
    });
    let seen = until(&session, |view| view.phase == Phase::Running).revision;
    assert_eq!(session.wait(seen, Duration::from_millis(20)), seen);
    // What is refused changes nothing, so it wakes nobody.
    assert_eq!(session.lower(Level::EditFreely), Err(OnlyDown));
    assert_eq!(session.wait(seen, Duration::ZERO), seen);
    let other = session.clone();
    let waiting = std::thread::spawn(move || other.wait(seen, LONG));
    std::thread::sleep(Duration::from_millis(50));
    session.stop();
    assert!(waiting.join().expect("joined") > seen);
}

#[test]
fn a_lost_reply_says_no_and_a_sent_one_speaks_once() {
    let (carry, heard) = mpsc::channel();
    let other = carry.clone();
    drop(Reply::new(move |answer| carry.send(answer).expect("sent")));
    Reply::new(move |answer| other.send(answer).expect("sent")).send(Answer::Yes);
    assert_eq!(heard.iter().collect::<Vec<_>>(), [Answer::No, Answer::Yes]);
}

#[test]
fn the_user_writes_on_once_the_agent_has_answered() {
    let session = run(Level::ReadOnly, |agent| {
        agent.started();
        agent.turn(Turn::Done);
        let heard = agent.heard();
        agent.text(&format!("heard {heard}"));
        agent.turn(Turn::Limit);
        agent.until_stopped();
    });
    until(&session, |view| view.phase == Phase::YourTurn);

    session.say("go on").expect("said");
    let view = until(&session, |view| {
        view.phase == Phase::YourTurn && view.entries.len() == 4
    });

    let you = |text: &str| Entry::You {
        text: text.to_owned(),
    };
    assert_eq!(
        view.entries,
        [
            you("Say hello."),
            you("go on"),
            Entry::Text {
                text: "heard go on".to_owned(),
                cut: false
            },
            Entry::CutShort(Turn::Limit),
        ]
    );
    session.stop();
    assert_eq!(until_ended(&session).phase, Phase::Ended(End::Stopped));
}

#[test]
fn a_message_is_taken_only_in_turn_and_only_within_its_size() {
    let session = run(Level::ReadOnly, |agent| {
        agent.started();
        agent.heard();
        agent.until_stopped();
    });
    until(&session, |view| view.phase == Phase::Running);
    assert_eq!(session.say("too early"), Err(NotSaid::NotYourTurn));
    assert_eq!(session.say(" \n"), Err(NotSaid::Message));
    assert_eq!(
        session.say(&"x".repeat(MAX_MESSAGE + 1)),
        Err(NotSaid::Message)
    );
    session.stop();
    until_ended(&session);
    assert_eq!(session.say("too late"), Err(NotSaid::NotYourTurn));

    for prompt in [String::new(), "x".repeat(MAX_MESSAGE + 1)] {
        let mut asked = request(Level::ReadOnly);
        asked.prompt = prompt;
        assert_eq!(
            Sessions::default().start(&Fake::idle(), &asked).err(),
            Some(StartRefused::Message)
        );
    }
}

#[test]
fn control_characters_of_a_terminal_do_not_reach_the_page() {
    let session = run(Level::ReadOnly, |agent| {
        agent.started();
        agent.text("one\u{1b}[31mtwo\u{7}\r\n\tthree\u{9b}");
        agent.send(AgentEvent::Looked {
            look: Look::Read,
            target: "a\u{1b}]0;x\u{7}.md".to_owned(),
            outcome: Outcome::Refused,
        });
        agent.turn(Turn::Done);
        agent.until_stopped();
    });

    let view = until(&session, |view| view.phase == Phase::YourTurn);

    assert_eq!(texts(&view), ["one[31mtwo\n\tthree"]);
    assert!(view.entries.contains(&Entry::Looked {
        look: Look::Read,
        target: "a]0;x.md".to_owned(),
        outcome: Outcome::Refused,
    }));
    session.stop();
}

fn sensitive(target: &str) -> Tool {
    Tool::Change(FileChange {
        sensitive: true,
        ..file_change(target, "x")
    })
}

fn not_restorable(target: &str) -> Tool {
    Tool::Change(FileChange {
        restorable: false,
        ..file_change(target, "x")
    })
}

/// Calls each tool in turn and reports every answer.
fn calling(level: Level, tools: Vec<Tool>) -> (Session, mpsc::Receiver<Answer>) {
    let (report, heard) = mpsc::channel();
    let tools = std::sync::Mutex::new(Some(tools));
    let session = run(level, move |agent| {
        agent.started();
        let tools = tools.lock().expect("tools").take().unwrap_or_default();
        for tool in tools {
            let answer = agent.call(tool).recv().expect("answer");
            report.send(answer).expect("sent");
        }
        agent.until_stopped();
    });
    (session, heard)
}

fn answer_open(session: &Session, answer: Answer) -> Result<(), NotAnswered> {
    let view = until(session, |view| view.phase == Phase::Waiting);
    session.answer(view.questions[0].id, answer)
}

#[test]
fn edit_freely_changes_ordinary_files_without_asking() {
    let (session, heard) = calling(Level::EditFreely, vec![change("src/a.rs")]);

    assert_eq!(heard.recv_timeout(LONG), Ok(Answer::Yes));
    let view = session.view(0);
    assert!(view.questions.is_empty());
    assert!(
        !view
            .entries
            .iter()
            .any(|entry| matches!(entry, Entry::Asked { .. }))
    );
    session.stop();
}

#[test]
fn files_that_run_by_themselves_and_changes_that_cannot_be_undone_are_always_asked() {
    for level in [Level::EditWithApproval, Level::EditFreely] {
        let (session, heard) = calling(
            level,
            vec![sensitive("package.json"), not_restorable("big.txt")],
        );

        assert_eq!(answer_open(&session, Answer::Yes), Ok(()));
        assert_eq!(heard.recv_timeout(LONG), Ok(Answer::Yes));
        assert_eq!(answer_open(&session, Answer::No), Ok(()));
        assert_eq!(heard.recv_timeout(LONG), Ok(Answer::No));
        session.stop();
    }
}

#[test]
fn allow_this_file_holds_for_that_file_alone_and_never_for_one_that_runs_by_itself() {
    let tools = vec![
        change("src/a.rs"),
        Tool::Change(file_change("SRC/A.rs", "again")),
        change("src/b.rs"),
        sensitive(".github/ci.yml"),
    ];
    let (session, heard) = calling(Level::EditWithApproval, tools);

    assert_eq!(answer_open(&session, Answer::YesForFile), Ok(()));
    assert_eq!(heard.recv_timeout(LONG), Ok(Answer::YesForFile));
    // The same file under another case of its name: the key is the same.
    assert_eq!(heard.recv_timeout(LONG), Ok(Answer::Yes));
    // Another file is asked.
    let view = until(&session, |view| view.phase == Phase::Waiting);
    assert_eq!(view.questions[0].tool, change("src/b.rs"));
    assert_eq!(answer_open(&session, Answer::Yes), Ok(()));
    assert_eq!(heard.recv_timeout(LONG), Ok(Answer::Yes));
    // A file that runs by itself never gets it, and the question stays open.
    assert_eq!(
        answer_open(&session, Answer::YesForFile),
        Err(NotAnswered::NotForFile)
    );
    assert_eq!(session.view(0).questions.len(), 1);
    assert_eq!(answer_open(&session, Answer::No), Ok(()));
    assert_eq!(heard.recv_timeout(LONG), Ok(Answer::No));
    session.stop();
}

#[test]
fn allow_this_file_is_only_for_changes() {
    let (session, heard) = calling(Level::EditWithApproval, vec![read("a.md")]);

    assert_eq!(
        answer_open(&session, Answer::YesForFile),
        Err(NotAnswered::NotForFile)
    );
    assert_eq!(answer_open(&session, Answer::Yes), Ok(()));
    assert_eq!(heard.recv_timeout(LONG), Ok(Answer::Yes));
    session.stop();
}

#[test]
fn a_question_nobody_answers_counts_as_no_after_a_while() {
    let patience = Patience {
        answer: Duration::from_millis(300),
        ..SHORT
    };
    let (report, heard) = mpsc::channel();
    let fake = Fake::new(move |agent| {
        agent.started();
        report.send(agent.call(change("a.md"))).expect("sent");
        agent.until_stopped();
    });
    let session = Sessions::with_patience(patience)
        .start(&fake, &request(Level::EditWithApproval))
        .expect("started");
    let answer = heard.recv_timeout(LONG).expect("asked");
    let question = until(&session, |view| view.phase == Phase::Waiting).questions[0].id;

    assert_eq!(answer.recv_timeout(LONG), Ok(Answer::No));
    let view = until(&session, |view| view.questions.is_empty());
    assert!(view.entries.contains(&Entry::Unanswered { question }));
    assert_eq!(
        session.answer(question, Answer::Yes),
        Err(NotAnswered::NotOpen)
    );
    session.stop();
}

#[test]
fn going_down_from_edit_freely_asks_again() {
    let (report, heard) = mpsc::channel();
    let (go, going) = mpsc::channel::<()>();
    let going = std::sync::Mutex::new(going);
    let session = run(Level::EditFreely, move |agent| {
        agent.started();
        report
            .send(agent.call(change("a.rs")).recv())
            .expect("sent");
        going.lock().expect("go").recv().expect("go on");
        report
            .send(agent.call(change("a.rs")).recv())
            .expect("sent");
        agent.until_stopped();
    });
    assert_eq!(heard.recv_timeout(LONG), Ok(Ok(Answer::Yes)));

    assert_eq!(session.lower(Level::EditWithApproval), Ok(()));
    go.send(()).expect("go");

    assert_eq!(answer_open(&session, Answer::No), Ok(()));
    assert_eq!(heard.recv_timeout(LONG), Ok(Ok(Answer::No)));
    session.stop();
}
