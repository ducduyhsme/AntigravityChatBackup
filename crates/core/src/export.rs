use crate::archive::{extract_conversation_for_preview, inspect_archive};
use crate::error::{BackupError, Result};
use crate::paths::AntigravityPaths;
use crate::preview::{load_conversation_preview, ConversationPreview};
use crate::sqlite_ops::ConversationSummary;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Markdown,
    Json,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportJsonEnvelope {
    summary: Option<ConversationSummary>,
    preview: ConversationPreview,
}

pub fn export_conversation(
    source_archive: Option<&Path>,
    password: Option<&str>,
    paths: &AntigravityPaths,
    conversation_id: &str,
    format: ExportFormat,
    output_file: &Path,
) -> Result<()> {
    let (summary, preview) = if let Some(arch) = source_archive {
        let info = inspect_archive(arch, password)?;
        let summary = info
            .catalog
            .conversations
            .into_iter()
            .find(|c| c.conversation_id == conversation_id);
        let tmp = tempfile::tempdir()?;
        extract_conversation_for_preview(arch, conversation_id, tmp.path(), password)?;
        let preview = load_conversation_preview(tmp.path(), conversation_id)?;
        (summary, preview)
    } else {
        let all = crate::sqlite_ops::list_conversations_from_db(
            &paths.summaries_db(),
            &paths.conversations_dir(),
            &paths.brain_dir(),
        )?;
        let summary = all
            .into_iter()
            .find(|c| c.conversation_id == conversation_id);
        let preview = load_conversation_preview(&paths.data_dir, conversation_id)?;
        (summary, preview)
    };

    if preview.messages.is_empty() && summary.is_none() {
        return Err(BackupError::InvalidInput(format!(
            "Conversation '{}' not found",
            conversation_id
        )));
    }

    if let Some(parent) = output_file.parent() {
        fs::create_dir_all(parent)?;
    }

    match format {
        ExportFormat::Json => {
            let env = ExportJsonEnvelope { summary, preview };
            fs::write(output_file, serde_json::to_vec_pretty(&env)?)?;
        }
        ExportFormat::Markdown => {
            let md = render_markdown(summary.as_ref(), &preview);
            fs::write(output_file, md)?;
        }
    }

    Ok(())
}

fn render_markdown(summary: Option<&ConversationSummary>, preview: &ConversationPreview) -> String {
    let title = summary
        .map(|s| s.title.as_str())
        .filter(|t| !t.is_empty())
        .unwrap_or(&preview.conversation_id);

    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", title));
    out.push_str(&format!("- **Conversation ID**: `{}`\n", preview.conversation_id));
    if let Some(s) = summary {
        out.push_str(&format!("- **Last Modified**: {}\n", s.last_modified_time));
        out.push_str(&format!("- **Steps**: {}\n", s.step_count));
        if !s.workspace_display.is_empty() {
            out.push_str(&format!(
                "- **Workspaces**: {}\n",
                s.workspace_display.join(", ")
            ));
        }
    }
    if !preview.artifacts.is_empty() {
        out.push_str(&format!(
            "- **Artifacts**: {}\n",
            preview
                .artifacts
                .iter()
                .map(|a| format!("`{}`", a.relative_path))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.push_str("\n---\n\n");

    for msg in &preview.messages {
        let speaker = if msg.role == "user" {
            "User"
        } else {
            "Antigravity"
        };
        let ts = msg
            .timestamp
            .as_deref()
            .map(|t| format!(" ({})", t))
            .unwrap_or_default();
        out.push_str(&format!("### {}{}\n\n", speaker, ts));
        if !msg.text.trim().is_empty() {
            out.push_str(&msg.text);
            out.push_str("\n\n");
        }
        if !msg.tool_calls.is_empty() {
            out.push_str(&format!(
                "> **Tools**: {}\n\n",
                msg.tool_calls.join(", ")
            ));
        }
    }

    out
}
