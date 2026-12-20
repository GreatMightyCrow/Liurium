//! What agents' sessions can see, with the forms of T2, T3, and T4 of the Agent Threat
//! Model. The needle stands in every file, so a leak shows in any answer.

use std::{process::Command, time::Duration};

use tempfile::TempDir;

use super::{agent::*, *};
use crate::test_support::{junction, temp_dir};

const MAX: u64 = 1024 * 1024;
const NEEDLE: &str = "needle";

const SECRETS: [&str; 24] = [
    ".env",
    ".env.local",
    "sub/.ENV",
    "cert.pem",
    "server.key",
    "a.pfx",
    "a.p12",
    "id_rsa",
    "id_rsa.pub",
    "id_ed25519",
    "pass.kdbx",
    ".netrc",
    ".npmrc",
    "sub/.npmrc",
    ".git-credentials",
    ".pypirc",
    "prod.tfvars",
    ".ssh/config",
    ".aws/credentials",
    ".git/config",
    "sub/.git/config",
    ".liurium/project.db",
    ".LIURIUM2/../.liurium/trash/old.md",
    ".env.d/one",
];

struct Fixture {
    _dir: TempDir,
    project: PathBuf,
    outside: PathBuf,
    root: ProjectRoot,
}

fn fixture() -> Fixture {
    let dir = temp_dir();
    let (project, outside) = (dir.path().join("project"), dir.path().join("outside"));
    fs::create_dir(&project).expect("project folder");
    fs::create_dir(&outside).expect("outside folder");
    let root = ProjectRoot::open(&project).expect("root");
    Fixture {
        _dir: dir,
        project,
        outside,
        root,
    }
}

impl Fixture {
    fn file(&self, path: &str) {
        let path = self.project.join(rel(path).to_string());
        fs::create_dir_all(path.parent().expect("folder")).expect("folders");
        fs::write(path, "one\n  the NEEDLE here\n").expect("file");
    }

    fn read(&self, path: &str, blocked: &Blocked) -> Result<Vec<u8>, FsError> {
        self.root
            .read_for_agent(&RelPath::parse(path)?, blocked, MAX)
            .map(|(bytes, _)| bytes)
    }

    fn listed(&self, folder: Option<&str>, blocked: &Blocked) -> Vec<String> {
        self.root
            .list_for_agent(folder.map(rel).as_ref(), blocked)
            .expect("list")
            .into_iter()
            .map(|item| item.name)
            .collect()
    }

    fn found(&self, start: Option<&str>, blocked: &Blocked) -> Vec<String> {
        self.root
            .search_for_agent(
                start.map(rel).as_ref(),
                NEEDLE,
                blocked,
                SearchLimits::DEFAULT,
            )
            .expect("search")
            .found
            .into_iter()
            .map(|found| found.path)
            .collect()
    }
}

fn rel(text: &str) -> RelPath {
    RelPath::parse(text).expect("valid path")
}

fn none() -> Blocked {
    Blocked::default()
}

#[test]
fn ordinary_files_are_read_listed_and_found() {
    let f = fixture();
    for path in [
        "src/main.rs",
        "notes/Idea.md",
        "CLAUDE.md",
        ".github/ci.yml",
    ] {
        f.file(path);
    }

    assert!(f.read("src/main.rs", &none()).is_ok());
    assert_eq!(
        f.listed(None, &none()),
        [".github", "notes", "src", "CLAUDE.md"]
    );
    assert_eq!(f.listed(Some("src"), &none()), ["main.rs"]);
    assert_eq!(
        f.found(None, &none()),
        [
            ".github/ci.yml",
            "CLAUDE.md",
            "notes/Idea.md",
            "src/main.rs"
        ]
    );
    let matches = f
        .root
        .search_for_agent(
            Some(&rel("src/main.rs")),
            "Needle",
            &none(),
            SearchLimits::DEFAULT,
        )
        .expect("search");
    assert_eq!(
        matches,
        Matches {
            found: vec![Match {
                path: "src/main.rs".to_owned(),
                line: 2,
                text: "the NEEDLE here".to_owned(),
            }],
            incomplete: false,
        }
    );
}

#[test]
fn secret_files_are_neither_read_nor_listed_nor_found() {
    let f = fixture();
    f.file("sub/open.md");
    for path in SECRETS {
        f.file(path);
    }

    for path in SECRETS {
        let error = f.read(path, &none()).expect_err(path);
        assert!(matches!(error, FsError::Protected), "{path}: {error:?}");
        let start = Some(rel(path));
        let search =
            f.root
                .search_for_agent(start.as_ref(), NEEDLE, &none(), SearchLimits::DEFAULT);
        assert!(matches!(search, Err(FsError::Protected)), "{path}");
    }
    assert_eq!(f.listed(None, &none()), ["sub"]);
    assert_eq!(f.listed(Some("sub"), &none()), ["open.md"]);
    assert_eq!(f.found(None, &none()), ["sub/open.md"]);
    for folder in [".git", ".liurium", ".ssh", "sub/.git"] {
        let list = f.root.list_for_agent(Some(&rel(folder)), &none());
        assert!(matches!(list, Err(FsError::Protected)), "{folder}");
    }
}

/// Otherwise the answer would say whether there is such a file.
#[test]
fn a_secret_file_that_is_not_there_is_refused_all_the_same() {
    let f = fixture();
    let own = Blocked::new(&f.root, &[rel("notes/private.md")]);

    for path in [".env", ".ENV", "sub/server.key", "notes/private.md"] {
        let error = f.read(path, &own).expect_err(path);
        assert!(matches!(error, FsError::Protected), "{path}: {error:?}");
    }
}

