//! What the judge makes of the answers models really give.

use axum::routing::post;
use axum::{Json, Router};
use jiff::Timestamp;
use rankings_llm::Llm;
use rankings_model::{Commit, Evidence, PatternKind, Repository, Verdict};
use serde_json::{Value, json};

/// Judges four commits in one repository, with `answer` as the model's reply.
async fn judge(answer: Value) -> anyhow::Result<Verdict> {
    let reply = json!({ "choices": [
        { "finish_reason": "stop", "message": { "content": answer.to_string() } }
    ] });
    let router = Router::new().route("/v1/chat/completions", post(|| async { Json(reply) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    tokio::spawn(async move { axum::serve(listener, router).await });

    let sample = ["sync", "mirror docs", "add login", "fix login"]
        .map(|headline| Commit {
            headline: headline.into(),
            files: 1,
            lines: 2,
        })
        .into();
    let evidence = Evidence {
        repositories: vec![Repository {
            name: "a/app".into(),
            commits: 100,
            sample,
        }],
        ..Default::default()
    };
    let llm = Llm::new(&url, "key".into(), "m".into())?;
    rankings_judge::judge(&llm, "x", &evidence, 80, Timestamp::UNIX_EPOCH).await
}

#[tokio::test]
async fn a_made_up_kind_is_skipped_and_the_rest_is_kept() {
    let verdict = judge(json!({
        "patterns": [
            { "kind": "data_dump", "certainty": 95, "commits": [0] },
            { "kind": "vibes", "certainty": 99, "commits": [0, 1, 2] },
        ],
        "features": [2],
    }))
    .await
    .unwrap();
    assert_eq!(verdict.automated_share, 0.25);
    assert_eq!(verdict.features, 1);
    assert_eq!(verdict.patterns.len(), 1);
}

#[tokio::test]
async fn swapped_words_still_name_the_kind() {
    let verdict = judge(json!({
        "patterns": [{ "kind": "mirrored_or_generated", "certainty": 90, "commits": [1] }],
    }))
    .await
    .unwrap();
    assert_eq!(verdict.patterns[0].kind, PatternKind::GeneratedOrMirrored);
    assert_eq!(verdict.automated_share, 0.25);
}

#[tokio::test]
async fn a_pattern_without_a_kind_or_certainty_is_an_error() {
    let no_kind = json!({ "patterns": [{ "certainty": 90, "commits": [1] }] });
    assert!(judge(no_kind).await.is_err());
    let no_certainty = json!({ "patterns": [{ "kind": "bot", "commits": [1] }] });
    assert!(judge(no_certainty).await.is_err());
}
