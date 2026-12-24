use super::*;
use crabtime_domain::{
    blog::{Block, BlockReplacement, Document, DraftPatch, Span},
    lab::runtime::{Call, Value},
};
use crabtime_stdb_client::BlogWriteError;

fn paragraph(text: String) -> Block {
    Block {
        spans: vec![Span {
            text,
            marks: Default::default(),
            link: None,
        }],
        ..Default::default()
    }
}

fn blog_ack(client: &Client) {
    match until(client, |u| {
        u.events.into_iter().find_map(|e| match e {
            Event::BlogWriteFinished(r) => Some(r),
            _ => None,
        })
    }) {
        Ok(()) => (),
        Err(BlogWriteError::Rejected(reason)) => panic!("article rejected: {reason}"),
        Err(BlogWriteError::Unconfirmed) => panic!("article result unknown"),
    }
}

fn issue(client: &Client, i: usize, expected: u64) {
    client
        .write_lab(
            1,
            1,
            LabWrite::Workflow(Call {
                module: "item-0".into(),
                flow: "Issue".into(),
                record: i as u64 + 1,
                expected,
                input: Default::default(),
            }),
        )
        .unwrap();
}

#[test]
#[ignore = "only via scripts/probe-workbench.mjs hive"]
fn swarm() {
    assert_eq!(
        (HOST, DATABASE),
        ("http://127.0.0.1:49523", "crabtime-faq-test")
    );
    let tokens: Vec<String> =
        serde_json::from_str(&std::io::stdin().lines().next().unwrap().unwrap()).unwrap();
    assert_eq!(tokens.len(), 100);
    let verifier = std::io::stdin().lines().next().unwrap().unwrap();
    let eager = std::env::var_os("CRABTIME_PROBE_EAGER").is_some();
    let mut users = Vec::new();
    let mut identities = Vec::new();
    // Establish connections sequentially so the opaque relay can map sockets
    // to roles without inspecting authentication or WebSocket contents.
    for (i, token) in tokens.into_iter().enumerate() {
        let client = if eager {
            wait(Client::connect(Some(token)))
        } else {
            wait(Client::on_demand(Some(token)))
        }
        .unwrap();
        let mut live = false;
        let mut ready = false;
        until(&client, |u| {
            for e in u.events {
                match e {
                    Event::Authenticated { identity, .. } => {
                        assert!(!identities.contains(&identity));
                        identities.push(identity);
                    }
                    Event::Live => {
                        live = true;
                        match i {
                            0..25 => (),
                            25..50 => client.read_site(),
                            50..75 => client.open_sandbox(),
                            _ => client.open_workspace(),
                        }
                    }
                    _ => (),
                }
            }
            ready |= match i {
                0..25 => {
                    client.collaboration_available()
                        && client.draft_patches_available()
                        && client.editor_names_available()
                }
                25..50 => true,
                50..75 => u.rows.is_some_and(|r| r.counter.is_some()),
                _ => u
                    .modules
                    .is_some_and(|m| m.len() == 1 && m[0].state.revision == 32),
            };
            (live && ready).then_some(())
        });
        users.push(client);
    }
    assert_eq!(identities.len(), 100);
    let editors = &users[..25];
    let readers = &users[25..50];
    let sandbox = &users[50..75];
    let ops = &users[75..];
    let start = Instant::now();
    let mut stale = 0;
    let body = Document {
        blocks: (0..25)
            .map(|i| paragraph(format!("Paragraph {i}: {}", "editorial copy ".repeat(12))))
            .collect(),
    }
    .encode()
    .unwrap();
    for (i, c) in editors.iter().enumerate() {
        assert!(c.set_editor_name(format!("Goblin {i}")));
    }
    // Four bursts. Enqueue every user's work before awaiting any response.
    for round in 0..4u64 {
        eprintln!("publishing batch {round}");
        for (i, c) in editors.iter().enumerate() {
            let id = round as u128 * 25 + i as u128 + 1;
            c.write_post(id, 0, format!("Dispatch {id}"), body.clone(), true)
                .unwrap();
            sandbox[i]
                .add_note(&format!("Goblin {i} round {round}"))
                .unwrap();
            sandbox[i].increment().unwrap();
            issue(&ops[i], i, 32 + 25 * round);
        }
        for c in editors {
            blog_ack(c);
        }
        for c in sandbox {
            let mut count = 0;
            until(c, |u| {
                for e in u.events {
                    if let Event::WriteFinished(r) = e {
                        r.unwrap();
                        count += 1;
                    }
                }
                (count == 2).then_some(())
            });
        }
        let mut retry = vec![];
        for (i, c) in ops.iter().enumerate() {
            match ack(c) {
                Ok(_) => (),
                Err(LabWriteError::Rejected(s)) if s.contains("Stale module") => retry.push(i),
                _ => panic!("unexpected inventory result"),
            }
        }
        stale += retry.len();
        // Only retry explicit stale rejections against our own distinct records.
        for (offset, i) in retry.iter().enumerate() {
            issue(
                &ops[*i],
                *i,
                32 + 25 * (round + 1) - (retry.len() - offset) as u64,
            );
            assert!(ack(&ops[*i]).is_ok());
        }
        for (i, c) in readers.iter().enumerate() {
            until(c, |u| {
                let r = u.rows?;
                let post = r
                    .published
                    .iter()
                    .find(|p| p.id == round as u128 * 25 + i as u128 + 1)?;
                assert_eq!(post.document, body);
                Some(())
            });
        }
    }
    // Each editor owns one paragraph in each of five shared articles.
    for id in 1..=5u128 {
        eprintln!("opening article {id}");
        for c in editors {
            c.watch_draft(Some(id));
        }
        for c in editors {
            until(c, |u| {
                u.rows?.open_draft.filter(|d| d.id == id && d.revision == 1)
            });
        }
        for (i, c) in editors.iter().enumerate() {
            assert!(c.share_cursor(Some((id, 1, i))));
            let patch = DraftPatch {
                title: None,
                blocks: vec![BlockReplacement {
                    index: i as u32,
                    block: paragraph(format!("Article {id}, goblin {i}")),
                }],
            };
            c.patch_draft(id, 1, patch.encode().unwrap()).unwrap();
        }
        let merged = Document {
            blocks: (0..25)
                .map(|i| paragraph(format!("Article {id}, goblin {i}")))
                .collect(),
        }
        .encode()
        .unwrap();
        eprintln!("checking merged draft {id}");
        for c in editors {
            blog_ack(c);
        }
        for c in editors {
            let header = crabtime_stdb_client::DraftHeader {
                id,
                revision: 26,
                published_revision: 1,
                title: format!("Dispatch {id}"),
            };
            let draft = c.cached_draft(&header).unwrap_or_else(|| {
                until(c, |u| {
                    u.rows?
                        .open_draft
                        .filter(|d| d.id == id && d.revision == 26)
                })
            });
            assert_eq!(draft.document.encode().unwrap(), merged);
        }
        editors[id as usize]
            .write_post(id, 26, format!("Dispatch {id}"), merged.clone(), true)
            .unwrap();
        blog_ack(&editors[id as usize]);
        eprintln!("checking republication {id}");
        for c in readers {
            until(c, |u| {
                u.rows?
                    .published
                    .iter()
                    .any(|p| p.id == id && p.document == merged)
                    .then_some(())
            });
        }
    }
    if std::env::var_os("CRABTIME_STORM").is_some() {
        use std::io::Write;
        // stdout is a control channel. No token or identity goes through it.
        println!("CUT_ALL");
        std::io::stdout().flush().unwrap();
        let cut = Instant::now();
        // Each SDK must be driven during the outage, not after the preceding
        // user's backoff has expired. Poll all sessions on one shared deadline.
        let mut pending: Vec<_> = users
            .iter()
            .enumerate()
            .map(|(index, client)| {
                let original = &identities[index];
                Box::pin(async move {
                    let (mut lost, mut replay, mut live, mut restored) =
                        (false, false, false, false);
                    loop {
                        let u = client.next_update().await;
                        assert!(!u.ended, "session {index} ended");
                        for event in u.events {
                            match event {
                                Event::Retrying { .. } => {
                                    lost = true;
                                    replay = false;
                                    live = false;
                                    restored = false;
                                }
                                Event::Replaying { identity } => {
                                    assert!(
                                        lost && &identity == original,
                                        "session identity changed"
                                    );
                                    replay = true;
                                }
                                Event::Live if replay => live = true,
                                Event::Offline(_) => panic!("terminal disconnect"),
                                _ => (),
                            }
                        }
                        if !replay {
                            continue;
                        }
                        if index >= 75 {
                            restored |= u.modules.is_some_and(|m| {
                                m.len() == 1
                                    && m[0].state.revision == 132
                                    && m[0].state.rows.len() == 32
                            });
                        }
                        if let Some(r) = u.rows {
                            assert_eq!(r.blog_admin, index < 25);
                            if index >= 25 {
                                assert!(r.drafts.is_empty() && r.open_draft.is_none());
                            }
                            restored |= match index {
                                0..25 => {
                                    r.drafts.len() == 100
                                        && r.open_draft.is_some_and(|d| {
                                            d.id == 5
                                                && d.revision == 27
                                                && d.document.blocks.iter().enumerate().all(
                                                    |(i, b)| {
                                                        *b == paragraph(format!(
                                                            "Article 5, goblin {i}"
                                                        ))
                                                    },
                                                )
                                                && d.document.blocks.len() == 25
                                        })
                                }
                                25..50 => r.published.len() == 100,
                                50..75 => {
                                    r.note_count == 100
                                        && r.counter == Some(100)
                                        && r.recent_notes.len() == 25
                                        && r.recent_notes.windows(2).all(|w| w[0].id > w[1].id)
                                }
                                _ => false,
                            }
                        }
                        if live && restored {
                            break;
                        }
                    }
                })
            })
            .collect();
        wait(std::future::poll_fn(move |cx| {
            pending.retain_mut(|task| task.as_mut().poll(cx).is_pending());
            if pending.is_empty() {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }));
        println!("restored=100 drain_ms={}", cut.elapsed().as_millis());
        // A reader may have a saved bearer. That must not grant Studio rights.
        let rejected = |c: &Client, reason: &str| {
            until(c, |u| {
                u.events.into_iter().find_map(|e| match e {
                    Event::BlogWriteFinished(Err(BlogWriteError::Rejected(s)))
                        if s.contains(reason) =>
                    {
                        Some(())
                    }
                    Event::BlogWriteFinished(_) => panic!("expected explicit rejection: {reason}"),
                    _ => None,
                })
            });
        };
        readers[0]
            .write_post(1, 27, "unauthorized".into(), body.clone(), true)
            .unwrap();
        rejected(&readers[0], "Only the blog admin");
        // These priors are impossible even if a payload is well-formed.
        // No parsing or state change should be attempted for them.
        editors[0].patch_draft(5, u64::MAX, "{".into()).unwrap();
        rejected(&editors[0], "changed elsewhere");
        editors[0]
            .write_post(5, 1, "stale".into(), "{".into(), true)
            .unwrap();
        rejected(&editors[0], "changed elsewhere");
        // Same base, disjoint first assignment but overlapping final assignment.
        // Losing the race must roll back the entire patch, including its title.
        let edit = |index, text: &str| BlockReplacement {
            index,
            block: paragraph(text.into()),
        };
        let first = DraftPatch {
            title: None,
            blocks: vec![edit(2, "winner")],
        };
        editors[0]
            .patch_draft(5, 27, first.encode().unwrap())
            .unwrap();
        blog_ack(&editors[0]);
        let stale = DraftPatch {
            title: Some("must not stick".into()),
            blocks: vec![edit(0, "must not stick"), edit(2, "loser")],
        };
        editors[1]
            .patch_draft(5, 27, stale.encode().unwrap())
            .unwrap();
        rejected(&editors[1], "changed elsewhere");
        editors[2].patch_draft(5, 28, "{".into()).unwrap();
        rejected(&editors[2], "Invalid draft changes");
        let snapshot = until(&editors[3], |u| {
            u.rows?.open_draft.filter(|d| d.id == 5 && d.revision == 28)
        });
        assert_eq!(snapshot.title, "Dispatch 5");
        assert_eq!(
            snapshot.document.blocks[0],
            paragraph("Article 5, goblin 0".into())
        );
        assert_eq!(snapshot.document.blocks[2], paragraph("winner".into()));
        // A valid write at the exact expected revision proves both rejected
        // operations left the authoritative revision untouched.
        editors[3]
            .patch_draft(
                5,
                28,
                DraftPatch {
                    title: Some("Recovered".into()),
                    blocks: vec![],
                }
                .encode()
                .unwrap(),
            )
            .unwrap();
        blog_ack(&editors[3]);
        println!("REVOKE_EDITOR");
        std::io::stdout().flush().unwrap();
        assert_eq!(std::io::stdin().lines().next().unwrap().unwrap(), "revoked");
        let former = &editors[0];
        eprintln!("checking editor revocation");
        until(former, |u| {
            let rows = u.rows?;
            if rows.blog_admin {
                return None;
            }
            assert!(rows.drafts.is_empty() && rows.open_draft.is_none());
            Some(())
        });
        assert!(
            !former.collaboration_available()
                && !former.editor_names_available()
                && !former.draft_patches_available()
        );
        former
            .write_post(5, 29, "revoked".into(), body.clone(), true)
            .unwrap();
        eprintln!("checking revoked write");
        rejected(former, "Only the blog admin");
        eprintln!("checking remaining editor");
        editors[4]
            .patch_draft(
                5,
                29,
                DraftPatch {
                    title: Some("Still protected".into()),
                    blocks: vec![],
                }
                .encode()
                .unwrap(),
            )
            .unwrap();
        blog_ack(&editors[4]);
        // A public transaction fences the later private write. Drive the
        // revoked client through the fence, checking every delivered snapshot.
        former.open_sandbox();
        if !eager {
            until(former, |u| {
                let rows = u.rows?;
                assert!(!rows.blog_admin && rows.drafts.is_empty() && rows.open_draft.is_none());
                (rows.counter == Some(100)).then_some(())
            });
        }
        former.increment().unwrap();
        eprintln!("checking public fence");
        let (mut accepted, mut delivered) = (false, false);
        until(former, |u| {
            for event in u.events {
                if let Event::WriteFinished(r) = event {
                    r.unwrap();
                    accepted = true;
                }
            }
            assert!(u.cursors.is_none_or(|c| c.is_empty()));
            if let Some(rows) = u.rows {
                assert!(!rows.blog_admin && rows.drafts.is_empty() && rows.open_draft.is_none());
                delivered |= rows.counter == Some(101);
            }
            (accepted && delivered).then_some(())
        });
    }
    // Separate connection checks the authoritative final stock and public rows.
    let check = wait(Client::connect(Some(verifier))).unwrap();
    let (mut records, mut journal) = (false, false);
    until(&check, |u| {
        if let Some(m) = u.modules {
            assert_eq!(m[0].state.revision, 132);
            for id in 1..=25 {
                assert_eq!(m[0].state.rows[&id]["Stock"], Value::Number(995));
            }
            records = true;
        }
        if let Some(r) = u.rows {
            if r.note_count == 100 {
                assert_eq!(r.recent_notes.len(), 25);
                assert!(r.recent_notes.windows(2).all(|w| w[0].id > w[1].id));
            }
            let counter = if std::env::var_os("CRABTIME_STORM").is_some() {
                101
            } else {
                100
            };
            journal |=
                r.published.len() == 100 && r.note_count == 100 && r.counter == Some(counter);
        }
        (records && journal).then_some(())
    });
    println!(
        "hive users=100 published=100 patches=125 republished=5 issues=100 stale={stale} elapsed_ms={}",
        start.elapsed().as_millis()
    );
    assert_eq!(stale, 0, "distinct independent rows must not conflict");
}
