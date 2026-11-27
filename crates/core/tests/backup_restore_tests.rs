use agybak_core::archive::{inspect_archive, BackupProfile};
use agybak_core::backup::{run_backup, BackupOptions};
use agybak_core::export::{export_conversation, ExportFormat};
use agybak_core::paths::{AntigravityPaths, PathMapping};
use agybak_core::preview::load_conversation_preview;
use agybak_core::proto::{WireField, WireMessage, WireValue};
use agybak_core::restore::{execute_restore, plan_restore, ConflictPolicy, RestoreMode, RestoreOptions};
use rusqlite::{params, Connection};
use std::fs;
use std::path::Path;

fn build_mock_raw_summary(title: &str, ws_uri: &str) -> Vec<u8> {
    let nested = WireMessage {
        fields: vec![WireField {
            field_number: 1,
            value: WireValue::Bytes(ws_uri.as_bytes().to_vec()),
        }],
    };
    WireMessage {
        fields: vec![
            WireField {
                field_number: 1,
                value: WireValue::Bytes(title.as_bytes().to_vec()),
            },
            WireField {
                field_number: 17,
                value: WireValue::Bytes(nested.encode()),
            },
        ],
    }
    .encode()
}

fn build_mock_hub_entry(cid: &str, title: &str, ws_uri: &str) -> WireField {
    let entry = WireMessage {
        fields: vec![
            WireField {
                field_number: 1,
                value: WireValue::Bytes(cid.as_bytes().to_vec()),
            },
            WireField {
                field_number: 2,
                value: WireValue::Bytes(build_mock_raw_summary(title, ws_uri)),
            },
        ],
    };
    WireField {
        field_number: 1,
        value: WireValue::Bytes(entry.encode()),
    }
}

fn build_step_payload(step_type: u64, text: &str, uri: Option<&str>) -> Vec<u8> {
    let mut fields = vec![WireField {
        field_number: 1,
        value: WireValue::Varint(step_type),
    }];
    if step_type == 14 {
        let mut f19_fields = vec![WireField {
            field_number: 2,
            value: WireValue::Bytes(text.as_bytes().to_vec()),
        }];
        if let Some(u) = uri {
            f19_fields.push(WireField {
                field_number: 12,
                value: WireValue::Bytes(u.as_bytes().to_vec()),
            });
        }
        fields.push(WireField {
            field_number: 19,
            value: WireValue::Bytes(WireMessage { fields: f19_fields }.encode()),
        });
    } else {
        fields.push(WireField {
            field_number: 20,
            value: WireValue::Bytes(
                WireMessage {
                    fields: vec![WireField {
                        field_number: 1,
                        value: WireValue::Bytes(text.as_bytes().to_vec()),
                    }],
                }
                .encode(),
            ),
        });
    }
    WireMessage { fields }.encode()
}

fn create_mock_summaries_db(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE conversation_summaries (
             conversation_id text PRIMARY KEY,
             title text NOT NULL DEFAULT '',
             preview text NOT NULL DEFAULT '',
             step_count integer NOT NULL DEFAULT 0,
             last_modified_time datetime NOT NULL,
             workspace_uris text NOT NULL,
             status text NOT NULL DEFAULT '',
             source text NOT NULL DEFAULT '',
             project_id text NOT NULL DEFAULT '',
             agent_name text NOT NULL DEFAULT '',
             parent_conversation_id text NOT NULL DEFAULT '',
             nesting_depth integer NOT NULL DEFAULT 0,
             battle_id text NOT NULL DEFAULT '',
             winning_conversation_id text NOT NULL DEFAULT '',
             not_fully_idle numeric NOT NULL DEFAULT false,
             killed numeric NOT NULL DEFAULT false,
             last_user_input_time datetime NOT NULL,
             last_user_input_step_index integer NOT NULL DEFAULT -1,
             app_data_dir text NOT NULL DEFAULT '',
             raw_summary blob,
             group_id text NOT NULL DEFAULT ''
         );
         CREATE TABLE conversation_parents (
             conversation_id TEXT PRIMARY KEY,
             parent_id TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE VIRTUAL TABLE conversations_fts USING fts5(
             conversation_id UNINDEXED, chunk_index UNINDEXED, chunk_first_step UNINDEXED,
             chunk_last_step UNINDEXED, last_modified_time UNINDEXED, step_count UNINDEXED,
             last_step_created_at UNINDEXED, archived UNINDEXED, user_step_byte_offsets UNINDEXED,
             agent_step_byte_offsets UNINDEXED,
             title, workspace, project, user_body, agent_body,
             tokenize = 'unicode61 remove_diacritics 2',
             prefix = '1 2 3'
         );",
    )
    .unwrap();
}