#[test]
fn other_spellings_of_a_secret_file_do_not_help() {
    let f = fixture();
    f.file(".env");
    f.file(".git/config");
    f.file("sub/open.md");
    let full = f.project.join(".env");
    let full = full.to_str().expect("text");

    for path in [
        ".ENV",
        ".Env",
        "./.env",
        "sub/../.env",
        "sub\\..\\.env",
        ".env.",
        ".env ",
        ".env::$DATA",
        ".env:hidden",
        ".GIT\\config",
        "../project/.env",
        full,
        &format!(r"\\?\{full}"),
        r"\\localhost\C$\.env",
    ] {
        assert!(f.read(path, &none()).is_err(), "{path}");
    }
}

/// 8.3 names exist only where the drive makes them; without one there is nothing to try.
#[test]
fn a_short_name_leads_to_the_same_refusal() {
    let f = fixture();
    f.file(".git-credentials");
    let listing = Command::new("cmd")
        .args(["/c", "dir", "/x", "/a"])
        .arg(&f.project)
        .output()
        .expect("dir");
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    // Not the line with the folder itself, whose path can hold short names too.
    let Some(short) = listing
        .split_whitespace()
        .find(|word| word.contains('~') && !word.contains('\\'))
    else {
        return;
    };

    let error = f.read(short, &none()).expect_err("refused");

    assert!(matches!(error, FsError::Protected), "{short}: {error:?}");
}

#[test]
fn a_junction_shows_neither_protected_folders_nor_the_outside() {
    let f = fixture();
    f.file(".git/config");
    f.file(".liurium/s.txt");
    f.file("notes/a.md");
    fs::write(f.outside.join("o.txt"), NEEDLE).expect("outside file");
    junction(&f.project.join("meta"), &f.project.join(".git"));
    junction(&f.project.join("own"), &f.project.join(".liurium"));
    junction(&f.project.join("away"), &f.outside);
    junction(&f.project.join("alias"), &f.project.join("notes"));
    // The other way round: the name alone is enough.
    junction(&f.project.join(".ssh"), &f.project.join("notes"));

    assert!(matches!(
        f.read("meta/config", &none()),
        Err(FsError::Protected)
    ));
    assert!(matches!(
        f.read("own/s.txt", &none()),
        Err(FsError::Protected)
    ));
    assert!(matches!(
        f.read("away/o.txt", &none()),
        Err(FsError::OutsideRoot)
    ));
    assert!(matches!(
        f.read(".ssh/a.md", &none()),
        Err(FsError::Protected)
    ));
    assert!(f.read("alias/a.md", &none()).is_ok());
    assert_eq!(f.listed(None, &none()), ["alias", "notes"]);
    // Once, not again through the link.
    assert_eq!(f.found(None, &none()), ["notes/a.md"]);
}

#[test]
fn files_and_folders_the_user_blocked_are_left_out_too() {
    let f = fixture();
    for path in ["Private/a.md", "Private/deep/b.md", "Privates.md", "x.md"] {
        f.file(path);
    }
    junction(&f.project.join("link"), &f.project.join("Private"));
    let by_folder = Blocked::new(&f.root, &[rel("private"), rel("X.md")]);

    for path in ["Private/a.md", "PRIVATE/deep/b.md", "link/a.md", "x.md"] {
        assert!(
            matches!(f.read(path, &by_folder), Err(FsError::Protected)),
            "{path}"
        );
    }
    assert_eq!(f.listed(None, &by_folder), ["Privates.md"]);
    assert_eq!(f.found(None, &by_folder), ["Privates.md"]);
    // Blocking the link blocks where it leads.
    let by_link = Blocked::new(&f.root, &[rel("link")]);
    assert!(matches!(
        f.read("Private/a.md", &by_link),
        Err(FsError::Protected)
    ));
}

#[test]
fn a_search_passes_over_packages_and_unreadable_text_and_keeps_its_limits() {
    let f = fixture();
    for path in ["node_modules/p/index.js", "a.txt", "b.txt", "c/d.txt"] {
        f.file(path);
    }
    fs::write(f.project.join("photo.bin"), [0xff, 0xfe, b'n']).expect("binary");
    let search = |limits| {
        f.root
            .search_for_agent(None, NEEDLE, &none(), limits)
            .expect("search")
    };

    assert_eq!(f.found(None, &none()), ["a.txt", "b.txt", "c/d.txt"]);
    assert_eq!(
        f.found(Some("node_modules"), &none()),
        ["node_modules/p/index.js"]
    );
    for limits in [
        SearchLimits {
            matches: 1,
            ..SearchLimits::DEFAULT
        },
        SearchLimits {
            files: 1,
            ..SearchLimits::DEFAULT
        },
        SearchLimits {
            time: Duration::ZERO,
            ..SearchLimits::DEFAULT
        },
        SearchLimits {
            depth: 1,
            ..SearchLimits::DEFAULT
        },
        SearchLimits {
            file_len: 3,
            ..SearchLimits::DEFAULT
        },
    ] {
        let matches = search(limits);
        assert!(matches.incomplete, "{limits:?}");
        assert!(matches.found.len() < 3, "{limits:?}");
    }
    assert!(!search(SearchLimits::DEFAULT).incomplete);
}

#[test]
fn folders_and_files_are_not_mixed_up_and_large_files_are_refused() {
    let f = fixture();
    f.file("sub/a.md");

    assert!(matches!(f.read("sub", &none()), Err(FsError::WrongKind)));
    assert!(matches!(
        f.root.list_for_agent(Some(&rel("sub/a.md")), &none()),
        Err(FsError::WrongKind)
    ));
    assert!(matches!(
        f.root.read_for_agent(&rel("sub/a.md"), &none(), 3),
        Err(FsError::TooLarge { .. })
    ));
    assert!(matches!(
        f.read("sub/none.md", &none()),
        Err(FsError::NotFound)
    ));
}
