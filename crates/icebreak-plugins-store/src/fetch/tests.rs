use super::*;

fn spec(source: &str, reference: Option<&str>, path: &str) -> Spec {
    Spec {
        source: source.to_owned(),
        reference: reference.map(str::to_owned),
        path: path.to_owned(),
    }
}

const REPO: &str = "https://github.com/owner/repo";

/// Every address a person is likely to have on screen.
const ACCEPTED: [(&str, [&str; 3]); 16] = [
    // The plain address of a repository, however it was copied.
    (REPO, [REPO, "", ""]),
    ("https://github.com/owner/repo.git", [REPO, "", ""]),
    ("https://github.com/owner/repo/", [REPO, "", ""]),
    ("  https://github.com/owner/repo  ", [REPO, "", ""]),
    ("HTTPS://github.com/owner/repo", [REPO, "", ""]),
    // A ref, with a tree address's help where it holds a `/`.
    ("https://github.com/owner/repo@v1.4", [REPO, "v1.4", ""]),
    ("https://github.com/owner/repo.git@v1.4", [REPO, "v1.4", ""]),
    // A folder inside a repository, named the forge's way.
    (
        "https://github.com/owner/repo/tree/main/plugins/filter",
        [REPO, "main", "plugins/filter"],
    ),
    (
        "https://github.com/owner/repo/tree/main",
        [REPO, "main", ""],
    ),
    (
        "https://gitlab.com/group/sub/repo/-/tree/v2/plugins/filter",
        ["https://gitlab.com/group/sub/repo", "v2", "plugins/filter"],
    ),
    // The same folder, named with `#path=`.
    (
        "https://github.com/owner/repo#path=plugins/filter",
        [REPO, "", "plugins/filter"],
    ),
    (
        "https://github.com/owner/repo@v1.4#path=plugins/filter",
        [REPO, "v1.4", "plugins/filter"],
    ),
    // Both ways of naming one folder agree.
    (
        "https://github.com/owner/repo/tree/main/plugins/filter#path=plugins/filter",
        [REPO, "main", "plugins/filter"],
    ),
    // A repository called `tree` is a repository.
    (
        "https://github.com/owner/tree",
        ["https://github.com/owner/tree", "", ""],
    ),
    // A folder on this disk, for development and for the helper's tests.
    (
        "file:///home/you/plugin",
        ["file:///home/you/plugin", "", ""],
    ),
    (
        "file:///home/you/plugin/#path=plugins/foo",
        ["file:///home/you/plugin", "", "plugins/foo"],
    ),
];

#[test]
fn reads_every_address_a_person_pastes() {
    for (text, [source, reference, path]) in ACCEPTED {
        let expected = spec(source, Some(reference).filter(|r| !r.is_empty()), path);
        assert_eq!(parse(text), Ok(expected), "{text} should read");
    }
}

#[test]
fn an_address_names_its_plugin_again() {
    for (text, _) in ACCEPTED {
        let read = parse(text).unwrap();
        assert_eq!(parse(&read.url()), Ok(read), "{text} should be named again");
    }
    // A decoded escape and a `.` are written back in one form.
    for (written, expected) in [
        (
            "https://github.com/owner/repo#path=plugins%2Ffoo",
            "https://github.com/owner/repo#path=plugins/foo",
        ),
        (
            "https://github.com/owner/repo#path=./plugins/foo",
            "https://github.com/owner/repo#path=plugins/foo",
        ),
        (
            "https://github.com/owner/repo#path=plugins/%66oo",
            "https://github.com/owner/repo#path=plugins/foo",
        ),
    ] {
        assert_eq!(parse(written).unwrap().url(), expected);
    }
}

#[test]
fn refuses_addresses_that_are_not_a_repository_a_person_can_install() {
    for (text, refused) in [
        ("", Error::Empty),
        ("   ", Error::Empty),
        (
            "github.com/owner/repo",
            Error::NotUrl("github.com/owner/repo".to_owned()),
        ),
        ("git@github.com:owner/repo.git", Error::Ssh),
        ("ssh://git@github.com/owner/repo", Error::Ssh),
        ("git+ssh://git@github.com/owner/repo", Error::Ssh),
        (
            "http://github.com/owner/repo",
            Error::Scheme("http://".to_owned()),
        ),
        (
            "git://github.com/owner/repo",
            Error::Scheme("git://".to_owned()),
        ),
        ("ftp://example.com/repo", Error::Scheme("ftp://".to_owned())),
        ("ext::sh -c 'curl evil'", Error::Scheme("ext::".to_owned())),
        ("https://github.com", Error::NoRepository),
        ("https://github.com/", Error::NoRepository),
        ("https://github.com/owner/", Error::NoRepository),
        ("file://", Error::NoRepository),
        ("file:///", Error::NoRepository),
        (
            "https://github.com/owner/repo#ref=main",
            Error::Fragment("ref=main".to_owned()),
        ),
        (
            "https://github.com/owner/repo#path=",
            Error::Fragment("path=".to_owned()),
        ),
        (
            "https://github.com/owner/repo#path=a&ref=b",
            Error::Fragment("path=a&ref=b".to_owned()),
        ),
        ("https://github.com/owner/repo@", Error::EmptyRef),
        ("https://github.com/owner/repo@feat/x", Error::StrayRef),
        (
            "https://github.com/owner/repo/tree/main/plugins/filter#path=plugins/other",
            Error::PathConflict {
                tree: "plugins/filter".to_owned(),
                named: "plugins/other".to_owned(),
            },
        ),
        (
            "https://github.com/owner/repo/tree/main@v2",
            Error::RefConflict {
                tree: "main".to_owned(),
                named: "v2".to_owned(),
            },
        ),
    ] {
        assert_eq!(parse(text), Err(refused), "{text} should be refused");
    }
}