fn seed_conversation(
    root: &Path,
    cid: &str,
    title: &str,
    ws_uri: &str,
    user_text: &str,
    assistant_text: &str,
    with_transcript: bool,
) {
    fs::create_dir_all(root.join("conversations")).unwrap();
    fs::create_dir_all(root.join("annotations")).unwrap();
    let brain = root.join("brain").join(cid);
    fs::create_dir_all(&brain).unwrap();

    // Create conversation DB in WAL mode
    let cdb = root.join("conversations").join(format!("{}.db", cid));
    let conn = Connection::open(&cdb).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE trajectory_meta (trajectory_id text PRIMARY KEY, cascade_id text, trajectory_type integer, source integer);
         CREATE TABLE steps (
             idx integer PRIMARY KEY, step_type integer NOT NULL DEFAULT 0, status integer NOT NULL DEFAULT 0,
             has_subtrajectory numeric NOT NULL DEFAULT false, metadata blob, error_details blob,
             permissions blob, task_details blob, render_info blob, step_payload blob, step_format integer NOT NULL DEFAULT 0
         );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO trajectory_meta VALUES (?1, ?2, 4, 1)",
        params![format!("traj-{}", cid), cid],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (0, 14, 3, X'', ?1)",
        params![build_step_payload(14, user_text, Some(ws_uri))],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (1, 15, 3, X'', ?1)",
        params![build_step_payload(15, assistant_text, None)],
    )
    .unwrap();

    // Insert into conversation_summaries.db
    let sum_db = root.join("conversation_summaries.db");
    let sconn = Connection::open(&sum_db).unwrap();
    let ws_json = serde_json::to_string(&vec![ws_uri]).unwrap();
    let raw_sum = build_mock_raw_summary(title, ws_uri);
    sconn
        .execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, 2, '2026-11-26T10:00:00Z', ?4, 'CASCADE_RUN_STATUS_IDLE', '', 'proj-1', '', '', 0, '', '', 0, 0, '2026-11-26T10:00:00Z', 0, 'antigravity', ?5, '')",
            params![cid, title, user_text, ws_json, raw_sum],
        )
        .unwrap();
    sconn
        .execute(
            "INSERT INTO conversations_fts VALUES (?1, 0, 0, 1, '2026-11-26T10:00:00Z', 2, '2026-11-26T10:00:00Z', 0, X'', X'', ?2, ?3, 'proj-1', ?4, ?5)",
            params![cid, title, ws_uri, user_text, assistant_text],
        )
        .unwrap();

    fs::write(
        root.join("annotations").join(format!("{}.pbtxt", cid)),
        format!("title: \"{}\"\n", title),
    )
    .unwrap();

    if with_transcript {
        let logs = brain.join(".system_generated").join("logs");
        fs::create_dir_all(&logs).unwrap();
        let line1 = serde_json::json!({"step_index": 0, "type": "USER_INPUT", "content": user_text});
        let line2 = serde_json::json!({"step_index": 1, "type": "PLANNER_RESPONSE", "content": assistant_text});
        fs::write(
            logs.join("transcript.jsonl"),
            format!("{}\n{}\n", line1, line2),
        )
        .unwrap();
    }
    fs::write(brain.join("notes.md"), "# Plan\nSample artifact").unwrap();
}

