//! Deterministic fixture snapshot for the Agent Dashboard (`--scene agent-dashboard`).
//!
//! Includes 40 tasks in `alpha` Phase `1` (`P1-T1`, `P1-T2`, `P1-T4`..`P1-T41`, keeping `P1-T3`
//! free for `story::setup_r4`), covering ready, running, DAG-blocked, paused, draft, submitted,
//! review, and merged states so Miller vertical/horizontal scrolling, stage-bar pills, guarded
//! toolbar tooltips, and GPU laser flights can be verified deterministically.

use serde_json::{Value, json};

pub fn fixture_snapshot() -> Value {
    let mut tasks = vec![
        json!({
            "id": "P1-T1", "project": "alpha", "phaseId": "1", "title": "Alpha completed task",
            "state": "DONE", "revision": "3fc092f26f72d942650d5d60595a0fddfe355841a3b3ee475da09621636ec656",
            "instruction": "# Alpha completed task\n\nReviewed and merged with **verified evidence**.", "kind": "phase",
            "parentApproved": true, "parentApprovedStamp": "[2026-12-20 Sun]",
            "prId": "11", "prState": "merged", "mergeCommit": "abcdef0123456789abcdef0123456789abcdef01",
            "review": "Approve the release notes and confirm the merged PR.",
            "queuePaused": false, "taskTags": ["short-task"]
        }),
        json!({
            "id": "P1-T2", "project": "alpha", "phaseId": "1", "title": "Alpha ready task",
            "state": "QUEUED", "revision": "ee1d16be09e5b6af3fd40351117f66d0e88cc4412ee69438557639e4ec9b4987",
            "instruction": "Describe the ready task and its next action.", "kind": "phase",
            "tier": "impl", "prefHarness": "auto", "parentApproved": true,
            "approvalDigest": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "queueRank": 1, "queuePriority": "normal", "queuePaused": false, "taskTags": ["short-task"],
            "dashboardPreview": {
                "markdown": "# Ready task\n\n- Branch: `agent/P1-T2`\n- Diff ready for review\n\n```ts\nconst dashboard = await rpc.snapshot({})\n```",
                "code": "const snapshot = await rpc.snapshot({})\nconsole.log(snapshot.revision, snapshot.tasks.length)",
                "diff": "--- a/src/dashboard.rs\n+++ b/src/dashboard.rs\n@@\n-let read_only = false;\n+let read_only = true;"
            }
        }),
        json!({
            "id": "P1-T4", "project": "alpha", "phaseId": "1", "title": "Alpha active runner task",
            "state": "RUNNING", "revision": "44ea0d2deb879735a128197f33618757c327a3e5883b8696342deec521637904",
            "instruction": "Execute parallel Miller scrollbar verification.", "kind": "phase",
            "parentApproved": true, "runId": "run-p1-t4", "harness": "agy", "branch": "agy-P1-T4",
            "worktree": "fixture/repo/alpha/.worktrees/agy-P1-T4",
            "approvalDigest": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "queuePaused": false, "taskTags": ["long-task"]
        }),
        json!({
            "id": "P1-T5", "project": "alpha", "phaseId": "1", "title": "Alpha DAG-blocked task",
            "state": "QUEUED", "revision": "55ea0d2deb879735a128197f33618757c327a3e5883b8696342deec521637905",
            "instruction": "Wait for P1-T4 prerequisite before running.", "kind": "phase",
            "parentApproved": true,
            "approvalDigest": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "blockedBy": ["P1-T4"],
            "queueRank": 2, "queuePriority": "normal", "queuePaused": false, "taskTags": ["short-task"]
        }),
        json!({
            "id": "P1-T6", "project": "alpha", "phaseId": "1", "title": "Alpha paused queue task",
            "state": "PAUSED", "revision": "66ea0d2deb879735a128197f33618757c327a3e5883b8696342deec521637906",
            "instruction": "Paused task ready to resume into the queue.", "kind": "phase",
            "parentApproved": true,
            "approvalDigest": "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            "queueRank": 3, "queuePriority": "normal", "queuePaused": true, "taskTags": ["low-priority"]
        }),
        json!({
            "id": "P1-T7", "project": "alpha", "phaseId": "1", "title": "Alpha approved-phase draft",
            "state": "DRAFT", "revision": "77ea0d2deb879735a128197f33618757c327a3e5883b8696342deec521637907",
            "instruction": "Clean draft in approved Phase 1 ready to queue.", "kind": "phase",
            "parentApproved": true, "queuePaused": false, "taskTags": ["low-complexity"]
        }),
        json!({
            "id": "P1-T8", "project": "alpha", "phaseId": "1", "title": "Alpha submitted PR task",
            "state": "SUBMITTED", "revision": "88ea0d2deb879735a128197f33618757c327a3e5883b8696342deec521637908",
            "instruction": "Awaiting pull request merge verification.", "kind": "phase",
            "parentApproved": true, "submissionPrId": "19", "branch": "agy-P1-T8",
            "queuePaused": false, "taskTags": ["short-task"]
        }),
    ];

    for n in 9..=41u32 {
        let state = match n % 4 {
            0 => "DONE",
            1 => "QUEUED",
            2 => "DRAFT",
            _ => "REVIEW",
        };
        let digest = if state == "QUEUED" {
            "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"
        } else {
            ""
        };
        tasks.push(json!({
            "id": format!("P1-T{n}"),
            "project": "alpha",
            "phaseId": "1",
            "title": format!("Alpha backlog item {n}"),
            "state": state,
            "revision": format!("fixture-alpha-p1-t{n:02}-rev"),
            "instruction": format!("Instruction body for P1-T{n} in Phase 1."),
            "kind": "phase",
            "parentApproved": true,
            "approvalDigest": digest,
            "queueRank": n,
            "queuePriority": "normal",
            "queuePaused": false,
            "taskTags": ["short-task"]
        }));
    }

    tasks.extend([
        json!({
            "id": "P2-T1", "project": "alpha", "phaseId": "2", "title": "Alpha waiting task",
            "state": "DRAFT", "revision": "77ea0d2deb879735a128197f33618757c327a3e5883b8696342deec521637905",
            "instruction": "Draft waiting for approval.", "kind": "phase", "parentApproved": false,
            "queueRank": 2, "queuePriority": "low", "queuePaused": false,
            "taskTags": ["low-priority", "low-complexity"]
        }),
        json!({
            "id": "ISS-1", "project": "contrib", "phaseId": "ONE-OFF", "title": "Contributor submission",
            "state": "REVIEW", "revision": "af77d263b140479f5656dabc3b64fa6ef1d3e1c6a8fa2d8f3809f0721c39efa8",
            "instruction": "Prepare the contributor submission preview.", "kind": "one-off",
            "accessMode": "contributor", "upstreamRepo": "org/upstream", "forkRepo": "me/upstream",
            "parentApproved": true, "verifiedHead": "1111111111111111111111111111111111111111",
            "verifiedBase": "2222222222222222222222222222222222222222",
            "verifiedRunId": "run-iss-1", "runId": "run-iss-1", "branch": "agy-ISS-1",
            "review": "Confirm exact SHA and preview before submission.",
            "queueRank": 1, "queuePriority": "high", "queuePaused": false, "taskTags": ["long-task"]
        }),
        json!({
            "id": "F1-T1", "project": "features", "phaseId": "1", "title": "Feature coverage task",
            "state": "DONE", "revision": "55ea0d2deb879735a128197f33618757c327a3e5883b8696342deec521637905",
            "instruction": "Feature coverage body.", "kind": "phase", "parentApproved": true,
            "queuePaused": false, "taskTags": ["low-complexity", "short-task"]
        }),
    ]);

    json!({
        "schemaVersion": 1,
        "revision": "fixture-agent-dashboard-0001",
        "capturedAt": "2026-12-24T00:00:00+0000",
        "readOnly": false,
        "writer": "server-plugin",
        "capabilities": {
            "queue": true,
            "pause": true,
            "config": false,
            "quota": false,
            "projectLog": false,
            "contextReport": false,
            "workflows": false
        },
        "auto": { "projects": ["alpha"], "grants": ["alpha/P1-T2"] },
        "projects": [
            { "name": "alpha", "path": "fixture/repo/alpha", "base": "main", "remote": "origin", "available": true },
            { "name": "contrib", "path": "fixture/repo/contrib", "base": "main", "accessMode": "contributor", "upstreamRepo": "org/upstream", "forkRepo": "me/upstream", "available": true },
            { "name": "features", "path": "fixture/repo/features", "base": "main", "available": true }
        ],
        "phases": [
            {
                "phaseId": "1", "project": "alpha", "kind": "phase", "parentApproved": true,
                "approvedStamp": "[2026-12-20 Sun]", "roadmap": "plans/PHASE-1.md",
                "phaseStatus": "APPROVED", "revision": "(phase-alpha-1)"
            },
            {
                "phaseId": "2", "project": "alpha", "kind": "phase", "parentApproved": false,
                "phaseStatus": "REVIEW", "phaseReviewState": "ready", "phaseReviewRunId": "phase-run-1",
                "revision": "(phase-alpha-2)"
            },
            {
                "phaseId": "ONE-OFF", "project": "contrib", "kind": "one-off", "parentApproved": true,
                "approvedStamp": "[2026-12-20 Sun]", "phaseStatus": "APPROVED", "revision": "(phase-contrib)"
            }
        ],
        "tasks": tasks,
        "planningPackets": [
            {
                "packetId": "pkt-ready", "project": "alpha", "kind": "roadmap-draft",
                "draftHash": "3333333333333333333333333333333333333333333333333333333333333333",
                "reviewRequestId": "req-1", "reviewState": "ready", "reviewerId": "Reviewer-B",
                "attemptId": "attempt-1", "reviewReportHash": "4444444444444444444444444444444444444444444444444444444444444444",
                "createdAt": "2026-12-24T00:00:00Z",
                "decision": {
                    "outcome": "request-changes", "draftHash": "3333333333333333333333333333333333333333333333333333333333333333",
                    "dispositions": [{ "id": "F001", "status": "resolved", "reason": "Clarify the exit check" }]
                }
            }
        ],
        "notices": [
            {
                "keyId": "fixture-notice-alpha-P1-T1", "project": "alpha", "objectId": "P1-T1",
                "objectType": "task", "event": "completion",
                "revision": "3fc092f26f72d942650d5d60595a0fddfe355841a3b3ee475da09621636ec656",
                "summary": "alpha/P1-T1 completed",
                "target": { "kind": "task-detail", "project": "alpha", "id": "P1-T1" },
                "createdAt": "2026-12-24T00:00:00+0000"
            },
            {
                "keyId": "fixture-notice-alpha-phase-2", "project": "alpha", "objectId": "2",
                "objectType": "phase", "event": "phase-review-ready", "revision": "phase-run-1",
                "summary": "alpha Phase 2 review ready for decision",
                "target": { "kind": "phase", "project": "alpha", "phaseId": "2" },
                "createdAt": "2026-12-24T00:00:00+0000"
            }
        ],
        "features": [
            {
                "id": "F001", "title": "Read-only dashboard", "text": "Render all read-only lenses.",
                "featuresFile": "fixture/repo/features/plans/FEATURES.md", "line": 5,
                "phases": [{ "phase": "1", "file": "fixture/repo/features/plans/PHASE-1.md", "status": "approved" }],
                "deferred": false,
                "tasks": [{
                    "id": "F1-T1", "title": "Feature coverage task", "phase": "1",
                    "phaseFile": "fixture/repo/features/plans/PHASE-1.md", "phaseLine": 1,
                    "phaseStatus": "approved", "state": "DONE", "localDone": true,
                    "verifiedMerge": true, "stale": false, "linkStatus": "ok",
                    "expectsRemote": true, "localOnly": false, "remoteUnknown": false
                }],
                "taskCount": 1, "doneCount": 1, "mergedCount": 1, "issues": [],
                "prs": [{ "id": "12", "state": "merged", "verified": true }],
                "missingCoverage": false, "staleInputs": false, "unknownRemote": false,
                "localOnly": false, "complete": true, "verifiedMerge": true, "status": "verified-merge"
            },
            {
                "id": "F002", "title": "Missing coverage", "text": "Shows an uncovered feature clearly.",
                "featuresFile": "fixture/repo/features/plans/FEATURES.md", "line": 6,
                "phases": [], "deferred": false, "tasks": [], "taskCount": 0, "doneCount": 0,
                "mergedCount": 0, "issues": [], "prs": [], "missingCoverage": true,
                "staleInputs": false, "unknownRemote": false, "localOnly": false,
                "complete": false, "verifiedMerge": false, "status": "missing-coverage"
            }
        ],
        "dags": [
            {
                "project": "alpha",
                "nodes": [
                    { "id": "P1-T1", "type": "task", "label": "P1-T1", "title": "Alpha completed task", "phase": "1", "state": "DONE", "layer": 0, "row": 0, "cyclic": false, "missing": false },
                    { "id": "P1-T2", "type": "task", "label": "P1-T2", "title": "Alpha ready task", "phase": "1", "state": "QUEUED", "layer": 1, "row": 0, "cyclic": false, "missing": false },
                    { "id": "P1-T4", "type": "task", "label": "P1-T4", "title": "Alpha active runner task", "phase": "1", "state": "RUNNING", "layer": 1, "row": 1, "cyclic": false, "missing": false },
                    { "id": "P1-T5", "type": "task", "label": "P1-T5", "title": "Alpha DAG-blocked task", "phase": "1", "state": "QUEUED", "layer": 2, "row": 1, "cyclic": false, "missing": false },
                    { "id": "P2-T1", "type": "task", "label": "P2-T1", "title": "Alpha waiting task", "phase": "2", "state": "DRAFT", "layer": 2, "row": 0, "cyclic": true, "missing": false }
                ],
                "edges": [
                    { "from": "P1-T1", "to": "P1-T2", "kind": "task" },
                    { "from": "P1-T4", "to": "P1-T5", "kind": "task" },
                    { "from": "P1-T2", "to": "P2-T1", "kind": "task" },
                    { "from": "P2-T1", "to": "P1-T2", "kind": "task" }
                ],
                "cycles": [["P1-T2", "P2-T1", "P1-T2"]],
                "cyclic": ["P1-T2", "P2-T1"],
                "issues": []
            }
        ],
        "forge": [
            { "project": "alpha", "detected": false, "cacheState": "missing", "issues": [], "prs": [] }
        ],
        "runRecords": [],
        "diagnostics": []
    })
}