#[test]
fn refuses_a_folder_that_is_not_inside_the_repository() {
    for text in [
        "https://github.com/owner/repo#path=..",
        "https://github.com/owner/repo#path=../up",
        "https://github.com/owner/repo#path=a/../../b",
        "https://github.com/owner/repo#path=%2e%2e/up",
        "https://github.com/owner/repo#path=a/%2E%2E/b",
        "https://github.com/owner/repo#path=/etc",
        "https://github.com/owner/repo#path=%2Fetc",
        "https://github.com/owner/repo#path=a\\b",
        "https://github.com/owner/repo#path=%5Cetc",
        "https://github.com/owner/repo#path=a//b",
        "https://github.com/owner/repo#path=a/",
        "https://github.com/owner/repo#path=.",
        "https://github.com/owner/repo#path=%FF",
        "https://github.com/owner/repo#path=%zz",
        "https://github.com/owner/repo/tree/main/../etc",
        "https://github.com/owner/repo/tree/main/%2e%2e",
    ] {
        let refused = parse(text).unwrap_err();
        assert!(
            matches!(refused, Error::Path(_) | Error::Fragment(_)),
            "{text} should be refused, said {refused:?}"
        );
    }
}

#[test]
fn reads_an_index_into_installable_folders() {
    let index = parse_index(
        REPO,
        "api = 1\nplugins = [\"plugins/word-filter\", \"plugins/quiet-hours\"]\n",
    )
    .unwrap();
    assert_eq!(
        index.plugins,
        [
            spec(REPO, None, "plugins/word-filter"),
            spec(REPO, None, "plugins/quiet-hours"),
        ]
    );
    // The order is the file's, and each folder names its plugin again.
    assert_eq!(
        index.plugins[1].url(),
        "https://github.com/owner/repo#path=plugins/quiet-hours"
    );
    // An index read at a ref offers its folders at that ref.
    let pinned = parse_index(
        &format!("{REPO}@v2"),
        "api = 1\nplugins = [\"plugins/a\"]\n",
    )
    .unwrap();
    assert_eq!(pinned.plugins, [spec(REPO, Some("v2"), "plugins/a")]);
    // Anything else in the table is the repository's own business.
    assert_eq!(
        parse_index(
            REPO,
            "api = 1\nname = \"ada's\"\nplugins = [\"plugins/a\"]\n"
        )
        .unwrap(),
        Index {
            plugins: vec![spec(REPO, None, "plugins/a")]
        }
    );
}

#[test]
fn refuses_an_index_that_cannot_be_used() {
    let refused = |text: &str| parse_index(REPO, text).unwrap_err();
    assert!(matches!(refused("not toml ="), Error::IndexNotToml(_)));
    assert!(matches!(refused("[]"), Error::IndexNotToml(_)));
    assert!(matches!(
        refused("api = 1\nplugins = [1]\n"),
        Error::IndexNotToml(_)
    ));
    assert_eq!(
        refused("api = 2\nplugins = [\"a\"]\n"),
        Error::IndexApi(Some(2))
    );
    assert_eq!(refused("plugins = [\"a\"]\n"), Error::IndexApi(None));
    assert_eq!(refused("api = 1\n"), Error::IndexEmpty);
    assert_eq!(refused("api = 1\nplugins = []\n"), Error::IndexEmpty);
    assert_eq!(refused("api = 1\nplugins = \"a\"\n"), Error::IndexEmpty);
    assert_eq!(
        refused("api = 1\nplugins = [\"../elsewhere\"]\n"),
        Error::Path("../elsewhere".to_owned())
    );
    assert_eq!(
        refused("api = 1\nplugins = [\"plugins/a\", \"plugins/a\"]\n"),
        Error::IndexDuplicate("plugins/a".to_owned())
    );
    // Two spellings of one folder are one folder.
    assert_eq!(
        refused("api = 1\nplugins = [\"plugins/a\", \"./plugins/a\"]\n"),
        Error::IndexDuplicate("plugins/a".to_owned())
    );
    // An index is at the repository's root, not in a folder.
    let error = parse_index(
        "https://github.com/owner/repo#path=plugins/a",
        "api = 1\nplugins = [\"plugins/a\"]\n",
    )
    .unwrap_err();
    assert_eq!(error, Error::IndexSource);
}

#[test]
fn every_refusal_is_a_sentence() {
    let refusals = [
        Error::Empty,
        Error::NotUrl("owner/repo".to_owned()),
        Error::Scheme("http://".to_owned()),
        Error::Ssh,
        Error::NoRepository,
        Error::Fragment("ref=main".to_owned()),
        Error::Fragment("path=".to_owned()),
        Error::Path(String::new()),
        Error::Path("../up".to_owned()),
        Error::PathConflict {
            tree: "a".to_owned(),
            named: "b".to_owned(),
        },
        Error::RefConflict {
            tree: "a".to_owned(),
            named: "b".to_owned(),
        },
        Error::EmptyRef,
        Error::StrayRef,
        Error::IndexSource,
        Error::IndexNotToml("expected value at line 1 column 1".to_owned()),
        Error::IndexApi(Some(2)),
        Error::IndexApi(None),
        Error::IndexEmpty,
        Error::IndexDuplicate("plugins/a".to_owned()),
    ];
    for refusal in refusals {
        let text = refusal.text();
        assert!(
            text.ends_with('.') && text.contains(' '),
            "{refusal:?} isn't a sentence: {text}"
        );
    }
    // The one message the page already says, said the same way.
    assert_eq!(
        Error::Ssh.text(),
        "SSH addresses can't be installed. Use the repository's https:// address."
    );
}
