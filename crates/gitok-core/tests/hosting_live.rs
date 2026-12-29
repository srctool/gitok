//! Read-only, opt-in check. Keep repository contents and account names out of logs.
use gitok_core::{
    Cancel, RemoteEntry,
    hosting::{Error, GitHubProvider, HostingProvider},
};

fn read<T>(result: Result<T, Error>) -> T {
    match result {
        Ok(value) => value,
        Err(Error::AccessAs(_)) => panic!("Repository access denied"),
        Err(error) => panic!("{error}"),
    }
}

#[test]
#[ignore = "requires authenticated gh and GITOK_TEST_GITHUB_REPO=owner/repo"]
fn github_read_only() {
    let slug = std::env::var("GITOK_TEST_GITHUB_REPO").expect("Specify owner/repo");
    let remote = RemoteEntry {
        name: "origin".into(),
        fetch: format!("https://github.com/{slug}.git"),
        push: None,
    };
    let provider = GitHubProvider::new(&remote, Cancel::default()).expect("Invalid owner/repo");
    let issues = read(provider.issues(false, None));
    let prs = read(provider.changes(None));
    assert!(!issues.account.is_empty() && issues.account == prs.account);
    assert!(
        issues
            .items
            .iter()
            .all(|i| prs.items.iter().all(|p| p.number != i.number))
    );
    if let Some(cursor) = issues.next.as_deref() {
        let more = read(provider.issues(false, Some(cursor)));
        assert!(more.account == issues.account && more.next != issues.next);
    }
    for number in [
        issues.items.first().map(|i| i.number),
        prs.items.first().map(|p| p.number),
    ]
    .into_iter()
    .flatten()
    {
        let discussion = read(provider.discussion(number, None));
        assert!(discussion.comments.account == issues.account);
    }
    for query in ["#", "#fix"] {
        let page = read(provider.references(query));
        assert!(page.account == issues.account && page.items.len() <= 10);
    }
    for (number, pr) in [
        issues.items.first().map(|i| (i.number, false)),
        prs.items.first().map(|i| (i.number, true)),
    ]
    .into_iter()
    .flatten()
    {
        let page = read(provider.references(&format!("#{number}")));
        assert!(
            page.account == issues.account
                && page.items.len() == 1
                && page.items[0].number == number
                && page.items[0].pull_request == pr
        );
    }
    let queue = match provider.queue(None, None) {
        Err(Error::Unavailable) => None,
        result => {
            let entries = read(result);
            assert!(entries.account == issues.account);
            Some(entries.items.len())
        }
    };
    eprintln!(
        "First page: {} issues, {} PRs, queue size {queue:?}",
        issues.items.len(),
        prs.items.len()
    );
}