#[test]
fn end_to_end_backup_encrypt_merge_and_cross_os_path_remap() {
    let tmp = tempfile::tempdir().unwrap();
    let src_data = tmp.path().join("src_home").join(".gemini").join("antigravity");
    let src_ui = tmp.path().join("src_appdata").join("Antigravity");
    let backup_dir = tmp.path().join("backups");
    fs::create_dir_all(&src_data).unwrap();
    fs::create_dir_all(&src_ui).unwrap();

    create_mock_summaries_db(&src_data.join("conversation_summaries.db"));
    let ws1 = "file:///C:/Users/Alice/Projects/alpha";
    let ws2 = "file:///C:/Users/Alice/Projects/beta";
    seed_conversation(&src_data, "conv-1111", "Alpha Chat", ws1, "Hello alpha", "Alpha reply", true);
    seed_conversation(&src_data, "conv-2222", "Beta Chat", ws2, "Hello beta", "Beta reply", false);

    // Hub proto with both
    let hub = WireMessage {
        fields: vec![
            build_mock_hub_entry("conv-1111", "Alpha Chat", ws1),
            build_mock_hub_entry("conv-2222", "Beta Chat", ws2),
        ],
    }
    .encode();
    fs::write(src_data.join("agyhub_summaries_proto.pb"), hub).unwrap();

    // App storage with token that MUST be stripped
    fs::write(
        src_ui.join("app_storage.json"),
        r#"{"token":"SUPER_SECRET_TOKEN","sidebarWidth":"320"}"#,
    )
    .unwrap();

    let src_paths = AntigravityPaths::from_data_dir(&src_data, Some(src_ui), backup_dir.clone());

    // Keep an active read/write WAL connection open on conv-1111.db to verify hot SQLite Online Backup
    let active_conn = Connection::open(src_data.join("conversations").join("conv-1111.db")).unwrap();
    active_conn
        .execute(
            "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (2, 15, 3, X'', ?1)",
            params![build_step_payload(15, "WAL flushed message", None)],
        )
        .unwrap();

    let archive_path = backup_dir.join("test_enc.agybak");
    let res = run_backup(
        &src_paths,
        &BackupOptions {
            output_path: archive_path.clone(),
            profile: BackupProfile::Standard,
            selected_ids: None,
            include_ui_layout: true,
            password: Some("strong-pass-123".into()),
            retention_keep: None,
            note: Some("E2E test backup".into()),
        },
    )
    .unwrap();
    drop(active_conn);

    assert_eq!(res.conversation_count, 2);
    assert!(res.encrypted);

    // Wrong password must fail
    assert!(inspect_archive(&archive_path, Some("wrong")).is_err());

    let inspected = inspect_archive(&archive_path, Some("strong-pass-123")).unwrap();
    assert_eq!(inspected.catalog.conversations.len(), 2);

    // Verify sanitized UI payload has NO secret token
    assert!(!inspected.manifest.file_hashes.contains_key("ui_state/token"));

    // Prepare target Linux-style directory with an existing conversation `conv-9999`
    let dst_data = tmp.path().join("dst_home").join(".gemini").join("antigravity");
    let dst_ui = tmp.path().join("dst_cfg").join("Antigravity");
    fs::create_dir_all(&dst_data).unwrap();
    fs::create_dir_all(&dst_ui).unwrap();
    create_mock_summaries_db(&dst_data.join("conversation_summaries.db"));
    seed_conversation(
        &dst_data,
        "conv-9999",
        "Existing Linux Chat",
        "file:///home/alice/existing",
        "Keep me",
        "Still here",
        true,
    );
    fs::write(
        dst_data.join("agyhub_summaries_proto.pb"),
        WireMessage {
            fields: vec![build_mock_hub_entry(
                "conv-9999",
                "Existing Linux Chat",
                "file:///home/alice/existing",
            )],
        }
        .encode(),
    )
    .unwrap();
    fs::write(
        dst_ui.join("app_storage.json"),
        r#"{"token":"TARGET_EXISTING_TOKEN"}"#,
    )
    .unwrap();

    let dst_paths = AntigravityPaths::from_data_dir(&dst_data, Some(dst_ui.clone()), backup_dir.clone());

    // Merge ONLY conv-2222 with cross-OS path mapping
    let merge_opts = RestoreOptions {
        archive_path: archive_path.clone(),
        password: Some("strong-pass-123".into()),
        mode: RestoreMode::Merge,
        selected_ids: Some(vec!["conv-2222".into()]),
        conflict_policy: ConflictPolicy::Overwrite,
        path_mappings: vec![PathMapping {
            from_prefix: r"C:\Users\Alice\Projects".into(),
            to_prefix: "/home/alice/work".into(),
        }],
        restore_ui_layout: true,
        create_safety_snapshot: true,
        force_while_running: false,
    };

    let dry = plan_restore(&dst_paths, &merge_opts).unwrap();
    assert_eq!(dry.will_add, vec!["conv-2222"]);

    let restore_res = execute_restore(&dst_paths, &merge_opts).unwrap();
    assert_eq!(restore_res.added_count, 1);
    assert!(restore_res.safety_snapshot_path.is_some());
    assert!(restore_res.ui_layout_restored);

    // Verify existing target token was preserved, and backup secret was NOT injected
    let dst_app_storage = fs::read_to_string(dst_ui.join("app_storage.json")).unwrap();
    assert!(dst_app_storage.contains("TARGET_EXISTING_TOKEN"));
    assert!(!dst_app_storage.contains("SUPER_SECRET_TOKEN"));
    assert!(dst_app_storage.contains("sidebarWidth"));

    // Verify BOTH conv-9999 and conv-2222 exist and FTS5 search finds both
    let sum_conn = Connection::open(dst_data.join("conversation_summaries.db")).unwrap();
    let count: i64 = sum_conn
        .query_row("SELECT COUNT(*) FROM conversation_summaries", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);

    let mapped_ws: String = sum_conn
        .query_row(
            "SELECT workspace_uris FROM conversation_summaries WHERE conversation_id = 'conv-2222'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(mapped_ws, r#"["file:///home/alice/work/beta"]"#);

    let fts_hits: i64 = sum_conn
        .query_row(
            "SELECT COUNT(*) FROM conversations_fts WHERE conversations_fts MATCH 'Beta'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(fts_hits, 1);

    // Verify fallback protobuf preview works on conv-2222 (which had no transcript.jsonl)
    let preview = load_conversation_preview(&dst_data, "conv-2222").unwrap();
    assert_eq!(preview.source_kind, "sqlite-protobuf");
    assert_eq!(preview.messages.len(), 2);
    assert_eq!(preview.messages[0].text, "Hello beta");
    assert_eq!(preview.messages[1].text, "Beta reply");

    // Verify Markdown export works directly from encrypted archive
    let md_out = tmp.path().join("exported.md");
    export_conversation(
        Some(&archive_path),
        Some("strong-pass-123"),
        &dst_paths,
        "conv-1111",
        ExportFormat::Markdown,
        &md_out,
    )
    .unwrap();
    let md_txt = fs::read_to_string(md_out).unwrap();
    assert!(md_txt.contains("Alpha Chat"));
    assert!(md_txt.contains("Hello alpha"));
}
